use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use universe_core::{StudioError, StudioResult, find_binary_in_path};

/// Known built-in language server catalog (binary name + safe default args).
pub const KNOWN_SERVER_BINARIES: &[(&str, &str, &[&str])] = &[
    ("rust", "rust-analyzer", &[]),
    ("typescript", "typescript-language-server", &["--stdio"]),
    ("typescript", "tsc", &["--lsp", "--stdio"]),
    ("cpp", "clangd", &[]),
    ("slint", "slint-lsp", &[]),
    ("kotlin", "kotlin-language-server", &[]),
];

const SAFE_ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TERM",
    "TMPDIR",
    "RUSTUP_HOME",
    "CARGO_HOME",
    "NVM_DIR",
    "NODE_PATH",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
];

#[derive(Debug, Clone)]
pub struct ValidatedLaunch {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub workspace_root: PathBuf,
    pub env: BTreeMap<String, String>,
}

pub fn is_known_catalog_binary(language_id: &str, binary: &str) -> bool {
    let base = Path::new(binary)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    KNOWN_SERVER_BINARIES
        .iter()
        .any(|(lang, bin, _)| *lang == language_id && *bin == base)
}

fn check_executable_file(path: &Path) -> StudioResult<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(StudioError::Lsp("Executable path cannot be empty".into()));
    }
    let canon = std::fs::canonicalize(path).map_err(|e| {
        StudioError::NotFound(format!("LSP executable '{}' could not be resolved: {e}", path.display()))
    })?;
    let meta = std::fs::metadata(&canon)?;
    if !meta.is_file() {
        return Err(StudioError::Lsp(format!(
            "LSP executable '{}' is not a regular file",
            canon.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(StudioError::Lsp(format!(
                "LSP executable '{}' is not executable (missing +x permission)",
                canon.display()
            )));
        }
    }
    Ok(canon)
}

/// Validates that an LSP server launch is explicitly approved by the user,
/// uses a verified executable (never via shell), and scopes `cwd` to `workspace_root`.
pub fn validate_server_launch(
    workspace_root: &Path,
    language_id: &str,
    binary: &str,
    args: &[String],
    user_approved: bool,
) -> StudioResult<ValidatedLaunch> {
    if !user_approved {
        return Err(StudioError::Lsp(
            "LSP sunucusu kullanıcı onayı olmadan başlatılamaz (userApproved=true gerekir)".into(),
        ));
    }
    if binary.contains('\0') || binary.chars().any(|c| c.is_control()) {
        return Err(StudioError::Lsp("Invalid control character in LSP binary path".into()));
    }
    for arg in args {
        if arg.contains('\0') || arg.contains('\n') || arg.contains('\r') {
            return Err(StudioError::Lsp("Invalid control character in LSP argument".into()));
        }
    }

    let ws_canon = std::fs::canonicalize(workspace_root).map_err(|e| StudioError::InvalidPath {
        path: workspace_root.display().to_string(),
        reason: format!("Workspace root could not be canonicalized: {e}"),
    })?;
    if !ws_canon.is_dir() {
        return Err(StudioError::InvalidPath {
            path: workspace_root.display().to_string(),
            reason: "Workspace root is not a directory".into(),
        });
    }

    let bin_path = Path::new(binary);
    let resolved_exec = if bin_path.is_absolute() {
        check_executable_file(bin_path)?
    } else {
        // Never blindly execute relative paths like ./foo or arbitrary non-catalog PATH names.
        if binary.contains('/') || binary.contains('\\') {
            return Err(StudioError::Lsp(format!(
                "Relative LSP executable paths are rejected for security: '{binary}'"
            )));
        }
        if !is_known_catalog_binary(language_id, binary) {
            return Err(StudioError::Lsp(format!(
                "'{binary}' is not in the known server catalog for '{language_id}'; provide an explicit approved absolute path"
            )));
        }
        let found = find_binary_in_path(binary).ok_or_else(|| {
            StudioError::NotFound(format!("Language server '{binary}' not found on PATH"))
        })?;
        check_executable_file(&found)?
    };

    let mut env = BTreeMap::new();
    for key in SAFE_ENV_ALLOWLIST {
        if let Ok(val) = std::env::var(key) {
            env.insert((*key).to_string(), val);
        }
    }

    Ok(ValidatedLaunch {
        executable: resolved_exec,
        args: args.to_vec(),
        workspace_root: ws_canon,
        env,
    })
}

/// Validates a project-relative document path and ensures it stays within `workspace_canon`.
pub fn validate_workspace_doc_path(workspace_canon: &Path, relative_path: &str) -> StudioResult<PathBuf> {
    if relative_path.is_empty() || relative_path.contains('\0') {
        return Err(StudioError::InvalidPath {
            path: relative_path.to_string(),
            reason: "Empty or NUL path".into(),
        });
    }
    let rel = Path::new(relative_path);
    if rel.is_absolute() {
        return Err(StudioError::InvalidPath {
            path: relative_path.to_string(),
            reason: "Document path must be relative to workspace root".into(),
        });
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                if seg == ".git" {
                    return Err(StudioError::InvalidPath {
                        path: relative_path.to_string(),
                        reason: ".git directory cannot be opened in LSP".into(),
                    });
                }
            }
            _ => {
                return Err(StudioError::InvalidPath {
                    path: relative_path.to_string(),
                    reason: "Path traversal or invalid segment is not allowed".into(),
                });
            }
        }
    }

    let joined = workspace_canon.join(rel);
    if let Ok(meta) = std::fs::symlink_metadata(&joined) {
        if meta.file_type().is_symlink() {
            // Even a broken symlink must be checked: if canonicalize fails (dangling) or escapes workspace, reject.
            let target = std::fs::read_link(&joined)?;
            let resolved = if target.is_absolute() {
                target
            } else {
                joined.parent().unwrap_or(workspace_canon).join(&target)
            };
            if let Ok(canon) = std::fs::canonicalize(&joined) {
                if !canon.starts_with(workspace_canon) {
                    return Err(StudioError::InvalidPath {
                        path: relative_path.to_string(),
                        reason: "Symlink escapes workspace root".into(),
                    });
                }
                return Ok(canon);
            }
            return Err(StudioError::InvalidPath {
                path: relative_path.to_string(),
                reason: format!(
                    "Broken symlink '{}' is not permitted",
                    resolved.display()
                ),
            });
        }
        let canon = std::fs::canonicalize(&joined)?;
        if !canon.starts_with(workspace_canon) {
            return Err(StudioError::InvalidPath {
                path: relative_path.to_string(),
                reason: "Symlink escapes workspace root".into(),
            });
        }
        return Ok(canon);
    }

    // Even if the unsaved buffer does not yet exist on disk, verify its nearest existing ancestor.
    let mut probe = joined.as_path();
    while let Some(parent) = probe.parent() {
        if parent.exists() {
            let parent_canon = std::fs::canonicalize(parent)?;
            if !parent_canon.starts_with(workspace_canon) {
                return Err(StudioError::InvalidPath {
                    path: relative_path.to_string(),
                    reason: "Parent symlink escapes workspace root".into(),
                });
            }
            let tail = joined.strip_prefix(parent).unwrap_or(rel);
            return Ok(parent_canon.join(tail));
        }
        probe = parent;
    }

    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unapproved_or_non_catalog_path_launch() {
        let ws = tempfile::tempdir().unwrap();
        let err = validate_server_launch(ws.path(), "rust", "rust-analyzer", &[], false)
            .expect_err("must require user_approved");
        assert!(err.to_string().contains("onay"), "{err}");

        let err2 = validate_server_launch(ws.path(), "rust", "sh", &[], true)
            .expect_err("must reject arbitrary PATH binary");
        assert!(err2.to_string().contains("catalog"), "{err2}");

        let err3 = validate_server_launch(ws.path(), "rust", "./evil-lsp", &[], true)
            .expect_err("must reject relative path");
        assert!(err3.to_string().contains("Relative"), "{err3}");
    }

    #[test]
    fn rejects_traversal_and_symlink_escape_in_doc_paths() {
        let ws = tempfile::tempdir().unwrap();
        let ws_canon = std::fs::canonicalize(ws.path()).unwrap();
        assert!(validate_workspace_doc_path(&ws_canon, "../secret.rs").is_err());
        assert!(validate_workspace_doc_path(&ws_canon, "/etc/passwd").is_err());
        assert!(validate_workspace_doc_path(&ws_canon, ".git/config").is_err());

        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::fs::write(outside.path().join("x.rs"), "fn main(){}").unwrap();
            std::os::unix::fs::symlink(outside.path(), ws_canon.join("escape")).unwrap();
            let err = validate_workspace_doc_path(&ws_canon, "escape/x.rs")
                .expect_err("symlink escape must fail");
            assert_eq!(err.code(), "E_INVALID_PATH");

            // Broken symlink pointing outside workspace must also be rejected
            let dangling = outside.path().join("does_not_exist.rs");
            std::os::unix::fs::symlink(&dangling, ws_canon.join("broken_escape.rs")).unwrap();
            let err_broken = validate_workspace_doc_path(&ws_canon, "broken_escape.rs")
                .expect_err("broken symlink must fail");
            assert_eq!(err_broken.code(), "E_INVALID_PATH");
        }
    }
}
