//! Safe, user-confirmed checkpoint restore.
//!
//! Flow: `plan_restore` (read-only) -> user reviews changes/blockers -> `restore_checkpoint(token, confirm=true)`.
//! The plan token is a hash over the checkpoint AND the full current working-tree content, so any
//! edit made after the plan invalidates it. Before a single file is touched a `pre-restore`
//! checkpoint of the current state is created. Restore is NOT atomic (see `RestoreResult`): a failure
//! triggers a best-effort rollback from that pre-restore checkpoint.
use crate::checkpoint::{
    CheckpointInfo, CheckpointKind, CheckpointOptions, Snapshot, create_checkpoint_locked, find_checkpoint, repo_lock,
    snapshot_worktree,
};
use crate::pathsafe::{check_ancestors, validate_relative};
use crate::status::{map_git_err, open_repo};
use git2::{DiffOptions, ObjectType, Oid, Repository, RepositoryState, Tree};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use universe_core::{StudioError, StudioResult};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RestoreAction {
    Write,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreChange {
    pub path: String,
    pub action: RestoreAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestorePlan {
    pub checkpoint: CheckpointInfo,
    pub changes: Vec<RestoreChange>,
    /// Any blocker makes `restore_checkpoint` refuse. They explain what would be lost/unsafe.
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub plan_token: String,
    pub index_will_be_restored: bool,
    pub head_matches: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    /// The state that existed just before the restore. Restoring THIS undoes the restore.
    pub pre_restore_checkpoint: CheckpointInfo,
    pub applied: usize,
    pub index_restored: bool,
    pub warnings: Vec<String>,
}

fn mode_is_gitlink(mode: u32) -> bool {
    mode == 0o160000
}

fn under_any(path: &str, set: &HashSet<String>) -> bool {
    set.iter().any(|s| path == s || path.starts_with(&format!("{s}/")))
}

fn list_files_recursive(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let child_rel = format!("{rel}/{name}");
        match e.file_type() {
            Ok(ft) if ft.is_dir() => list_files_recursive(&e.path(), &child_rel, out),
            _ => out.push(child_rel),
        }
    }
}

fn index_tree_oid(commit: &git2::Commit) -> Option<Oid> {
    commit
        .message()?
        .lines()
        .find_map(|l| l.strip_prefix("Blaze-Index-Tree: "))
        .and_then(|s| Oid::from_str(s.trim()).ok())
}

fn compute_plan(repo: &Repository, workdir: &Path, id: &str) -> StudioResult<(RestorePlan, Snapshot)> {
    let (info, commit) = find_checkpoint(repo, id)?;
    let target_tree = commit.tree().map_err(map_git_err)?;
    let cur = snapshot_worktree(repo, &CheckpointOptions::default())?;
    let cur_tree = repo.find_tree(cur.tree).map_err(map_git_err)?;

    let mut dopts = DiffOptions::new();
    dopts.include_typechange(true);
    let diff = repo
        .diff_tree_to_tree(Some(&cur_tree), Some(&target_tree), Some(&mut dopts))
        .map_err(map_git_err)?;

    let ckpt_skipped: HashSet<String> = info.skipped.iter().map(|s| s.path.clone()).collect();
    let mut changes: Vec<RestoreChange> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut blockers: Vec<String> = Vec::new();
    for delta in diff.deltas() {
        let (file, action) = match delta.status() {
            git2::Delta::Deleted => (delta.old_file(), RestoreAction::Delete),
            git2::Delta::Added | git2::Delta::Modified | git2::Delta::Typechange | git2::Delta::Renamed | git2::Delta::Copied => {
                (delta.new_file(), RestoreAction::Write)
            }
            _ => continue,
        };
        let Some(path) = file.path().and_then(|p| p.to_str()) else {
            blockers.push("UTF-8 olmayan bir dosya adı geri yüklenemez".into());
            continue;
        };
        if mode_is_gitlink(u32::from(file.mode())) {
            warnings.push(format!("'{path}' bir submodule işaretçisi; geri yüklenmedi"));
            continue;
        }
        if action == RestoreAction::Delete && under_any(path, &ckpt_skipped) {
            // the checkpoint never saw this file (too large / nested repo): "absent from the checkpoint"
            // must NOT be read as "delete it"
            warnings.push(format!("'{path}' checkpoint kapsamı dışındaydı; silinmeden bırakıldı"));
            continue;
        }
        if action == RestoreAction::Delete && info.skipped_total > info.skipped.len() {
            blockers.push(format!(
                "'{path}': checkpoint {} atlanan öğe kaydetti ama yalnızca {} tanesi listelenebildi; bu dosyanın checkpoint'te gerçekten yok olup olmadığı bilinemiyor, silinmeyecek",
                info.skipped_total,
                info.skipped.len()
            ));
            continue;
        }
        if action == RestoreAction::Write && under_any(path, &ckpt_skipped) {
            blockers.push(format!(
                "'{path}': checkpoint'te kapsam dışı olarak işaretli bir yol için içerik yazılmak isteniyor (eski/güvenilmez içerik riski)"
            ));
            continue;
        }
        changes.push(RestoreChange { path: path.to_string(), action });
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));

    if repo.state() != RepositoryState::Clean {
        blockers.push(format!(
            "Repository şu an '{:?}' durumunda (merge/rebase/cherry-pick sürüyor); önce bunu tamamlayın veya iptal edin",
            repo.state()
        ));
    }

    let deleting: HashSet<String> = changes
        .iter()
        .filter(|c| c.action == RestoreAction::Delete)
        .map(|c| c.path.clone())
        .collect();

    for change in &changes {
        let path = &change.path;
        if let Err(why) = validate_relative(path) {
            blockers.push(format!("'{path}': güvensiz yol ({why})"));
            continue;
        }
        if under_any(path, &cur.skipped_paths) {
            blockers.push(format!(
                "'{path}': checkpoint kapsamı dışındaki bir öğeyle (iç içe repo / büyük dosya) çakışıyor"
            ));
            continue;
        }
        if let Err(why) = check_ancestors(workdir, path, &deleting) {
            blockers.push(format!("'{path}': {why}"));
            continue;
        }
        if change.action == RestoreAction::Write {
            let abs = workdir.join(path);
            // below a symlinked directory the path resolves OUTSIDE the workspace; that link is scheduled
            // for deletion (check_ancestors above accepted it), so nothing at this path will exist later
            let resolves_through_symlink = crate::pathsafe::has_symlink_ancestor(workdir, path);
            if !resolves_through_symlink && let Ok(meta) = std::fs::symlink_metadata(&abs) {
                let known = cur_tree.get_path(Path::new(path)).is_ok();
                if meta.is_dir() {
                    let mut inside = Vec::new();
                    list_files_recursive(&abs, path, &mut inside);
                    if let Some(extra) = inside.iter().find(|f| !deleting.contains(*f)) {
                        blockers.push(format!(
                            "'{path}' bir dizin ve içinde geri yüklemenin sileceği/ezeceği snapshot dışı içerik var ('{extra}')"
                        ));
                    }
                } else if !known {
                    blockers.push(format!(
                        "'{path}': bu dosya snapshot'a alınmamış (ignore edilmiş veya kapsam dışı) ve geri yükleme üzerine yazardı; veri kaybı riski"
                    ));
                }
            }
        }
    }

    let head_now = repo.head().ok().and_then(|h| h.target()).map(|o| o.to_string());
    let head_matches = head_now == info.head_oid;
    if !head_matches {
        warnings.push(format!(
            "HEAD checkpoint'ten sonra değişmiş (checkpoint: {}, şimdi: {}). Branch/HEAD'e dokunulmaz; yalnızca çalışma ağacı geri yüklenir",
            info.head_oid.as_deref().map(|s| &s[..7.min(s.len())]).unwrap_or("yok"),
            head_now.as_deref().map(|s| &s[..7.min(s.len())]).unwrap_or("yok"),
        ));
    }
    if !info.skipped.is_empty() {
        warnings.push(format!(
            "Bu checkpoint kısmi: {} öğe kaydedilemedi (bkz. skipped)",
            info.skipped.len()
        ));
    }
    if !info.index_captured {
        warnings.push("Checkpoint'te index durumu yok; staged/unstaged ayrımı geri yüklenmeyecek".into());
    }

    // token binds: checkpoint, full current content, target content, index, and the exact change list
    let mut material = format!(
        "v1\n{}\n{}\n{}\n{}\n",
        commit.id(),
        cur.tree,
        target_tree.id(),
        crate::checkpoint::index_tree(repo).map(|o| o.to_string()).unwrap_or_default()
    );
    for c in &changes {
        material.push_str(&format!("{:?}\t{}\n", c.action, c.path));
    }
    for s in &cur.skipped {
        material.push_str(&format!("skip\t{}\n", s.path));
    }
    let token = Oid::hash_object(ObjectType::Blob, material.as_bytes())
        .map_err(map_git_err)?
        .to_string();

    Ok((
        RestorePlan {
            index_will_be_restored: info.index_captured,
            checkpoint: info,
            changes,
            blockers,
            warnings,
            plan_token: token,
            head_matches,
        },
        cur,
    ))
}

/// Read-only: shows exactly what a restore would do and whether it is safe.
pub fn plan_restore(repo_root: &Path, id: &str) -> StudioResult<RestorePlan> {
    let lock = repo_lock(repo_root);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let repo = open_repo(repo_root)?;
    let workdir = repo.workdir().map(Path::to_path_buf).ok_or_else(|| StudioError::Git("bare repository".into()))?;
    Ok(compute_plan(&repo, &workdir, id)?.0)
}

fn parent_of(abs: &Path) -> PathBuf {
    abs.parent().map(Path::to_path_buf).unwrap_or_default()
}

fn prune_empty_parents(root: &Path, abs: &Path) {
    let mut cur = parent_of(abs);
    while cur != root && cur.starts_with(root) {
        let empty = std::fs::read_dir(&cur).map(|mut d| d.next().is_none()).unwrap_or(false);
        if !empty || std::fs::remove_dir(&cur).is_err() {
            break;
        }
        cur = parent_of(&cur);
    }
}

fn delete_path(root: &Path, path: &str) -> Result<(), String> {
    check_ancestors(root, path, &HashSet::new())?;
    let abs = root.join(path);
    match std::fs::symlink_metadata(&abs) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{path}: {e}")),
        Ok(meta) if meta.is_dir() => Ok(()), // never recursively delete directories
        Ok(_) => {
            std::fs::remove_file(&abs).map_err(|e| format!("{path} silinemedi: {e}"))?;
            prune_empty_parents(root, &abs);
            Ok(())
        }
    }
}

fn write_entry(repo: &Repository, root: &Path, path: &str, tree: &Tree) -> Result<(), String> {
    validate_relative(path)?;
    check_ancestors(root, path, &HashSet::new())?;
    let entry = tree.get_path(Path::new(path)).map_err(|e| format!("{path}: snapshot'ta yok ({e})"))?;
    let mode = entry.filemode() as u32;
    if mode_is_gitlink(mode) {
        return Ok(());
    }
    let blob = repo
        .find_blob(entry.id())
        .map_err(|e| format!("{path}: içerik okunamadı ({e})"))?;
    let abs = root.join(path);
    let parent = parent_of(&abs);
    std::fs::create_dir_all(&parent).map_err(|e| format!("{path}: dizin oluşturulamadı ({e})"))?;
    // re-check after creating directories (TOCTOU: nothing may have turned into a symlink)
    check_ancestors(root, path, &HashSet::new())?;

    let mut removed_empty_dir = false;
    if let Ok(meta) = std::fs::symlink_metadata(&abs)
        && meta.is_dir()
    {
        std::fs::remove_dir(&abs).map_err(|e| format!("{path}: hedefteki dizin boş değil ({e})"))?;
        removed_empty_dir = true;
    }

    let tmp = parent.join(format!(".blaze-restore-{}.tmp", uuid::Uuid::new_v4().simple()));
    let result = (|| -> Result<(), String> {
        if mode == 0o120000 {
            // atomic symlink replace: create the new link under a temp name, then rename over the old
            // entry. A failure at any point leaves the previous entry untouched.
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                let target = std::ffi::OsStr::from_bytes(blob.content());
                std::os::unix::fs::symlink(target, &tmp).map_err(|e| format!("{path}: symlink oluşturulamadı ({e})"))?;
                return std::fs::rename(&tmp, &abs).map_err(|e| format!("{path}: symlink yerine konamadı ({e})"));
            }
            #[cfg(not(unix))]
            {
                return Err(format!("{path}: symlink geri yükleme bu platformda desteklenmiyor"));
            }
        }
        // keep the permission bits the file has now (e.g. 0600 secrets); the executable bit follows
        // the checkpoint. New files get 0644 / 0755.
        #[cfg(unix)]
        let existing_mode = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::symlink_metadata(&abs)
                .ok()
                .filter(|m| m.is_file())
                .map(|m| m.permissions().mode() & 0o7777)
        };
        std::fs::write(&tmp, blob.content()).map_err(|e| format!("{path}: yazılamadı ({e})"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let want_exec = mode & 0o111 != 0;
            let base = existing_mode.unwrap_or(if want_exec { 0o755 } else { 0o644 });
            let perm = if want_exec { base | ((base & 0o444) >> 2) } else { base & !0o111 };
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(perm))
                .map_err(|e| format!("{path}: izinler ayarlanamadı ({e})"))?;
        }
        std::fs::rename(&tmp, &abs).map_err(|e| format!("{path}: yerine konamadı ({e})"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        if removed_empty_dir {
            let _ = std::fs::create_dir(&abs); // put the (empty) directory back
        }
    }
    result
}

/// True when the on-disk entry at `path` is exactly what `tree` records (or absent in both).
fn matches_tree(root: &Path, path: &str, tree: &Tree) -> bool {
    let abs = root.join(path);
    let meta = std::fs::symlink_metadata(&abs);
    match (tree.get_path(Path::new(path)), meta) {
        (Err(_), Err(e)) => e.kind() == std::io::ErrorKind::NotFound,
        (Ok(entry), Ok(m)) => {
            let bytes = if m.file_type().is_symlink() {
                #[cfg(unix)]
                {
                    use std::os::unix::ffi::OsStrExt;
                    std::fs::read_link(&abs).map(|t| t.as_os_str().as_bytes().to_vec()).ok()
                }
                #[cfg(not(unix))]
                {
                    None
                }
            } else if m.is_file() {
                std::fs::read(&abs).ok()
            } else {
                None
            };
            bytes.and_then(|b| git2::Oid::hash_object(git2::ObjectType::Blob, &b).ok()) == Some(entry.id())
        }
        _ => false,
    }
}

/// Immediately before a path is changed: it must still look exactly like the state the plan was made
/// from. Detects an editor/another process changing the file after the plan (closes most of the
/// TOCTOU window; the remaining gap is the few microseconds between this check and the rename).
fn verify_unchanged(root: &Path, path: &str, cur_tree: &Tree) -> Result<(), String> {
    if crate::pathsafe::has_symlink_ancestor(root, path) {
        return Ok(()); // resolved through a link scheduled for deletion; ancestors are re-checked on write
    }
    let abs = root.join(path);
    if let Ok(m) = std::fs::symlink_metadata(&abs)
        && m.is_dir()
    {
        return Ok(()); // empty directory about to be replaced; non-empty ones were blocked by the plan
    }
    if matches_tree(root, path, cur_tree) {
        Ok(())
    } else {
        Err(format!("{path}: dosya plan oluşturulduktan sonra başka bir yerde değiştirildi; bu dosyaya dokunulmadı"))
    }
}

/// Puts `path` back to what `tree` says (or deletes it if the tree has no such entry).
fn restore_path_from(repo: &Repository, root: &Path, path: &str, tree: &Tree) -> Result<(), String> {
    if tree.get_path(Path::new(path)).is_ok() {
        write_entry(repo, root, path, tree)
    } else {
        delete_path(root, path)
    }
}

pub fn restore_checkpoint(repo_root: &Path, id: &str, plan_token: &str, confirm: bool) -> StudioResult<RestoreResult> {
    restore_checkpoint_hooked(repo_root, id, plan_token, confirm, &mut |_| {})
}

/// Same as [`restore_checkpoint`], but calls `hook(stage)` at the points where a concurrent writer could
/// race the restore (`"before-pre-restore"`, `"before-change:<path>"`). Exists so tests can inject a real
/// concurrent edit at exactly that moment; production callers use [`restore_checkpoint`].
#[doc(hidden)]
pub fn restore_checkpoint_hooked(
    repo_root: &Path,
    id: &str,
    plan_token: &str,
    confirm: bool,
    hook: &mut dyn FnMut(&str),
) -> StudioResult<RestoreResult> {
    if !confirm {
        return Err(StudioError::Git(
            "Geri yükleme açık kullanıcı onayı olmadan yapılmaz (confirm=true gerekir)".into(),
        ));
    }
    let lock = repo_lock(repo_root);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let repo = open_repo(repo_root)?;
    let workdir = repo.workdir().map(Path::to_path_buf).ok_or_else(|| StudioError::Git("bare repository".into()))?;

    let (plan, cur) = compute_plan(&repo, &workdir, id)?;
    if plan.plan_token != plan_token {
        return Err(StudioError::Git(
            "Çalışma alanı plan oluşturulduktan sonra değişti; hiçbir şey geri yüklenmedi. Planı yeniden oluşturup tekrar onaylayın".into(),
        ));
    }
    if !plan.blockers.is_empty() {
        return Err(StudioError::Git(format!(
            "Geri yükleme güvenli değil, hiçbir dosyaya dokunulmadı:\n- {}",
            plan.blockers.join("\n- ")
        )));
    }

    let (_info, target_commit) = find_checkpoint(&repo, id)?;
    let target_tree = target_commit.tree().map_err(map_git_err)?;

    // 1. keep the current state: if this fails nothing has been touched yet
    hook("before-pre-restore");
    let pre = create_checkpoint_locked(
        &repo,
        &format!("Geri yükleme öncesi: {}", plan.checkpoint.label),
        CheckpointKind::PreRestore,
        &CheckpointOptions::default(),
    )?;
    let (_, pre_commit) = find_checkpoint(&repo, &pre.id)?;
    let pre_tree = pre_commit.tree().map_err(map_git_err)?;
    // TOCTOU: the safety snapshot must show exactly the state the plan was computed from. If anything
    // changed in between, nothing has been touched yet: abort.
    if pre_tree.id() != cur.tree {
        return Err(StudioError::Git(format!(
            "Çalışma alanı onay ile uygulama arasında değişti; hiçbir şey geri yüklenmedi. Planı yeniden oluşturun (güvenlik kopyası: {})",
            pre.id
        )));
    }
    let cur_tree = repo.find_tree(cur.tree).map_err(map_git_err)?;

    // 2. apply: deletions first (frees paths / directories), then writes
    let mut ordered: Vec<&crate::restore::RestoreChange> = plan.changes.iter().collect();
    ordered.sort_by_key(|c| (c.action == RestoreAction::Write, c.path.clone()));
    let mut applied: Vec<&str> = Vec::new();
    for change in ordered {
        hook(&format!("before-change:{}", change.path));
        let mut untouched = false;
        let res = match verify_unchanged(&workdir, &change.path, &cur_tree) {
            Err(e) => {
                untouched = true;
                Err(e)
            }
            Ok(()) => match change.action {
                RestoreAction::Delete => delete_path(&workdir, &change.path),
                RestoreAction::Write => write_entry(&repo, &workdir, &change.path, &target_tree),
            },
        };
        if let Err(err) = res {
            // best-effort rollback of what was ALREADY applied AND of the failing path itself: a
            // symlink replace or directory replace mutates before it can fail, so the failing path
            // may be half-changed. `restore_path_from` is idempotent, so re-applying the
            // pre-restore state to it is always safe.
            let mut rollback_errors = Vec::new();
            let failing: &str = change.path.as_str();
            for p in std::iter::once(failing).chain(applied.iter().rev().copied()) {
                if p == failing && (untouched || matches_tree(&workdir, p, &pre_tree)) {
                    continue; // the failing path was never touched: nothing to roll back
                }
                if let Err(e) = restore_path_from(&repo, &workdir, p, &pre_tree) {
                    rollback_errors.push(e);
                }
            }
            let rollback_note = if rollback_errors.is_empty() {
                format!(
                    "{} değişiklik (ve hatalı yol) geri alma işlemi hatasız tamamlandı; yine de bu işlem atomik değildir ve doğrulanmamıştır, emin olmak için '{}' kimlikli geri yükleme öncesi checkpoint'i kullanabilirsiniz",
                    applied.len(),
                    pre.id
                )
            } else {
                format!(
                    "GERİ ALMA DA KISMEN BAŞARISIZ ({}). Dosya sistemi işlemleri atomik değildir; durumu '{}' kimlikli geri yükleme öncesi checkpoint'ten kurtarabilirsiniz",
                    rollback_errors.join("; "),
                    pre.id
                )
            };
            return Err(StudioError::Git(format!(
                "Geri yükleme '{}' yolunda başarısız oldu: {err}. {rollback_note}. Geri yükleme öncesi checkpoint: {}",
                change.path, pre.id
            )));
        }
        applied.push(change.path.as_str());
    }

    // 3. staged/unstaged split: put the index back to the checkpointed index tree
    let mut warnings = plan.warnings.clone();
    let mut index_restored = false;
    if let Some(oid) = index_tree_oid(&target_commit) {
        match repo
            .find_tree(oid)
            .and_then(|t| repo.index().and_then(|mut idx| idx.read_tree(&t).and_then(|_| idx.write())))
        {
            Ok(()) => index_restored = true,
            Err(e) => warnings.push(format!(
                "Dosyalar geri yüklendi ama index geri yüklenemedi ({}); staged durumu elle kontrol edin",
                e.message()
            )),
        }
    }

    Ok(RestoreResult {
        pre_restore_checkpoint: pre,
        applied: applied.len(),
        index_restored,
        warnings,
    })
}
