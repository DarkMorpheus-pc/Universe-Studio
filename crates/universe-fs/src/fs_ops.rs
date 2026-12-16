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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSearchMatch {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceReplaceResult {
    pub files_modified: usize,
    pub replacements_count: usize,
}

const MAX_SEARCH_FILE_BYTES: u64 = 2 * 1024 * 1024;

pub fn search_workspace_files(
    workspace_root: &Path,
    query: &str,
    case_sensitive: bool,
    max_results: usize,
) -> StudioResult<Vec<WorkspaceSearchMatch>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if !workspace_root.is_dir() {
        return Err(StudioError::NotFound(format!(
            "Workspace directory does not exist: {}",
            workspace_root.display()
        )));
    }
    let cap = max_results.clamp(1, 1000);
    let mut matches = Vec::new();
    walk_search_dir(
        workspace_root,
        workspace_root,
        0,
        8,
        query,
        case_sensitive,
        cap,
        &mut matches,
    )?;
    Ok(matches)
}

#[allow(clippy::too_many_arguments)]
fn walk_search_dir(
    root: &Path,
    current: &Path,
    depth: usize,
    max_depth: usize,
    query: &str,
    case_sensitive: bool,
    max_results: usize,
    out: &mut Vec<WorkspaceSearchMatch>,
) -> StudioResult<()> {
    if depth >= max_depth || out.len() >= max_results {
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(current)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        if out.len() >= max_results {
            break;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            ".git"
                | "node_modules"
                | "target"
                | "dist"
                | ".blaze-signing"
                | "blazeai_secrets.json"
                | ".ssh"
                | ".gnupg"
        ) {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            walk_search_dir(
                root,
                &path,
                depth + 1,
                max_depth,
                query,
                case_sensitive,
                max_results,
                out,
            )?;
        } else if ft.is_file() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() > MAX_SEARCH_FILE_BYTES {
                continue;
            }
            let Ok(raw) = std::fs::read(&path) else {
                continue;
            };
            if raw.contains(&0u8) {
                continue; // skip binary files
            }
            let Ok(text) = String::from_utf8(raw) else {
                continue;
            };
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            for (idx, line_str) in text.lines().enumerate() {
                if out.len() >= max_results {
                    break;
                }
                if case_sensitive {
                    if let Some(byte_pos) = line_str.find(query) {
                        let col = line_str[..byte_pos].chars().count() + 1;
                        let preview: String = line_str.trim().chars().take(180).collect();
                        out.push(WorkspaceSearchMatch {
                            path: rel.clone(),
                            line: idx + 1,
                            column: col,
                            preview,
                        });
                    }
                } else if let Some((orig_start, _)) = find_case_insensitive_ranges(line_str, query).first() {
                    let col = line_str[..*orig_start].chars().count() + 1;
                    let preview: String = line_str.trim().chars().take(180).collect();
                    out.push(WorkspaceSearchMatch {
                        path: rel.clone(),
                        line: idx + 1,
                        column: col,
                        preview,
                    });
                }
            }
        }
    }
    Ok(())
}

fn collect_searchable_files(
    root: &Path,
    current: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<String>,
) -> StudioResult<()> {
    if depth > max_depth {
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(current)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            ".git"
                | "node_modules"
                | "target"
                | "dist"
                | ".blaze-signing"
                | "blazeai_secrets.json"
                | ".ssh"
                | ".gnupg"
        ) {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            collect_searchable_files(root, &path, depth + 1, max_depth, out)?;
        } else if ft.is_file() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() > MAX_SEARCH_FILE_BYTES {
                continue;
            }
            let Ok(raw) = std::fs::read(&path) else {
                continue;
            };
            if raw.contains(&0u8) || std::str::from_utf8(&raw).is_err() {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

fn fold_for_case_insensitive(s: &str) -> (String, Vec<(usize, usize)>) {
    let mut folded = String::with_capacity(s.len());
    // Maps (folded_byte_offset -> orig_byte_offset) at every original char boundary
    let mut boundaries = Vec::with_capacity(s.len() + 1);
    for (orig_idx, ch) in s.char_indices() {
        boundaries.push((folded.len(), orig_idx));
        if ch == 'İ' {
            folded.push('i');
        } else {
            for lc in ch.to_lowercase() {
                if lc != '\u{307}' {
                    folded.push(lc);
                }
            }
        }
    }
    boundaries.push((folded.len(), s.len()));
    (folded, boundaries)
}

fn find_case_insensitive_ranges(src: &str, query: &str) -> Vec<(usize, usize)> {
    let (folded_q, _) = fold_for_case_insensitive(query);
    if folded_q.is_empty() {
        return Vec::new();
    }
    let (folded_src, boundaries) = fold_for_case_insensitive(src);
    let map_offset = |f_off: usize| -> Option<usize> {
        boundaries
            .binary_search_by_key(&f_off, |&(f, _)| f)
            .ok()
            .map(|idx| boundaries[idx].1)
    };

    let mut ranges = Vec::new();
    let mut cursor = 0usize;
    while cursor <= folded_src.len() {
        let Some(pos) = folded_src[cursor..].find(&folded_q) else {
            break;
        };
        let f_start = cursor + pos;
        let f_end = f_start + folded_q.len();
        if let (Some(orig_start), Some(orig_end)) = (map_offset(f_start), map_offset(f_end)) {
            if orig_end > orig_start {
                ranges.push((orig_start, orig_end));
                cursor = f_end;
                continue;
            }
        }
        // Advance to next char boundary in folded_src
        if let Some(ch) = folded_src[f_start..].chars().next() {
            cursor = f_start + ch.len_utf8();
        } else {
            break;
        }
    }
    ranges
}

pub fn replace_in_workspace_files(
    workspace_root: &Path,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
) -> StudioResult<WorkspaceReplaceResult> {
    if query.is_empty() {
        return Ok(WorkspaceReplaceResult {
            files_modified: 0,
            replacements_count: 0,
        });
    }
    let canon_root = resolve_workspace_path(workspace_root, Path::new(""))?;
    let mut all_files = Vec::new();
    collect_searchable_files(&canon_root, &canon_root, 0, 8, &mut all_files)?;

    let mut files_modified = 0usize;
    let mut replacements_count = 0usize;

    for rel_str in all_files {
        let rel = Path::new(&rel_str);
        let file_res = read_workspace_file(&canon_root, rel)?;
        let (next_text, count) = replace_text(&file_res.content, query, replacement, case_sensitive);
        if count > 0 {
            write_workspace_file(&canon_root, rel, &next_text)?;
            files_modified += 1;
            replacements_count += count;
        }
    }

    Ok(WorkspaceReplaceResult {
        files_modified,
        replacements_count,
    })
}

fn replace_text(src: &str, query: &str, replacement: &str, case_sensitive: bool) -> (String, usize) {
    if case_sensitive {
        let count = src.matches(query).count();
        if count == 0 {
            (String::new(), 0)
        } else {
            (src.replace(query, replacement), count)
        }
    } else {
        let ranges = find_case_insensitive_ranges(src, query);
        if ranges.is_empty() {
            return (String::new(), 0);
        }
        let mut out = String::with_capacity(src.len());
        let mut last = 0usize;
        for (start, end) in &ranges {
            out.push_str(&src[last..*start]);
            out.push_str(replacement);
            last = *end;
        }
        out.push_str(&src[last..]);
        (out, ranges.len())
    }
}
