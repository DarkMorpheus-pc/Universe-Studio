//! Path validation for everything a checkpoint restore is allowed to touch.
use std::collections::HashSet;
use std::path::Path;

/// Validates a repo-relative path coming from a (possibly attacker-crafted) git tree.
pub fn validate_relative(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("boş yol".into());
    }
    if path.contains('\0') {
        return Err("NUL karakteri içeren yol".into());
    }
    if path.starts_with('/') {
        return Err("mutlak yol".into());
    }
    for comp in path.split('/') {
        match comp {
            "" => return Err("boş yol bileşeni".into()),
            "." | ".." => return Err("'.' veya '..' içeren yol".into()),
            c if c.eq_ignore_ascii_case(".git") => return Err(".git dizinine dokunan yol".into()),
            _ => {}
        }
    }
    Ok(())
}

/// True if any EXISTING ancestor directory of `rel` is a symlink. libgit2 reports files below such a
/// symlink as deleted, so a snapshot must NOT read them through the link (that would leak files that
/// live outside the workspace into the repository).
pub fn has_symlink_ancestor(root: &Path, rel: &str) -> bool {
    let comps: Vec<&str> = rel.split('/').collect();
    let mut cur = root.to_path_buf();
    for comp in &comps[..comps.len().saturating_sub(1)] {
        cur.push(comp);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

/// Every EXISTING ancestor directory of `rel` below `root` must be a real directory:
/// no symlinks (could redirect writes outside the workspace) and no files in the way.
/// A symlink or file ancestor is tolerated ONLY if the same plan deletes it first
/// (deleting a symlink removes the link itself, never its target).
pub fn check_ancestors(root: &Path, rel: &str, deleting: &HashSet<String>) -> Result<(), String> {
    let comps: Vec<&str> = rel.split('/').collect();
    let mut cur = root.to_path_buf();
    let mut rel_so_far = String::new();
    for comp in &comps[..comps.len().saturating_sub(1)] {
        cur.push(comp);
        if !rel_so_far.is_empty() {
            rel_so_far.push('/');
        }
        rel_so_far.push_str(comp);
        match std::fs::symlink_metadata(&cur) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("'{rel_so_far}' denetlenemedi: {e}")),
            Ok(meta) => {
                let scheduled = deleting.contains(&rel_so_far);
                if meta.file_type().is_symlink() {
                    if scheduled {
                        return Ok(()); // the link is removed first; nothing below it exists afterwards
                    }
                    return Err(format!("'{rel_so_far}' bir symlink (çalışma alanı dışına yönlendirebilir)"));
                }
                if !meta.is_dir() && !scheduled {
                    return Err(format!("'{rel_so_far}' bir dosya, dizin olması gerekiyor"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_dangerous_paths() {
        for bad in ["", "/etc/passwd", "../x", "a/../b", "a//b", ".git/config", "src/.GIT/hooks/x", "a\0b", "./a"] {
            assert!(validate_relative(bad).is_err(), "must reject {bad:?}");
        }
        for ok in ["src/main.rs", "a.txt", "dir/.gitignore", ".github/workflows/ci.yml"] {
            assert!(validate_relative(ok).is_ok(), "must accept {ok:?}");
        }
    }
}

#[cfg(test)]
mod symlink_tests {
    use super::*;

    #[test]
    fn symlink_ancestors_are_detected_and_only_tolerated_when_scheduled_for_deletion() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
        std::fs::create_dir(root.path().join("real")).unwrap();
        std::fs::write(root.path().join("file"), "x").unwrap();

        assert!(has_symlink_ancestor(root.path(), "link/a.txt"));
        assert!(!has_symlink_ancestor(root.path(), "real/a.txt"));
        assert!(!has_symlink_ancestor(root.path(), "link")); // the link itself is not its own ancestor

        let none = HashSet::new();
        assert!(check_ancestors(root.path(), "link/a.txt", &none).is_err(), "unscheduled symlink ancestor must be refused");
        assert!(check_ancestors(root.path(), "file/a.txt", &none).is_err(), "file in the way must be refused");
        assert!(check_ancestors(root.path(), "real/a.txt", &none).is_ok());
        assert!(check_ancestors(root.path(), "new/deeper/a.txt", &none).is_ok());
        let scheduled: HashSet<String> = ["link".to_string(), "file".to_string()].into();
        assert!(check_ancestors(root.path(), "link/a.txt", &scheduled).is_ok());
        assert!(check_ancestors(root.path(), "file/a.txt", &scheduled).is_ok());
    }
}
