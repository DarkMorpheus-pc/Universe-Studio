use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use universe_core::{StudioError, StudioResult, find_binary_in_path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShellInfo {
    pub name: String,
    pub path: String,
    pub is_default: bool,
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn shell_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("shell")
        .to_string()
}

/// Detects real shells installed on this machine ($SHELL first, then bash/zsh/fish/sh from $PATH).
pub fn detect_shells() -> Vec<ShellInfo> {
    let mut found: Vec<PathBuf> = Vec::new();

    if let Some(env_shell) = std::env::var_os("SHELL").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(env_shell);
        if is_executable_file(&p) {
            found.push(p);
        }
    }
    for candidate in ["bash", "zsh", "fish", "sh"] {
        if let Some(p) = find_binary_in_path(candidate)
            && is_executable_file(&p)
            && !found.iter().any(|existing| shell_name(existing) == shell_name(&p))
        {
            found.push(p);
        }
    }

    found
        .into_iter()
        .enumerate()
        .map(|(idx, p)| ShellInfo {
            name: shell_name(&p),
            path: p.display().to_string(),
            is_default: idx == 0,
        })
        .collect()
}

/// Resolves the shell to run: `requested` must match a detected shell (by name or full path).
pub fn resolve_shell(requested: Option<&str>) -> StudioResult<ShellInfo> {
    let shells = detect_shells();
    if shells.is_empty() {
        return Err(StudioError::Pty(
            "Sistemde kullanılabilir bir shell bulunamadı (bash, zsh, fish veya sh kurun).".into(),
        ));
    }
    match requested.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(shells.into_iter().next().expect("non-empty shell list")),
        Some(req) => shells
            .into_iter()
            .find(|s| s.name == req || s.path == req)
            .ok_or_else(|| {
                StudioError::Pty(format!(
                    "İstenen shell '{req}' algılanan shell'ler arasında yok (yalnızca sistemde bulunan shell'ler açılabilir)."
                ))
            }),
    }
}
