use git2::{ErrorCode, Repository, Status, StatusOptions};
use serde::{Deserialize, Serialize};
use std::path::Path;
use universe_core::{StudioError, StudioResult};

pub(crate) fn map_git_err(e: git2::Error) -> StudioError {
    StudioError::Git(e.message().to_string())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    TypeChange,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusEntry {
    pub path: String,
    /// Change staged in the index (HEAD -> index).
    pub index: Option<ChangeKind>,
    /// Change in the working tree not yet staged (index -> worktree). Never set for untracked files.
    pub worktree: Option<ChangeKind>,
    pub untracked: bool,
    pub conflicted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusSummary {
    pub is_repo: bool,
    pub branch: Option<String>,
    pub head_oid: Option<String>,
    pub unborn: bool,
    pub entries: Vec<GitStatusEntry>,
    /// Entries that have a staged change.
    pub staged: usize,
    /// Entries with an unstaged modification / typechange / rename.
    pub unstaged: usize,
    /// Entries deleted (staged or not).
    pub deleted: usize,
    pub untracked: usize,
    pub conflicted: usize,
    /// Nested git repositories (not part of checkpoints, listed so the UI can say so).
    pub nested_repos: Vec<String>,
    pub checkpoint_count: usize,
}

fn index_kind(s: Status) -> Option<ChangeKind> {
    if s.contains(Status::INDEX_NEW) {
        Some(ChangeKind::Added)
    } else if s.contains(Status::INDEX_MODIFIED) {
        Some(ChangeKind::Modified)
    } else if s.contains(Status::INDEX_DELETED) {
        Some(ChangeKind::Deleted)
    } else if s.contains(Status::INDEX_RENAMED) {
        Some(ChangeKind::Renamed)
    } else if s.contains(Status::INDEX_TYPECHANGE) {
        Some(ChangeKind::TypeChange)
    } else {
        None
    }
}

fn worktree_kind(s: Status) -> Option<ChangeKind> {
    if s.contains(Status::WT_MODIFIED) {
        Some(ChangeKind::Modified)
    } else if s.contains(Status::WT_DELETED) {
        Some(ChangeKind::Deleted)
    } else if s.contains(Status::WT_RENAMED) {
        Some(ChangeKind::Renamed)
    } else if s.contains(Status::WT_TYPECHANGE) {
        Some(ChangeKind::TypeChange)
    } else {
        None
    }
}

/// Opens the repository whose root is exactly `repo_root` (no parent discovery: the IDE workspace
/// boundary must equal the repository boundary).
pub(crate) fn open_repo(repo_root: &Path) -> StudioResult<Repository> {
    let repo = Repository::open(repo_root).map_err(map_git_err)?;
    if repo.is_bare() {
        return Err(StudioError::Git("Bare repository desteklenmiyor".into()));
    }
    Ok(repo)
}

/// Initializes a Git repository if one does not already exist at `repo_root`.
pub fn init_repository(repo_root: &Path) -> StudioResult<()> {
    if repo_root.join(".git").exists() {
        return Ok(());
    }
    Repository::init(repo_root).map_err(map_git_err)?;
    Ok(())
}

/// Makes the very first REAL commit of a brand-new project (stages everything that is not ignored).
/// This is a normal commit on the current branch – not a checkpoint – and refuses to run on a repo
/// that already has commits.
pub fn create_initial_commit(repo_root: &Path, message: &str) -> StudioResult<String> {
    let repo = open_repo(repo_root)?;
    if repo.head().is_ok() {
        return Err(StudioError::Git("Repository zaten commit içeriyor".into()));
    }
    let mut index = repo.index().map_err(map_git_err)?;
    index
        .add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)
        .map_err(map_git_err)?;
    index.write().map_err(map_git_err)?;
    let tree = repo.find_tree(index.write_tree().map_err(map_git_err)?).map_err(map_git_err)?;
    let sig = repo
        .signature()
        .or_else(|_| git2::Signature::now("Universe Motion Studio", "studio@blazeos.local"))
        .map_err(map_git_err)?;
    let oid = repo
        .commit(Some("HEAD"), &sig, &sig, message, &tree, &[])
        .map_err(map_git_err)?;
    Ok(oid.to_string())
}

/// Real git status, with staged / unstaged / deleted / untracked / conflicted kept apart.
pub fn get_status(repo_root: &Path) -> StudioResult<GitStatusSummary> {
    let repo = match Repository::open(repo_root) {
        Ok(r) => r,
        Err(e) if e.code() == ErrorCode::NotFound => return Ok(GitStatusSummary::default()),
        Err(e) => return Err(map_git_err(e)),
    };

    let (branch, head_oid, unborn) = match repo.head() {
        Ok(head) => (
            if head.is_branch() {
                head.shorthand().map(ToString::to_string)
            } else {
                Some("HEAD (detached)".to_string())
            },
            head.target().map(|o| o.to_string()),
            false,
        ),
        Err(e) if e.code() == ErrorCode::UnbornBranch => {
            let name = repo
                .find_reference("HEAD")
                .ok()
                .and_then(|r| r.symbolic_target().map(|t| t.trim_start_matches("refs/heads/").to_string()));
            (name, None, true)
        }
        Err(e) => return Err(map_git_err(e)),
    };

    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .include_unmodified(false);
    let statuses = repo.statuses(Some(&mut opts)).map_err(map_git_err)?;

    let mut summary = GitStatusSummary {
        is_repo: true,
        branch,
        head_oid,
        unborn,
        ..GitStatusSummary::default()
    };

    for s in statuses.iter() {
        let st = s.status();
        let Some(path) = s.path() else { continue };
        if path.ends_with('/') {
            // an untracked *directory* entry == a nested repository (libgit2 does not descend into it)
            if repo_root.join(path).join(".git").exists() {
                summary.nested_repos.push(path.trim_end_matches('/').to_string());
            }
            continue;
        }
        let entry = GitStatusEntry {
            path: path.to_string(),
            index: index_kind(st),
            worktree: worktree_kind(st),
            untracked: st.contains(Status::WT_NEW),
            conflicted: st.contains(Status::CONFLICTED),
        };
        if entry.index.is_some() {
            summary.staged += 1;
        }
        if matches!(
            entry.worktree,
            Some(ChangeKind::Modified | ChangeKind::TypeChange | ChangeKind::Renamed)
        ) {
            summary.unstaged += 1;
        }
        if entry.index == Some(ChangeKind::Deleted) || entry.worktree == Some(ChangeKind::Deleted) {
            summary.deleted += 1;
        }
        if entry.untracked {
            summary.untracked += 1;
        }
        if entry.conflicted {
            summary.conflicted += 1;
        }
        summary.entries.push(entry);
    }
    summary.entries.sort_by(|a, b| a.path.cmp(&b.path));
    summary.nested_repos.sort();
    summary.checkpoint_count = crate::checkpoint::list_checkpoints(repo_root, usize::MAX)
        .map(|v| v.len())
        .unwrap_or(0);
    Ok(summary)
}
