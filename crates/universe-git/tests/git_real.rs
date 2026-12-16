//! Real-git integration tests. Every repository is created and inspected with the REAL `git` CLI,
//! so the library's view of the world is cross-checked against git itself.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use universe_git::{
    ChangeKind, CheckpointKind, CheckpointOptions, DiffScope, RestoreAction, create_checkpoint, create_checkpoint_with,
    get_diff, get_status, list_checkpoints, plan_restore, restore_checkpoint,
};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=t@example.com", "-c", "core.autocrlf=false"])
        .args(["-c", "init.defaultBranch=main", "-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .expect("git must be installed");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn write(dir: &Path, rel: &str, content: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, content).unwrap();
}

fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

fn porcelain(dir: &Path) -> String {
    git(dir, &["status", "--porcelain=v1", "-uall"])
}

fn cached(dir: &Path) -> String {
    git(dir, &["diff", "--cached", "--name-status"])
}

fn chmod(dir: &Path, rel: &str, mode: u32) {
    std::fs::set_permissions(dir.join(rel), std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Repo with one commit + a deliberately messy working state (every category git knows).
fn messy_repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    git(d, &["init", "-q"]);
    write(d, "a.txt", "a1\n");
    write(d, "b.txt", "b1\n");
    write(d, "c.txt", "c1\n");
    write(d, "run.sh", "#!/bin/sh\necho hi\n");
    chmod(d, "run.sh", 0o755);
    write(d, "sub/d.txt", "d1\n");
    write(d, "del.txt", "x\n");
    write(d, "staged_del.txt", "y\n");
    write(d, ".gitignore", "*.log\nbuild/\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "initial"]);

    write(d, "a.txt", "a-unstaged\n"); // unstaged modification
    write(d, "b.txt", "b-staged\n");
    git(d, &["add", "b.txt"]); // staged modification
    write(d, "c.txt", "c-staged\n");
    git(d, &["add", "c.txt"]);
    write(d, "c.txt", "c-staged-then-unstaged\n"); // staged AND unstaged
    std::fs::remove_file(d.join("del.txt")).unwrap(); // unstaged deletion
    git(d, &["rm", "-q", "staged_del.txt"]); // staged deletion
    write(d, "new_untracked.txt", "u\n");
    write(d, "staged_new.txt", "n\n");
    git(d, &["add", "staged_new.txt"]);
    write(d, "deep/nested/new.txt", "deep\n");
    chmod(d, "run.sh", 0o644); // mode change
    symlink("a.txt", d.join("link")).unwrap();
    write(d, "debug.log", "ignored log\n"); // ignored
    write(d, "build/out.bin", "ignored build\n");
    // nested repository
    std::fs::create_dir_all(d.join("nested")).unwrap();
    git(&d.join("nested"), &["init", "-q"]);
    write(&d.join("nested"), "n.txt", "n\n");
    git(&d.join("nested"), &["add", "-A"]);
    git(&d.join("nested"), &["commit", "-q", "-m", "nested"]);
    t
}

/// Everything observable about the working directory (outside .git and the nested repo).
fn world(dir: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, cur: &Path, out: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(cur).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name == ".git" || name == "nested" {
                continue;
            }
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().to_string();
            let meta = std::fs::symlink_metadata(&p).unwrap();
            if meta.file_type().is_symlink() {
                out.insert(rel, format!("SYMLINK->{}", std::fs::read_link(&p).unwrap().display()));
            } else if meta.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(
                    rel,
                    format!("{:o}|{}", meta.permissions().mode() & 0o777, std::fs::read_to_string(&p).unwrap_or_default()),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

// ---------------------------------------------------------------------------------------------
// status / diff
// ---------------------------------------------------------------------------------------------

#[test]
fn status_separates_staged_unstaged_deleted_untracked_and_matches_git() {
    let t = messy_repo();
    let d = t.path();
    let st = get_status(d).unwrap();
    assert!(st.is_repo && !st.unborn);
    assert_eq!(st.branch.as_deref(), Some("main"));
    let e = |p: &str| st.entries.iter().find(|e| e.path == p).unwrap_or_else(|| panic!("no entry for {p}: {:?}", st.entries));

    assert_eq!((e("a.txt").index, e("a.txt").worktree), (None, Some(ChangeKind::Modified)));
    assert_eq!((e("b.txt").index, e("b.txt").worktree), (Some(ChangeKind::Modified), None));
    assert_eq!((e("c.txt").index, e("c.txt").worktree), (Some(ChangeKind::Modified), Some(ChangeKind::Modified)));
    assert_eq!(e("del.txt").worktree, Some(ChangeKind::Deleted));
    assert_eq!(e("staged_del.txt").index, Some(ChangeKind::Deleted));
    assert_eq!(e("staged_new.txt").index, Some(ChangeKind::Added));
    assert!(e("new_untracked.txt").untracked && e("deep/nested/new.txt").untracked && e("link").untracked);
    assert_eq!(e("run.sh").worktree, Some(ChangeKind::Modified)); // mode change
    assert!(st.entries.iter().all(|x| x.path != "debug.log" && x.path != "build/out.bin"), "ignored files must not appear");
    assert_eq!(st.nested_repos, vec!["nested".to_string()]);

    // cross-check the file set against `git status --porcelain`
    let mut ours: Vec<String> = st.entries.iter().map(|x| x.path.clone()).collect();
    ours.sort();
    let mut theirs: Vec<String> = porcelain(d)
        .lines()
        .map(|l| l[3..].to_string())
        .filter(|p| !p.starts_with("nested"))
        .collect();
    theirs.sort();
    assert_eq!(ours, theirs, "file set differs from `git status`");

    // counts are derived from GIT's own porcelain output, not from hand-written numbers
    let lines: Vec<String> = porcelain(d).lines().filter(|l| !l[3..].starts_with("nested")).map(String::from).collect();
    let expect_staged = lines.iter().filter(|l| !l.starts_with("??") && !l.starts_with(' ')).count();
    let expect_untracked = lines.iter().filter(|l| l.starts_with("??")).count();
    let expect_deleted = lines.iter().filter(|l| l.as_bytes()[0] == b'D' || l.as_bytes()[1] == b'D').count();
    assert_eq!(st.staged, expect_staged, "staged count vs git: {lines:?}");
    assert_eq!(st.untracked, expect_untracked, "untracked count vs git: {lines:?}");
    assert_eq!(st.deleted, expect_deleted, "deleted count vs git: {lines:?}");
    assert!(expect_staged >= 4 && expect_untracked >= 3 && expect_deleted >= 2, "fixture lost its variety");
}

#[test]
fn status_reports_conflicts_and_non_repos() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    assert!(!get_status(d).unwrap().is_repo);

    git(d, &["init", "-q"]);
    write(d, "f.txt", "base\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "base"]);
    git(d, &["checkout", "-q", "-b", "other"]);
    write(d, "f.txt", "other\n");
    git(d, &["commit", "-q", "-am", "other"]);
    git(d, &["checkout", "-q", "main"]);
    write(d, "f.txt", "main\n");
    git(d, &["commit", "-q", "-am", "main"]);
    let merge = Command::new("git")
        .current_dir(d)
        .args(["-c", "user.name=T", "-c", "user.email=t@e.com", "merge", "other"])
        .output()
        .unwrap();
    assert!(!merge.status.success(), "merge must conflict");

    let st = get_status(d).unwrap();
    assert_eq!(st.conflicted, 1);
    assert!(st.entries.iter().any(|e| e.path == "f.txt" && e.conflicted));

    // a restore must refuse while a merge is in progress
    let cp = create_checkpoint(d, "during merge").unwrap();
    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.iter().any(|b| b.to_lowercase().contains("merge")), "{:?}", plan.blockers);
}

#[test]
fn diff_has_real_hunks_for_each_scope_untracked_binary_and_truncation() {
    let t = messy_repo();
    let d = t.path();

    let unstaged = get_diff(d, DiffScope::Unstaged, Some("a.txt"), 1000).unwrap();
    assert_eq!(unstaged.len(), 1);
    let lines: Vec<(char, &str)> = unstaged[0].hunks.iter().flat_map(|h| h.lines.iter().map(|l| (l.origin, l.content.as_str()))).collect();
    assert!(lines.contains(&('-', "a1")) && lines.contains(&('+', "a-unstaged")), "{lines:?}");
    assert_eq!((unstaged[0].additions, unstaged[0].deletions), (1, 1));

    let staged = get_diff(d, DiffScope::Staged, Some("b.txt"), 1000).unwrap();
    let sl: Vec<(char, &str)> = staged[0].hunks.iter().flat_map(|h| h.lines.iter().map(|l| (l.origin, l.content.as_str()))).collect();
    assert!(sl.contains(&('-', "b1")) && sl.contains(&('+', "b-staged")), "{sl:?}");

    // b.txt is staged only: it must NOT show up as unstaged
    assert!(get_diff(d, DiffScope::Unstaged, Some("b.txt"), 1000).unwrap().is_empty());

    // untracked content is shown as an addition
    let untracked = get_diff(d, DiffScope::Unstaged, Some("new_untracked.txt"), 1000).unwrap();
    assert_eq!(untracked.len(), 1);
    assert_eq!(untracked[0].status, ChangeKind::Added);
    assert!(untracked[0].hunks[0].lines.iter().any(|l| l.origin == '+' && l.content == "u"));

    // HEAD scope sees staged + unstaged together
    let head = get_diff(d, DiffScope::Head, Some("c.txt"), 1000).unwrap();
    assert!(head[0].hunks[0].lines.iter().any(|l| l.content == "c-staged-then-unstaged"));

    // binary
    std::fs::write(d.join("blob.bin"), [0u8, 1, 2, 0, 255, 0, 7]).unwrap();
    let bin = get_diff(d, DiffScope::Unstaged, Some("blob.bin"), 1000).unwrap();
    assert!(bin.iter().any(|f| f.path == "blob.bin" && f.is_binary), "{bin:?}");

    // truncation
    let big: String = (0..500).map(|i| format!("line {i}\n")).collect();
    write(d, "long.txt", &big);
    let long = get_diff(d, DiffScope::Unstaged, Some("long.txt"), 10).unwrap();
    assert!(long[0].truncated);
    assert!(long[0].hunks.iter().map(|h| h.lines.len()).sum::<usize>() <= 10);
}

// ---------------------------------------------------------------------------------------------
// checkpoint creation must never disturb the user
// ---------------------------------------------------------------------------------------------

#[test]
fn creating_a_checkpoint_does_not_touch_head_index_stash_branches_or_files() {
    let t = messy_repo();
    let d = t.path();
    let index_before = std::fs::read(d.join(".git/index")).unwrap();
    let porcelain_before = porcelain(d);
    let refs_before = git(d, &["for-each-ref", "refs/heads", "refs/tags", "refs/stash"]);
    let head_before = git(d, &["rev-parse", "HEAD"]);
    let world_before = world(d);

    let cp = create_checkpoint(d, "before refactor").unwrap();

    assert_eq!(std::fs::read(d.join(".git/index")).unwrap(), index_before, ".git/index must be byte-identical");
    assert_eq!(porcelain(d), porcelain_before);
    assert_eq!(git(d, &["for-each-ref", "refs/heads", "refs/tags", "refs/stash"]), refs_before);
    assert_eq!(git(d, &["rev-parse", "HEAD"]), head_before);
    assert!(git(d, &["stash", "list"]).is_empty(), "no stash may be created");
    assert_eq!(world(d), world_before, "no working file may change");
    git(d, &["fsck", "--strict", "--no-dangling"]);

    // it lives under refs/blaze/checkpoints and is not reachable from any branch
    assert!(git(d, &["for-each-ref", "refs/blaze/checkpoints"]).contains(&cp.ref_name));
    assert!(git(d, &["branch", "--contains", &cp.oid]).trim().is_empty());
    assert_eq!(git(d, &["rev-list", "--count", "HEAD"]).trim(), "1");
}

#[test]
fn checkpoint_content_matches_the_documented_model() {
    let t = messy_repo();
    let d = t.path();
    let cp = create_checkpoint(d, "model").unwrap();
    let show = |p: &str| git(d, &["show", &format!("{}:{p}", cp.oid)]);
    let ls = git(d, &["ls-tree", "-r", &cp.oid]);

    assert_eq!(show("a.txt"), "a-unstaged\n"); // unstaged edit captured
    assert_eq!(show("b.txt"), "b-staged\n");
    assert_eq!(show("c.txt"), "c-staged-then-unstaged\n"); // worktree wins, index kept separately
    assert_eq!(show("new_untracked.txt"), "u\n");
    assert_eq!(show("staged_new.txt"), "n\n");
    assert_eq!(show("deep/nested/new.txt"), "deep\n");
    assert!(!ls.contains("del.txt\n") && !ls.lines().any(|l| l.ends_with("\tdel.txt")), "deleted file must be absent");
    assert!(!ls.lines().any(|l| l.ends_with("\tstaged_del.txt")));
    assert!(ls.lines().any(|l| l.starts_with("120000") && l.ends_with("\tlink")), "symlink stored as 120000");
    assert!(ls.lines().any(|l| l.starts_with("100644") && l.ends_with("\trun.sh")), "mode change captured");
    assert!(!ls.contains("debug.log") && !ls.contains("build/out.bin"), "ignored files are NOT captured");
    assert!(!ls.contains("nested/n.txt"), "nested repository content is NOT captured");

    assert!(cp.partial && cp.skipped.iter().any(|s| s.path == "nested"), "nested repo must be reported: {:?}", cp.skipped);
    assert!(cp.index_captured);
    // the index state is stored too: 2nd parent tree == what `git write-tree` says
    let stored_index_tree = git(d, &["rev-parse", &format!("{}^2^{{tree}}", cp.oid)]);
    assert_eq!(stored_index_tree.trim(), git(d, &["write-tree"]).trim());
    assert_eq!(cp.head_oid.as_deref(), Some(git(d, &["rev-parse", "HEAD"]).trim()));
}

#[test]
fn snapshot_never_reads_through_a_symlinked_directory() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let outside = tempfile::tempdir().unwrap();
    git(d, &["init", "-q"]);
    write(d, "src/lib.rs", "inside\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "c"]);
    write(outside.path(), "lib.rs", "OUTSIDE SECRET\n");
    std::fs::remove_dir_all(d.join("src")).unwrap();
    symlink(outside.path(), d.join("src")).unwrap();

    let cp = create_checkpoint(d, "symlinked dir").unwrap();
    for line in git(d, &["ls-tree", "-r", &cp.oid]).lines() {
        let id = line.split_whitespace().nth(2).unwrap();
        let content = Command::new("git").current_dir(d).args(["cat-file", "-p", id]).output().unwrap();
        assert!(
            !String::from_utf8_lossy(&content.stdout).contains("OUTSIDE SECRET"),
            "a file from OUTSIDE the workspace leaked into the checkpoint: {line}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// restore
// ---------------------------------------------------------------------------------------------

fn mutate_everything(d: &Path) {
    write(d, "a.txt", "mutated a\n");
    std::fs::remove_file(d.join("b.txt")).unwrap();
    git(d, &["add", "-A"]); // restage everything differently
    write(d, "c.txt", "mutated c\n");
    std::fs::remove_file(d.join("new_untracked.txt")).unwrap();
    std::fs::remove_dir_all(d.join("deep")).unwrap();
    write(d, "brand_new.txt", "created after checkpoint\n");
    write(d, "sub/d.txt", "d-mutated\n");
    chmod(d, "run.sh", 0o755);
    std::fs::remove_file(d.join("link")).unwrap();
    symlink("c.txt", d.join("link")).unwrap();
    write(d, "debug.log", "ignored log CHANGED AFTER\n"); // ignored: restore must never touch it
}

#[test]
fn full_round_trip_restores_worktree_index_modes_symlinks_and_is_undoable() {
    let t = messy_repo();
    let d = t.path();
    let porcelain0 = porcelain(d);
    let cached0 = cached(d);
    let world0 = world(d);
    let head0 = git(d, &["rev-parse", "HEAD"]);

    let cp = create_checkpoint(d, "round trip").unwrap();
    mutate_everything(d);
    let world1 = world(d);
    let porcelain1 = porcelain(d);
    assert_ne!(world1, world0);

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty(), "unexpected blockers: {:?}", plan.blockers);
    assert!(!plan.changes.is_empty() && plan.head_matches && plan.index_will_be_restored);
    assert!(plan.changes.iter().any(|c| c.path == "brand_new.txt" && c.action == RestoreAction::Delete));
    assert!(plan.changes.iter().any(|c| c.path == "deep/nested/new.txt" && c.action == RestoreAction::Write));
    assert!(plan.changes.iter().all(|c| c.path != "debug.log"), "ignored file must not be in the plan");

    let before_count = list_checkpoints(d, 100).unwrap().len();
    let res = restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();
    assert!(res.index_restored && res.applied == plan.changes.len());
    assert_eq!(res.pre_restore_checkpoint.kind, CheckpointKind::PreRestore);
    assert_eq!(list_checkpoints(d, 100).unwrap().len(), before_count + 1);

    // identical to the state at checkpoint time, as judged by GIT ITSELF
    assert_eq!(porcelain(d), porcelain0, "`git status` differs after restore");
    assert_eq!(cached(d), cached0, "staged set differs after restore");
    let mut world_after = world(d);
    let mut expected = world0.clone();
    // the ignored log was changed by us after the checkpoint and must have been left alone
    assert_eq!(world_after.remove("debug.log").unwrap(), "644|ignored log CHANGED AFTER\n");
    expected.remove("debug.log");
    assert_eq!(world_after, expected, "files / modes / symlinks differ after restore");
    assert_eq!(git(d, &["rev-parse", "HEAD"]), head0, "HEAD must not move");
    assert_eq!(read(&d.join("nested"), "n.txt"), "n\n", "nested repo untouched");
    assert!(std::fs::read_dir(d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains(".blaze-restore")));

    // the restore itself is undoable through the pre-restore checkpoint
    let plan2 = plan_restore(d, &res.pre_restore_checkpoint.id).unwrap();
    assert!(plan2.blockers.is_empty(), "{:?}", plan2.blockers);
    restore_checkpoint(d, &res.pre_restore_checkpoint.id, &plan2.plan_token, true).unwrap();
    assert_eq!(porcelain(d), porcelain1, "undoing the restore must give the mutated state back");
    let mut w = world(d);
    let mut w1 = world1.clone();
    w.remove("debug.log");
    w1.remove("debug.log");
    assert_eq!(w, w1);
}

#[test]
fn restore_needs_explicit_confirmation_and_a_still_valid_plan() {
    let t = messy_repo();
    let d = t.path();
    let cp = create_checkpoint(d, "guarded").unwrap();
    write(d, "a.txt", "changed after checkpoint\n");
    let plan = plan_restore(d, &cp.id).unwrap();
    let snapshot_before = world(d);
    let count = list_checkpoints(d, 100).unwrap().len();

    let err = restore_checkpoint(d, &cp.id, &plan.plan_token, false).unwrap_err();
    assert!(err.to_string().contains("onay"), "{err}");

    // the user edits something AFTER the plan was shown -> the token is no longer valid
    write(d, "a.txt", "edited while the dialog was open\n");
    let err = restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap_err();
    assert!(err.to_string().contains("değişti"), "{err}");
    assert_eq!(read(d, "a.txt"), "edited while the dialog was open\n");

    let err = restore_checkpoint(d, &cp.id, "0000000000000000000000000000000000000000", true).unwrap_err();
    assert!(err.to_string().contains("değişti"));
    assert_ne!(world(d), snapshot_before); // (a.txt was edited by us above)
    assert_eq!(list_checkpoints(d, 100).unwrap().len(), count, "a refused restore must not create a pre-restore checkpoint");
}

#[test]
fn restore_refuses_to_overwrite_an_ignored_file_that_no_snapshot_holds() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    git(d, &["init", "-q"]);
    write(d, "keep.txt", "k\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "c"]);
    write(d, "cache.tmp", "v1\n"); // untracked + not ignored -> captured
    let cp = create_checkpoint(d, "has cache.tmp").unwrap();

    write(d, ".gitignore", "*.tmp\n");
    write(d, "cache.tmp", "PRECIOUS ignored data\n"); // now ignored => never snapshotted

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(
        plan.blockers.iter().any(|b| b.contains("cache.tmp") && b.contains("veri kaybı")),
        "must warn about data loss: {:?}",
        plan.blockers
    );
    let err = restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap_err();
    assert!(err.to_string().contains("cache.tmp"), "{err}");
    assert_eq!(read(d, "cache.tmp"), "PRECIOUS ignored data\n");
    assert!(d.join(".gitignore").exists(), "nothing may be touched when blocked");
}

#[test]
fn restore_recreates_a_directory_that_was_replaced_by_a_symlink_without_touching_the_outside() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "lib.rs", "OUTSIDE ORIGINAL\n");
    git(d, &["init", "-q"]);
    write(d, "src/lib.rs", "v1\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "c"]);
    write(d, "src/lib.rs", "v2\n");
    let cp = create_checkpoint(d, "src is a directory").unwrap();

    std::fs::remove_dir_all(d.join("src")).unwrap();
    symlink(outside.path(), d.join("src")).unwrap();

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();

    assert!(std::fs::symlink_metadata(d.join("src")).unwrap().is_dir(), "src must be a real directory again");
    assert_eq!(read(d, "src/lib.rs"), "v2\n");
    assert_eq!(read(outside.path(), "lib.rs"), "OUTSIDE ORIGINAL\n", "the symlink target must never be written");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
}

#[test]
fn failure_in_the_middle_rolls_back_what_was_already_applied() {
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("running as root: permission based failure injection is impossible, skipping");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    git(d, &["init", "-q"]);
    write(d, "a.txt", "a1\n");
    write(d, "zzz/f.txt", "z1\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "c"]);
    write(d, "a.txt", "a2\n");
    write(d, "zzz/f.txt", "z2\n");
    let cp = create_checkpoint(d, "target state").unwrap();
    write(d, "a.txt", "a3\n");
    write(d, "zzz/f.txt", "z3\n");

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty());
    assert_eq!(plan.changes.len(), 2);

    // a.txt is restored first (alphabetical), then writing into the read-only zzz/ fails
    std::fs::set_permissions(d.join("zzz"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let err = restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap_err().to_string();
    std::fs::set_permissions(d.join("zzz"), std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(err.contains("zzz/f.txt") && err.contains("geri alma işlemi hatasız"), "{err}");
    assert_eq!(read(d, "a.txt"), "a3\n", "the already applied change must have been rolled back");
    assert_eq!(read(d, "zzz/f.txt"), "z3\n");
    assert!(!std::fs::read_dir(d.join("zzz")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("blaze-restore")), "temp file left behind");
    // and the pre-restore checkpoint exists for manual recovery
    assert!(list_checkpoints(d, 10).unwrap().iter().any(|c| c.kind == CheckpointKind::PreRestore));
}

#[test]
fn works_in_a_repository_without_any_commit() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    git(d, &["init", "-q"]);
    write(d, "a.txt", "a\n");
    write(d, "b.txt", "b\n");
    git(d, &["add", "b.txt"]);
    let st = get_status(d).unwrap();
    assert!(st.unborn && st.head_oid.is_none());

    let porcelain0 = porcelain(d);
    let cp = create_checkpoint(d, "unborn").unwrap();
    assert!(cp.head_oid.is_none());
    write(d, "a.txt", "changed\n");
    std::fs::remove_file(d.join("b.txt")).unwrap();
    write(d, "c.txt", "new\n");

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();
    assert_eq!(porcelain(d), porcelain0);
    assert_eq!(read(d, "a.txt"), "a\n");
    assert!(!d.join("c.txt").exists());
}

#[test]
fn files_the_checkpoint_could_not_capture_are_never_deleted_by_a_restore() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    git(d, &["init", "-q"]);
    write(d, "x.txt", "x\n");
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "c"]);
    write(d, "big.bin", &"B".repeat(100));
    write(d, "small.txt", "s\n");

    let cp = create_checkpoint_with(d, "limited", CheckpointKind::Manual, &CheckpointOptions { max_file_bytes: 10 }).unwrap();
    assert!(cp.partial && cp.skipped.iter().any(|s| s.path == "big.bin" && s.reason.contains("büyük")));
    write(d, "small.txt", "changed\n");

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.changes.iter().all(|c| c.path != "big.bin"), "absent-from-checkpoint is not 'delete it'");
    assert!(plan.warnings.iter().any(|w| w.contains("big.bin")));
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();
    assert_eq!(read(d, "big.bin"), "B".repeat(100));
    assert_eq!(read(d, "small.txt"), "s\n");
}

#[test]
fn restore_when_head_moved_warns_but_keeps_head_and_branches() {
    let t = messy_repo();
    let d = t.path();
    let cp = create_checkpoint(d, "old head").unwrap();
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "second commit"]);
    let head_after = git(d, &["rev-parse", "HEAD"]);

    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(!plan.head_matches && plan.warnings.iter().any(|w| w.contains("HEAD")));
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();
    assert_eq!(git(d, &["rev-parse", "HEAD"]), head_after, "restore must never move HEAD");
    assert_eq!(read(d, "a.txt"), "a-unstaged\n");
}

#[test]
fn malformed_or_hostile_checkpoint_ids_and_trees_are_rejected() {
    let t = messy_repo();
    let d = t.path();
    for bad in ["../x", "a/b", "", "refs/heads/main", "nope"] {
        assert!(plan_restore(d, bad).is_err(), "{bad:?} must be rejected");
    }

    // a hand-crafted checkpoint whose tree contains a `.git` entry (would overwrite git internals)
    let inner = {
        let blob = git(d, &["hash-object", "-w", "--stdin"]); // empty stdin => empty blob
        let _ = blob;
        let empty = String::from_utf8(
            Command::new("git").current_dir(d).args(["hash-object", "-w", "-t", "blob", "/dev/null"]).output().unwrap().stdout,
        )
        .unwrap();
        let mktree = |input: &str| -> String {
            use std::io::Write;
            let mut child = Command::new("git")
                .current_dir(d)
                .args(["mktree", "--missing"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            let out = child.wait_with_output().unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        let inner_tree = mktree(&format!("100644 blob {}\tconfig\n", empty.trim()));
        mktree(&format!("040000 tree {inner_tree}\t.git\n"))
    };
    assert!(!inner.is_empty(), "git mktree must be able to build the hostile `.git` tree, otherwise this test proves nothing");
    let commit = git(d, &["commit-tree", &inner, "-m", "blaze checkpoint: evil\n\nBlaze-Checkpoint-Version: 1\nBlaze-Kind: manual\nBlaze-Label: evil\nBlaze-Head: none\nBlaze-Branch: none\nBlaze-Index-Tree: none\nBlaze-Files: 1\nBlaze-Skipped: 0\n"]);
    git(d, &["update-ref", "refs/blaze/checkpoints/0000000000000-evil0001", commit.trim()]);

    let git_config_before = std::fs::read(d.join(".git/config")).unwrap();
    let plan = plan_restore(d, "0000000000000-evil0001").expect("the hostile tree must be readable and planned (so the .git path is really exercised)");
    assert!(plan.changes.iter().any(|c| c.path == ".git/config" && c.action == RestoreAction::Write));
    assert!(plan.blockers.iter().any(|b| b.contains(".git")), "{:?}", plan.blockers);
    let refused = restore_checkpoint(d, "0000000000000-evil0001", &plan.plan_token, true).unwrap_err().to_string();
    assert!(refused.contains("güvenli değil"), "{refused}");
    assert_eq!(std::fs::read(d.join(".git/config")).unwrap(), git_config_before);
    git(d, &["fsck", "--no-dangling", "--no-progress"]);
}

// ---------------------------------------------------------------------------------------------
// misc
// ---------------------------------------------------------------------------------------------

#[test]
fn checkpoints_are_listed_newest_first_with_metadata() {
    let t = messy_repo();
    let d = t.path();
    let a = create_checkpoint(d, "first").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let b = create_checkpoint_with(d, "second\nwith newline", CheckpointKind::Auto, &CheckpointOptions::default()).unwrap();
    let list = list_checkpoints(d, 10).unwrap();
    assert_eq!(list.iter().map(|c| c.id.clone()).collect::<Vec<_>>(), vec![b.id.clone(), a.id.clone()]);
    assert_eq!(list[0].kind, CheckpointKind::Auto);
    assert_eq!(list[0].label, "second with newline");
    assert_eq!(list[1].branch.as_deref(), Some("main"));
    assert_eq!(get_status(d).unwrap().checkpoint_count, 2);
    assert_eq!(list_checkpoints(d, 1).unwrap().len(), 1);
}

#[test]
fn concurrent_checkpoints_on_one_repository_are_serialized_and_all_succeed() {
    let t = messy_repo();
    let d: PathBuf = t.path().to_path_buf();
    let handles: Vec<_> = (0..6)
        .map(|i| {
            let d = d.clone();
            std::thread::spawn(move || create_checkpoint(&d, &format!("parallel {i}")).unwrap().id)
        })
        .collect();
    let mut ids: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 6, "ids must be unique");
    assert_eq!(list_checkpoints(&d, 100).unwrap().len(), 6);
    git(&d, &["fsck", "--strict", "--no-dangling"]);
}


// ---------------------------------------------------------------------------------------------
// Final-gate tests: permissions, skipped tracked files, TOCTOU, symlink / dir rollback, usable pre-restore
// ---------------------------------------------------------------------------------------------

fn mode_of(dir: &Path, rel: &str) -> u32 {
    std::fs::symlink_metadata(dir.join(rel)).unwrap().permissions().mode() & 0o7777
}

fn small_repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    git(d, &["init", "-q"]);
    write(d, "a.txt", "a1\n");
    write(d, "secret.env", "KEY=1\n");
    chmod(d, "secret.env", 0o600);
    write(d, "run.sh", "#!/bin/sh\n");
    chmod(d, "run.sh", 0o755);
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "c"]);
    t
}

/// Rewrites one entry of an existing checkpoint's tree to a hostile/unwritable symlink (target contains
/// NUL, which `symlink(2)` rejects) and re-points the checkpoint ref at the new commit.
fn poison_entry_with_bad_symlink(d: &Path, cp_id: &str, entry: &str) {
    let repo = git2::Repository::open(d).unwrap();
    let ref_name = format!("refs/blaze/checkpoints/{cp_id}");
    let commit = repo.find_reference(&ref_name).unwrap().peel_to_commit().unwrap();
    let tree = commit.tree().unwrap();
    let blob = repo.blob(b"x\0y").unwrap();
    let mut tb = repo.treebuilder(Some(&tree)).unwrap();
    tb.insert(entry, blob, 0o120000).unwrap();
    let new_tree = repo.find_tree(tb.write().unwrap()).unwrap();
    let parents: Vec<git2::Commit> = commit.parents().collect();
    let parent_refs: Vec<&git2::Commit> = parents.iter().collect();
    let new_commit = repo
        .commit(None, &commit.author(), &commit.committer(), commit.message().unwrap(), &new_tree, &parent_refs)
        .unwrap();
    repo.reference(&ref_name, new_commit, true, "test: poison").unwrap();
}

#[test]
fn restore_keeps_permission_bits_and_follows_checkpoint_exec_bit() {
    let t = small_repo();
    let d = t.path();
    write(d, "secret.env", "KEY=2\n");
    write(d, "run.sh", "#!/bin/sh\necho 2\n");
    let cp = create_checkpoint(d, "perms").unwrap(); // run.sh exec, secret.env 0600
    write(d, "secret.env", "KEY=3\n");
    chmod(d, "secret.env", 0o640); // user changed perms afterwards: owner/group bits must be kept
    write(d, "run.sh", "#!/bin/sh\necho 3\n");
    chmod(d, "run.sh", 0o644); // exec bit lost after the checkpoint
    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();
    assert_eq!(read(d, "secret.env"), "KEY=2\n");
    assert_eq!(mode_of(d, "secret.env"), 0o640, "restore must not widen/normalise an existing file's permission bits");
    assert_eq!(read(d, "run.sh"), "#!/bin/sh\necho 2\n");
    assert_ne!(mode_of(d, "run.sh") & 0o111, 0, "checkpoint had the exec bit; restore must bring it back");
    assert_eq!(mode_of(d, "run.sh") & 0o444, 0o444 & mode_of(d, "run.sh"));
    // a deleted 0600 file comes back with default (non-widened beyond 0644) permissions
    std::fs::remove_file(d.join("secret.env")).unwrap();
    let plan = plan_restore(d, &cp.id).unwrap();
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap();
    assert_eq!(mode_of(d, "secret.env"), 0o644);
}

#[test]
fn skipped_tracked_file_never_comes_back_with_stale_head_content() {
    let t = small_repo();
    let d = t.path();
    // a.txt is tracked (HEAD content "a1\n"); make it larger than the (tiny) limit => not captured
    write(d, "a.txt", "this version is far larger than the limit\n");
    let cp = create_checkpoint_with(d, "partial", CheckpointKind::Manual, &CheckpointOptions { max_file_bytes: 10 }).unwrap();
    assert!(cp.skipped.iter().any(|s| s.path == "a.txt"), "{:?}", cp.skipped);
    let ls = git(d, &["ls-tree", "-r", "--name-only", &format!("refs/blaze/checkpoints/{}", cp.id)]);
    assert!(!ls.lines().any(|l| l == "a.txt"), "checkpoint tree must not carry the stale HEAD version of a skipped file:\n{ls}");

    // later the file is small again (and different): restore must neither write HEAD's content nor delete it
    write(d, "a.txt", "latest\n");
    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(!plan.changes.iter().any(|c| c.path == "a.txt"), "{:?}", plan.changes);
    assert!(plan.warnings.iter().any(|w| w.contains("a.txt")), "{:?}", plan.warnings);
    restore_checkpoint(d, &cp.id, &plan.plan_token, true).ok();
    assert_eq!(read(d, "a.txt"), "latest\n");
}

#[test]
fn restore_aborts_cleanly_when_the_tree_changes_between_plan_and_safety_snapshot() {
    let t = small_repo();
    let d = t.path();
    write(d, "a.txt", "a2\n");
    let cp = create_checkpoint(d, "cp").unwrap();
    write(d, "a.txt", "a3\n");
    let plan = plan_restore(d, &cp.id).unwrap();
    let before = list_checkpoints(d, 50).unwrap().len();
    let mut fired = false;
    let err = universe_git::restore_checkpoint_hooked(d, &cp.id, &plan.plan_token, true, &mut |stage| {
        if stage == "before-pre-restore" {
            fired = true;
            write(d, "a.txt", "USER EDIT AFTER PLAN\n"); // a real concurrent edit
        }
    })
    .unwrap_err()
    .to_string();
    assert!(fired);
    assert!(err.contains("değişti") && err.contains("hiçbir şey geri yüklenmedi"), "{err}");
    assert_eq!(read(d, "a.txt"), "USER EDIT AFTER PLAN\n", "the concurrent edit must survive");
    // the safety copy that WAS taken contains the user's edit, so even that is recoverable
    let pre = list_checkpoints(d, 50).unwrap();
    assert_eq!(pre.len(), before + 1);
    let show = git(d, &["show", &format!("refs/blaze/checkpoints/{}:a.txt", pre[0].id)]);
    assert_eq!(show, "USER EDIT AFTER PLAN\n");
}

#[test]
fn restore_detects_an_edit_made_right_before_a_path_is_changed_and_rolls_back_the_rest() {
    let t = small_repo();
    let d = t.path();
    write(d, "a.txt", "a2\n");
    write(d, "z.txt", "z2\n");
    let cp = create_checkpoint(d, "cp").unwrap();
    write(d, "a.txt", "a3\n");
    write(d, "z.txt", "z3\n");
    let plan = plan_restore(d, &cp.id).unwrap();
    assert_eq!(plan.changes.len(), 2);
    let err = universe_git::restore_checkpoint_hooked(d, &cp.id, &plan.plan_token, true, &mut |stage| {
        if stage == "before-change:z.txt" {
            write(d, "z.txt", "USER TYPED THIS\n");
        }
    })
    .unwrap_err()
    .to_string();
    assert!(err.contains("z.txt") && err.contains("plan oluşturulduktan sonra"), "{err}");
    assert_eq!(read(d, "z.txt"), "USER TYPED THIS\n", "the user's late edit must NOT be overwritten nor rolled back");
    assert_eq!(read(d, "a.txt"), "a3\n", "the already applied a.txt must be rolled back");
}

#[test]
fn symlink_restore_failure_leaves_the_old_entry_and_rolls_back_the_rest() {
    let t = small_repo();
    let d = t.path();
    write(d, "a.txt", "a2\n");
    symlink("target1", d.join("lnk")).unwrap();
    let cp = create_checkpoint(d, "cp").unwrap();
    poison_entry_with_bad_symlink(d, &cp.id, "lnk"); // restoring `lnk` must now fail inside symlink(2)
    write(d, "a.txt", "a3\n");
    std::fs::remove_file(d.join("lnk")).unwrap();
    write(d, "lnk", "plain file the user has now\n");
    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert!(plan.changes.iter().any(|c| c.path == "lnk") && plan.changes.iter().any(|c| c.path == "a.txt"));
    let err = restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap_err().to_string();
    assert!(err.contains("lnk") && err.contains("symlink oluşturulamadı"), "{err}");
    assert_eq!(read(d, "a.txt"), "a3\n", "applied a.txt rolled back");
    let meta = std::fs::symlink_metadata(d.join("lnk")).unwrap();
    assert!(meta.is_file() && !meta.file_type().is_symlink(), "old entry must be untouched");
    assert_eq!(read(d, "lnk"), "plain file the user has now\n");
    assert!(!std::fs::read_dir(d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("blaze-restore")));

    // the pre-restore checkpoint of the FAILED restore is usable: simulate a half-applied restore, then undo it with it
    let pre = list_checkpoints(d, 50).unwrap().into_iter().find(|c| c.kind == CheckpointKind::PreRestore).expect("pre-restore checkpoint");
    write(d, "a.txt", "a2 (half applied)\n");
    let plan2 = plan_restore(d, &pre.id).unwrap();
    assert!(plan2.blockers.is_empty(), "{:?}", plan2.blockers);
    restore_checkpoint(d, &pre.id, &plan2.plan_token, true).unwrap();
    assert_eq!(read(d, "a.txt"), "a3\n", "pre-restore checkpoint must bring back the exact pre-restore state");
    assert_eq!(read(d, "lnk"), "plain file the user has now\n");
}

#[test]
fn directory_replacement_failure_puts_the_directory_back_and_rolls_back_the_rest() {
    let t = small_repo();
    let d = t.path();
    write(d, "a.txt", "a2\n");
    symlink("target1", d.join("dd")).unwrap();
    let cp = create_checkpoint(d, "cp").unwrap();
    poison_entry_with_bad_symlink(d, &cp.id, "dd");
    write(d, "a.txt", "a3\n");
    std::fs::remove_file(d.join("dd")).unwrap();
    std::fs::create_dir(d.join("dd")).unwrap(); // an EMPTY directory sits where the checkpoint has a link
    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let err = restore_checkpoint(d, &cp.id, &plan.plan_token, true).unwrap_err().to_string();
    assert!(err.contains("dd") && err.contains("symlink oluşturulamadı"), "{err}");
    assert!(d.join("dd").is_dir() && !std::fs::symlink_metadata(d.join("dd")).unwrap().file_type().is_symlink(), "directory must be back");
    assert_eq!(read(d, "a.txt"), "a3\n");
}

#[test]
fn directory_with_unsnapshotted_ignored_content_in_the_way_blocks_the_whole_restore_before_anything_changes() {
    let t = small_repo();
    let d = t.path();
    write(d, ".gitignore", "*.log\n");
    symlink("target1", d.join("dd")).unwrap();
    write(d, "a.txt", "a2\n");
    let cp = create_checkpoint(d, "cp").unwrap();
    std::fs::remove_file(d.join("dd")).unwrap();
    write(d, "dd/precious.log", "precious (ignored => never snapshotted)\n");
    write(d, "a.txt", "a3\n");
    let plan = plan_restore(d, &cp.id).unwrap();
    assert!(plan.blockers.iter().any(|b| b.contains("dd")), "{:?}", plan.blockers);
    let before = list_checkpoints(d, 50).unwrap().len();
    assert!(restore_checkpoint(d, &cp.id, &plan.plan_token, true).is_err());
    assert_eq!(read(d, "dd/precious.log"), "precious (ignored => never snapshotted)\n");
    assert_eq!(read(d, "a.txt"), "a3\n");
    assert_eq!(list_checkpoints(d, 50).unwrap().len(), before, "a blocked restore must not even create a pre-restore checkpoint");
}
