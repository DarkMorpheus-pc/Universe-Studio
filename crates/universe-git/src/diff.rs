use crate::status::{ChangeKind, map_git_err, open_repo};
use git2::{DiffFormat, DiffOptions};
use serde::{Deserialize, Serialize};
use std::path::Path;
use universe_core::StudioResult;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DiffScope {
    /// index -> working tree (what `git diff` shows), untracked files included as additions.
    Unstaged,
    /// HEAD -> index (what `git diff --cached` shows).
    Staged,
    /// HEAD -> working tree (everything that differs from the last commit).
    Head,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    /// '+', '-' or ' '
    pub origin: char,
    pub content: String,
    pub old_lineno: Option<u32>,
    pub new_lineno: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub status: ChangeKind,
    pub is_binary: bool,
    pub additions: usize,
    pub deletions: usize,
    pub hunks: Vec<DiffHunk>,
    /// True when `max_lines` was reached for this file and the rest was cut off.
    pub truncated: bool,
}

fn kind_of(d: git2::Delta) -> ChangeKind {
    match d {
        git2::Delta::Added | git2::Delta::Untracked => ChangeKind::Added,
        git2::Delta::Deleted => ChangeKind::Deleted,
        git2::Delta::Renamed | git2::Delta::Copied => ChangeKind::Renamed,
        git2::Delta::Typechange => ChangeKind::TypeChange,
        _ => ChangeKind::Modified,
    }
}

/// Real structured diff produced by libgit2 (same engine as `git diff`).
pub fn get_diff(
    repo_root: &Path,
    scope: DiffScope,
    only_path: Option<&str>,
    max_lines_per_file: usize,
) -> StudioResult<Vec<FileDiff>> {
    let repo = open_repo(repo_root)?;
    let mut opts = DiffOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true)
        .include_typechange(true);
    if let Some(p) = only_path {
        opts.pathspec(p);
    }

    let head_tree = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
    let diff = match scope {
        DiffScope::Unstaged => repo.diff_index_to_workdir(None, Some(&mut opts)),
        DiffScope::Staged => repo.diff_tree_to_index(head_tree.as_ref(), None, Some(&mut opts)),
        DiffScope::Head => repo.diff_tree_to_workdir_with_index(head_tree.as_ref(), Some(&mut opts)),
    }
    .map_err(map_git_err)?;

    let mut files: Vec<FileDiff> = Vec::new();
    diff.print(DiffFormat::Patch, |delta, hunk, line| {
        let new_path = delta.new_file().path().map(|p| p.to_string_lossy().to_string());
        let old_path = delta.old_file().path().map(|p| p.to_string_lossy().to_string());
        let path = new_path.clone().or_else(|| old_path.clone()).unwrap_or_default();

        let is_new_file = files.last().map(|f| f.path != path).unwrap_or(true);
        if is_new_file {
            files.push(FileDiff {
                path: path.clone(),
                old_path: if old_path != new_path { old_path } else { None },
                status: kind_of(delta.status()),
                is_binary: delta.flags().is_binary(),
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                truncated: false,
            });
        }
        let Some(file) = files.last_mut() else { return true };
        match line.origin() {
            'H' => {
                if let Some(h) = hunk {
                    file.hunks.push(DiffHunk {
                        header: String::from_utf8_lossy(h.header()).trim_end().to_string(),
                        lines: Vec::new(),
                    });
                }
            }
            origin @ ('+' | '-' | ' ') => {
                let total: usize = file.hunks.iter().map(|h| h.lines.len()).sum();
                if total >= max_lines_per_file {
                    file.truncated = true;
                    return true;
                }
                if origin == '+' {
                    file.additions += 1;
                } else if origin == '-' {
                    file.deletions += 1;
                }
                if let Some(h) = file.hunks.last_mut() {
                    h.lines.push(DiffLine {
                        origin,
                        content: String::from_utf8_lossy(line.content()).trim_end_matches('\n').to_string(),
                        old_lineno: line.old_lineno(),
                        new_lineno: line.new_lineno(),
                    });
                }
            }
            'B' => file.is_binary = true,
            _ => {}
        }
        true
    })
    .map_err(map_git_err)?;

    // binary files produce no 'H'/line callbacks in some libgit2 versions: make sure they still appear
    for (idx, delta) in diff.deltas().enumerate() {
        let path = delta
            .new_file()
            .path()
            .or_else(|| delta.old_file().path())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        if !files.iter().any(|f| f.path == path) {
            let _ = idx;
            files.push(FileDiff {
                path,
                old_path: None,
                status: kind_of(delta.status()),
                is_binary: delta.flags().is_binary(),
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                truncated: false,
            });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}
