use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use universe_core::{StudioError, StudioResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileTreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    #[serde(default)]
    pub children: Vec<FileTreeNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileContentResponse {
    pub path: String,
    pub content: String,
    pub bytes: usize,
}

/// Validates that `relative` stays strictly inside `workspace_root` and rejects symlinks/traversal.
pub fn resolve_workspace_path(workspace_root: &Path, relative: &Path) -> StudioResult<PathBuf> {
    if relative.is_absolute() {
        return Err(StudioError::InvalidPath {
            path: relative.display().to_string(),
            reason: "Absolute paths are not permitted inside workspace file operations".into(),
        });
    }

    let canon_root = std::fs::canonicalize(workspace_root).map_err(|e| StudioError::InvalidPath {
        path: workspace_root.display().to_string(),
        reason: format!("Workspace root could not be resolved: {e}"),
    })?;

    let mut cur = canon_root.clone();
    for comp in relative.components() {
        match comp {
            Component::Normal(seg) => {
                cur.push(seg);
                if let Ok(meta) = std::fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        return Err(StudioError::InvalidPath {
                            path: relative.display().to_string(),
                            reason: "Symlinks are not permitted inside workspace path resolution".into(),
                        });
                    }
                    let canon_cur = std::fs::canonicalize(&cur)?;
                    if !canon_cur.starts_with(&canon_root) {
                        return Err(StudioError::InvalidPath {
                            path: relative.display().to_string(),
                            reason: "Resolved path escapes workspace root".into(),
                        });
                    }
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(StudioError::InvalidPath {
                    path: relative.display().to_string(),
                    reason: "Path traversal segments are not permitted".into(),
                });
            }
        }
    }
    Ok(cur)
}

fn ensure_non_empty_relative(relative: &Path) -> StudioResult<()> {
    let has_normal = relative
        .components()
        .any(|c| matches!(c, Component::Normal(_)));
    if !has_normal {
        return Err(StudioError::InvalidPath {
            path: relative.display().to_string(),
            reason: "Target path cannot be the workspace root itself".into(),
        });
    }
    Ok(())
}

/// Reads a UTF-8 file relative to `workspace_root`.
pub fn read_workspace_file(workspace_root: &Path, relative: &Path) -> StudioResult<FileContentResponse> {
    let target = resolve_workspace_path(workspace_root, relative)?;
    let content = read_utf8_no_follow(&target)?;
    let bytes = content.len();
    Ok(FileContentResponse {
        path: relative.display().to_string().replace('\\', "/"),
        content,
        bytes,
    })
}

fn read_utf8_no_follow(path: &Path) -> StudioResult<String> {
    use std::io::Read;
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = opts.open(path)?;
    let mut buf = String::new();
    file.read_to_string(&mut buf)?;
    Ok(buf)
}

/// Writes a UTF-8 file relative to `workspace_root`, creating parent directories when needed.
pub fn write_workspace_file(workspace_root: &Path, relative: &Path, content: &str) -> StudioResult<usize> {
    ensure_non_empty_relative(relative)?;
    let target = resolve_workspace_path(workspace_root, relative)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = opts.open(&target)?;
    file.write_all(content.as_bytes())?;
    Ok(content.len())
}

/// Creates an empty file or directory inside `workspace_root`.
pub fn create_workspace_entry(
    workspace_root: &Path,
    relative: &Path,
    is_dir: bool,
) -> StudioResult<()> {
    ensure_non_empty_relative(relative)?;
    let target = resolve_workspace_path(workspace_root, relative)?;
    if target.exists() {
        return Err(StudioError::InvalidPath {
            path: relative.display().to_string(),
            reason: "Target already exists".into(),
        });
    }
    if is_dir {
        std::fs::create_dir_all(&target)?;
    } else {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW);
        }
        opts.open(&target)?;
    }
    Ok(())
}

/// Renames or moves a file/directory strictly within `workspace_root`.
pub fn rename_workspace_entry(
    workspace_root: &Path,
    old_relative: &Path,
    new_relative: &Path,
) -> StudioResult<()> {
    ensure_non_empty_relative(old_relative)?;
    ensure_non_empty_relative(new_relative)?;
    let old_target = resolve_workspace_path(workspace_root, old_relative)?;
    let new_target = resolve_workspace_path(workspace_root, new_relative)?;
    if !old_target.exists() {
        return Err(StudioError::NotFound(old_relative.display().to_string()));
    }
    if new_target.exists() {
        return Err(StudioError::InvalidPath {
            path: new_relative.display().to_string(),
            reason: "Destination already exists".into(),
        });
    }
    if let Some(parent) = new_target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&old_target, &new_target)?;
    Ok(())
}

/// Deletes a file or directory strictly within `workspace_root`.
pub fn delete_workspace_entry(workspace_root: &Path, relative: &Path) -> StudioResult<()> {
    ensure_non_empty_relative(relative)?;
    let target = resolve_workspace_path(workspace_root, relative)?;
    let meta = std::fs::symlink_metadata(&target)?;
    if meta.file_type().is_dir() {
        std::fs::remove_dir_all(&target)?;
    } else {
        std::fs::remove_file(&target)?;
    }
    Ok(())
}

/// Reads a bounded directory tree for the IDE File Explorer, skipping `target`, `node_modules`, `dist`, and `.git`.
pub fn read_workspace_tree(workspace_root: &Path, max_depth: usize) -> StudioResult<Vec<FileTreeNode>> {
    if !workspace_root.is_dir() {
        return Err(StudioError::NotFound(format!(
            "Workspace directory does not exist: {}",
            workspace_root.display()
        )));
    }
    collect_dir_entries(workspace_root, workspace_root, 0, max_depth)
}

fn collect_dir_entries(
    root: &Path,
    current: &Path,
    depth: usize,
    max_depth: usize,
) -> StudioResult<Vec<FileTreeNode>> {
    if depth >= max_depth {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(name.as_str(), ".git" | "node_modules" | "target" | "dist") {
            continue;
        }
        let path = entry.path();
        let is_dir = file_type.is_dir();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let children = if is_dir {
            collect_dir_entries(root, &path, depth + 1, max_depth)?
        } else {
            Vec::new()
        };
        entries.push(FileTreeNode {
            name,
            path: rel,
            is_dir,
            children,
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}
