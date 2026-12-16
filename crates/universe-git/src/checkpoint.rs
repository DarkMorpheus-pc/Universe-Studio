//! Blaze checkpoints: full working-tree snapshots stored under `refs/blaze/checkpoints/`.
//!
//! # Snapshot model (what is / is not captured)
//!
//! | Kind of content                  | Captured | Notes                                                      |
//! |----------------------------------|----------|------------------------------------------------------------|
//! | tracked, unchanged               | yes      | via HEAD tree                                              |
//! | tracked, modified (unstaged)     | yes      | file content as it is on disk                              |
//! | staged changes                   | yes      | worktree content + the INDEX tree is stored separately     |
//! | untracked (not ignored) files    | yes      |                                                            |
//! | tracked files deleted on disk    | yes      | absent from the snapshot tree                              |
//! | symlinks / executable bit        | yes      | stored as mode 120000 / 100755                             |
//! | ignored files                    | NO       | never read, never overwritten (restore refuses to clobber) |
//! | nested git repositories          | NO       | reported in `skipped`                                      |
//! | files > `max_file_bytes`         | NO       | reported in `skipped`, checkpoint marked `partial`         |
//! | submodule commit pointers        | HEAD's   | taken from HEAD, local submodule moves are not captured    |
//!
//! Creating a checkpoint never touches the user's HEAD, branches, stash, `.git/index` or files:
//! the tree is assembled in an in-memory index and only new objects + one new ref are written.
use crate::status::{map_git_err, open_repo};
use chrono::{TimeZone, Utc};
use git2::{Index, IndexEntry, IndexTime, Oid, Repository, Signature, StatusOptions};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use universe_core::{StudioError, StudioResult};

pub const CHECKPOINT_REF_PREFIX: &str = "refs/blaze/checkpoints/";
const MAX_RECORDED_SKIPS: usize = 50;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CheckpointKind {
    Manual,
    /// Safety snapshot taken automatically right before a restore.
    PreRestore,
    /// Taken automatically (e.g. before an AI patch).
    Auto,
}

impl CheckpointKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::PreRestore => "pre-restore",
            Self::Auto => "auto",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "pre-restore" => Self::PreRestore,
            "auto" => Self::Auto,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedItem {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointInfo {
    pub id: String,
    pub ref_name: String,
    pub oid: String,
    pub short_oid: String,
    pub label: String,
    pub kind: CheckpointKind,
    pub created_utc: String,
    pub head_oid: Option<String>,
    pub branch: Option<String>,
    pub file_count: usize,
    pub skipped: Vec<SkippedItem>,
    /// Real number of skipped items; `skipped` itself is capped (MAX_RECORDED_SKIPS).
    pub skipped_total: usize,
    /// True if something could not be captured (large file / nested repo / index conflicts).
    pub partial: bool,
    pub index_captured: bool,
}

#[derive(Debug, Clone)]
pub struct CheckpointOptions {
    pub max_file_bytes: u64,
}

impl Default for CheckpointOptions {
    fn default() -> Self {
        Self {
            max_file_bytes: 100 * 1024 * 1024,
        }
    }
}

type LockMap = Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>;

/// Serializes checkpoint / restore operations per repository.
pub(crate) fn repo_lock(root: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<LockMap> = OnceLock::new();
    let key = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut map = LOCKS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|p| p.into_inner());
    Arc::clone(map.entry(key).or_insert_with(|| Arc::new(Mutex::new(()))))
}

pub(crate) struct Snapshot {
    pub tree: Oid,
    pub files: usize,
    pub skipped: Vec<SkippedItem>,
    /// paths (as stored in the tree) that the snapshot deliberately does not know about
    pub skipped_paths: HashSet<String>,
}

fn is_exec(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

fn make_entry(path: &str, mode: u32, id: Oid, size: u64) -> IndexEntry {
    IndexEntry {
        ctime: IndexTime::new(0, 0),
        mtime: IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: size.min(u64::from(u32::MAX)) as u32,
        id,
        flags: path.len().min(0xFFF) as u16,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}

/// Builds a tree describing the CURRENT working directory without touching the real index.
pub(crate) fn snapshot_worktree(repo: &Repository, opts: &CheckpointOptions) -> StudioResult<Snapshot> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| StudioError::Git("Çalışma dizini olmayan repository".into()))?
        .to_path_buf();

    // start from HEAD (so unchanged tracked files are included) in a purely in-memory index
    let mut idx = Index::new().map_err(map_git_err)?;
    if let Ok(head) = repo.head()
        && let Ok(tree) = head.peel_to_tree()
    {
        idx.read_tree(&tree).map_err(map_git_err)?;
    }

    let mut so = StatusOptions::new();
    so.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .include_unmodified(false);
    let statuses = repo.statuses(Some(&mut so)).map_err(map_git_err)?;

    let mut skipped = Vec::new();
    let mut skipped_paths = HashSet::new();
    for s in statuses.iter() {
        let Some(path) = s.path() else {
            skipped.push(SkippedItem {
                path: String::from_utf8_lossy(s.path_bytes()).to_string(),
                reason: "UTF-8 olmayan dosya adı".into(),
            });
            continue;
        };
        if path.ends_with('/') {
            let dir = path.trim_end_matches('/').to_string();
            skipped_paths.insert(dir.clone());
            skipped.push(SkippedItem {
                path: dir,
                reason: "iç içe git repository (checkpoint kapsamı dışı)".into(),
            });
            continue;
        }
        let abs = workdir.join(path);
        // files below a symlinked directory are "deleted" for git; never read through the link
        let meta_result = if crate::pathsafe::has_symlink_ancestor(&workdir, path) {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        } else {
            std::fs::symlink_metadata(&abs)
        };
        match meta_result {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let _ = idx.remove_path(Path::new(path)); // deleted on disk
            }
            Err(e) => {
                // never let the HEAD version of a file we could not read stand in for its real content
                let _ = idx.remove_path(Path::new(path));
                skipped_paths.insert(path.to_string());
                skipped.push(SkippedItem {
                    path: path.to_string(),
                    reason: format!("okunamadı: {e}"),
                });
            }
            Ok(meta) => {
                let ft = meta.file_type();
                if ft.is_dir() {
                    skipped_paths.insert(path.to_string());
                    skipped.push(SkippedItem {
                        path: path.to_string(),
                        reason: "dizin / submodule (checkpoint kapsamı dışı)".into(),
                    });
                } else if ft.is_symlink() {
                    let target = std::fs::read_link(&abs).map_err(StudioError::from)?;
                    #[cfg(unix)]
                    let bytes = {
                        use std::os::unix::ffi::OsStrExt;
                        target.as_os_str().as_bytes().to_vec()
                    };
                    #[cfg(not(unix))]
                    let bytes = target.to_string_lossy().as_bytes().to_vec();
                    let blob = repo.blob(&bytes).map_err(map_git_err)?;
                    idx.add(&make_entry(path, 0o120000, blob, bytes.len() as u64))
                        .map_err(map_git_err)?;
                } else if meta.len() > opts.max_file_bytes {
                    // same: no stale HEAD content for an oversize tracked file
                    let _ = idx.remove_path(Path::new(path));
                    skipped_paths.insert(path.to_string());
                    skipped.push(SkippedItem {
                        path: path.to_string(),
                        reason: format!("dosya çok büyük ({} bayt > {} bayt limit)", meta.len(), opts.max_file_bytes),
                    });
                } else {
                    let bytes = std::fs::read(&abs).map_err(StudioError::from)?;
                    let blob = repo.blob(&bytes).map_err(map_git_err)?;
                    let mode = if is_exec(&meta) { 0o100755 } else { 0o100644 };
                    idx.add(&make_entry(path, mode, blob, bytes.len() as u64))
                        .map_err(map_git_err)?;
                }
            }
        }
    }
    let files = idx.len();
    let tree = idx.write_tree_to(repo).map_err(map_git_err)?;
    Ok(Snapshot {
        tree,
        files,
        skipped,
        skipped_paths,
    })
}

/// Writes a tree for the real index WITHOUT writing the index file. None if the index has conflicts.
pub(crate) fn index_tree(repo: &Repository) -> Option<Oid> {
    let mut idx = repo.index().ok()?;
    if idx.has_conflicts() {
        return None;
    }
    idx.write_tree().ok()
}

fn signature(repo: &Repository) -> StudioResult<Signature<'static>> {
    repo.signature()
        .map(|s| Signature::now(s.name().unwrap_or("Universe Motion Studio"), s.email().unwrap_or("studio@blazeos.local")))
        .unwrap_or_else(|_| Signature::now("Universe Motion Studio", "studio@blazeos.local"))
        .map_err(map_git_err)
}

fn sanitize_label(label: &str) -> String {
    let one_line: String = label.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let trimmed = one_line.trim();
    if trimmed.is_empty() {
        "checkpoint".to_string()
    } else {
        trimmed.chars().take(200).collect()
    }
}

/// Creates a checkpoint with default options.
pub fn create_checkpoint(repo_root: &Path, label: &str) -> StudioResult<CheckpointInfo> {
    create_checkpoint_with(repo_root, label, CheckpointKind::Manual, &CheckpointOptions::default())
}

pub fn create_checkpoint_with(
    repo_root: &Path,
    label: &str,
    kind: CheckpointKind,
    opts: &CheckpointOptions,
) -> StudioResult<CheckpointInfo> {
    let lock = repo_lock(repo_root);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let repo = open_repo(repo_root)?;
    create_checkpoint_locked(&repo, label, kind, opts)
}

pub(crate) fn create_checkpoint_locked(
    repo: &Repository,
    label: &str,
    kind: CheckpointKind,
    opts: &CheckpointOptions,
) -> StudioResult<CheckpointInfo> {
    let label = sanitize_label(label);
    let snapshot = snapshot_worktree(repo, opts)?;
    let index_oid = index_tree(repo);

    let head_commit = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let head_oid = head_commit.as_ref().map(|c| c.id().to_string());
    let branch = match repo.head() {
        Ok(h) if h.is_branch() => h.shorthand().map(ToString::to_string),
        Ok(_) => Some("(detached)".to_string()),
        Err(_) => Some("(unborn)".to_string()),
    };
    let sig = signature(repo)?;

    // index tree is kept reachable as the 2nd parent so `git gc` can never drop it
    let mut parents: Vec<git2::Commit> = Vec::new();
    if let Some(h) = &head_commit {
        parents.push(h.clone());
    }
    if let Some(oid) = index_oid {
        let tree = repo.find_tree(oid).map_err(map_git_err)?;
        let parent_refs: Vec<&git2::Commit> = head_commit.iter().collect();
        let index_commit = repo
            .commit(None, &sig, &sig, "blaze checkpoint: index state", &tree, &parent_refs)
            .map_err(map_git_err)?;
        parents.push(repo.find_commit(index_commit).map_err(map_git_err)?);
    }

    let partial = !snapshot.skipped.is_empty() || index_oid.is_none();
    let mut message = format!(
        "blaze checkpoint: {label}\n\nBlaze-Checkpoint-Version: 1\nBlaze-Kind: {}\nBlaze-Label: {label}\nBlaze-Head: {}\nBlaze-Branch: {}\nBlaze-Index-Tree: {}\nBlaze-Files: {}\nBlaze-Skipped: {}\n",
        kind.as_str(),
        head_oid.clone().unwrap_or_else(|| "none".into()),
        branch.clone().unwrap_or_else(|| "none".into()),
        index_oid.map(|o| o.to_string()).unwrap_or_else(|| "none".into()),
        snapshot.files,
        snapshot.skipped.len(),
    );
    for item in snapshot.skipped.iter().take(MAX_RECORDED_SKIPS) {
        let safe_path: String = item.path.chars().filter(|c| !c.is_control()).collect();
        message.push_str(&format!("Blaze-Skipped-Item: {safe_path}\t{}\n", item.reason));
    }

    let tree = repo.find_tree(snapshot.tree).map_err(map_git_err)?;
    let parent_refs: Vec<&git2::Commit> = parents.iter().collect();
    let oid = repo
        .commit(None, &sig, &sig, &message, &tree, &parent_refs)
        .map_err(map_git_err)?;

    let id = format!(
        "{:013}-{}",
        Utc::now().timestamp_millis(),
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let ref_name = format!("{CHECKPOINT_REF_PREFIX}{id}");
    repo.reference(&ref_name, oid, false, &format!("blaze checkpoint: {label}"))
        .map_err(map_git_err)?;

    Ok(CheckpointInfo {
        id,
        ref_name,
        oid: oid.to_string(),
        short_oid: oid.to_string().chars().take(7).collect(),
        label,
        kind,
        created_utc: Utc::now().to_rfc3339(),
        head_oid,
        branch,
        file_count: snapshot.files,
        skipped_total: snapshot.skipped.len(),
        skipped: snapshot.skipped.into_iter().take(MAX_RECORDED_SKIPS).collect(),
        partial,
        index_captured: index_oid.is_some(),
    })
}

fn trailer<'a>(message: &'a str, key: &str) -> Option<&'a str> {
    message
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{key}: ")))
}

pub(crate) fn parse_checkpoint(repo: &Repository, id: &str, commit: &git2::Commit) -> Option<CheckpointInfo> {
    let msg = commit.message()?;
    trailer(msg, "Blaze-Checkpoint-Version")?;
    let none_to_opt = |s: &str| if s == "none" { None } else { Some(s.to_string()) };
    let skipped: Vec<SkippedItem> = msg
        .lines()
        .filter_map(|l| l.strip_prefix("Blaze-Skipped-Item: "))
        .filter_map(|rest| {
            let (p, r) = rest.split_once('\t')?;
            Some(SkippedItem { path: p.to_string(), reason: r.to_string() })
        })
        .collect();
    let skipped_total: usize = trailer(msg, "Blaze-Skipped").and_then(|s| s.parse().ok()).unwrap_or(skipped.len());
    let index_captured = trailer(msg, "Blaze-Index-Tree").is_some_and(|s| s != "none");
    let _ = repo;
    Some(CheckpointInfo {
        id: id.to_string(),
        ref_name: format!("{CHECKPOINT_REF_PREFIX}{id}"),
        oid: commit.id().to_string(),
        short_oid: commit.id().to_string().chars().take(7).collect(),
        label: trailer(msg, "Blaze-Label").unwrap_or("checkpoint").to_string(),
        kind: CheckpointKind::parse(trailer(msg, "Blaze-Kind").unwrap_or("manual")),
        created_utc: Utc
            .timestamp_opt(commit.time().seconds(), 0)
            .single()
            .map(|d| d.to_rfc3339())
            .unwrap_or_default(),
        head_oid: trailer(msg, "Blaze-Head").and_then(none_to_opt),
        branch: trailer(msg, "Blaze-Branch").and_then(none_to_opt),
        file_count: trailer(msg, "Blaze-Files").and_then(|s| s.parse().ok()).unwrap_or(0),
        partial: skipped_total > 0 || !index_captured,
        skipped_total: skipped_total.max(skipped.len()),
        skipped,
        index_captured,
    })
}

/// Lists checkpoints, newest first.
pub fn list_checkpoints(repo_root: &Path, limit: usize) -> StudioResult<Vec<CheckpointInfo>> {
    let repo = match open_repo(repo_root) {
        Ok(r) => r,
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    let refs = repo
        .references_glob(&format!("{CHECKPOINT_REF_PREFIX}*"))
        .map_err(map_git_err)?;
    for r in refs.flatten() {
        let Some(name) = r.name() else { continue };
        let id = name.trim_start_matches(CHECKPOINT_REF_PREFIX).to_string();
        let Ok(commit) = r.peel_to_commit() else { continue };
        if let Some(info) = parse_checkpoint(&repo, &id, &commit) {
            out.push(info);
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out.truncate(limit);
    Ok(out)
}

pub(crate) fn find_checkpoint<'r>(
    repo: &'r Repository,
    id: &str,
) -> StudioResult<(CheckpointInfo, git2::Commit<'r>)> {
    if id.is_empty() || id.contains('/') || id.contains("..") || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(StudioError::NotFound(format!("Geçersiz checkpoint kimliği: {id:?}")));
    }
    let reference = repo
        .find_reference(&format!("{CHECKPOINT_REF_PREFIX}{id}"))
        .map_err(|_| StudioError::NotFound(format!("Checkpoint bulunamadı: {id}")))?;
    let commit = reference.peel_to_commit().map_err(map_git_err)?;
    let info = parse_checkpoint(repo, id, &commit)
        .ok_or_else(|| StudioError::Git(format!("{id} geçerli bir Blaze checkpoint'i değil")))?;
    Ok((info, commit))
}
