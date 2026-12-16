use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use universe_core::{StudioError, StudioResult, find_binary_in_path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RustAnalyzerStatus {
    pub available: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CargoWorkspaceInfo {
    pub has_cargo_toml: bool,
    pub is_workspace: bool,
    pub workspace_root: String,
    pub manifest_path: Option<String>,
    pub members: Vec<String>,
}

/// Discovers `rust-analyzer` on `$PATH` without mutating the user's system or auto-installing.
pub fn discover_rust_analyzer() -> RustAnalyzerStatus {
    let Some(found) = find_binary_in_path("rust-analyzer") else {
        return RustAnalyzerStatus {
            available: false,
            binary_path: None,
            version: None,
            error: Some("rust-analyzer PATH üzerinde bulunamadı".into()),
        };
    };

    let canon = match std::fs::canonicalize(&found) {
        Ok(p) => p,
        Err(e) => {
            return RustAnalyzerStatus {
                available: false,
                binary_path: Some(found.display().to_string()),
                version: None,
                error: Some(format!("rust-analyzer yolu çözümlenemedi: {e}")),
            };
        }
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&canon)
            && (!meta.is_file() || meta.permissions().mode() & 0o111 == 0)
        {
            return RustAnalyzerStatus {
                available: false,
                binary_path: Some(canon.display().to_string()),
                version: None,
                error: Some("rust-analyzer çalıştırılabilir bir dosya değil".into()),
            };
        }
    }

    let version = Command::new(&canon)
        .arg("--version")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .map(|s| s.trim().to_string())
        });

    RustAnalyzerStatus {
        available: true,
        binary_path: Some(canon.display().to_string()),
        version,
        error: None,
    }
}

/// Discovers `Cargo.toml` and Cargo workspace structure for a project directory.
/// Supports root `Cargo.toml`, `[workspace]` members (including simple globs like `crates/*`),
/// and nested crate directories.
pub fn discover_cargo_workspace(project_root: &Path) -> StudioResult<CargoWorkspaceInfo> {
    let canon_root = std::fs::canonicalize(project_root).map_err(|e| StudioError::InvalidPath {
        path: project_root.display().to_string(),
        reason: format!("Proje kökü çözümlenemedi: {e}"),
    })?;

    let root_manifest = canon_root.join("Cargo.toml");
    if root_manifest.is_file() {
        return parse_manifest_info(&canon_root, &root_manifest);
    }

    // Check up to 2 levels deep for a nested Cargo.toml (e.g. mixed frontend + rust-backend repo)
    let mut found_nested: Option<PathBuf> = None;
    if let Ok(entries) = std::fs::read_dir(&canon_root) {
        'outer: for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && entry.file_name() != "target" && entry.file_name() != ".git" {
                let candidate = p.join("Cargo.toml");
                if candidate.is_file() {
                    found_nested = Some(candidate);
                    break;
                }
                if let Ok(sub_entries) = std::fs::read_dir(&p) {
                    for sub in sub_entries.flatten() {
                        let sp = sub.path();
                        if sp.is_dir() && sub.file_name() != "target" && sub.file_name() != ".git" {
                            let c2 = sp.join("Cargo.toml");
                            if c2.is_file() {
                                found_nested = Some(c2);
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(manifest) = found_nested {
        let ws_dir = manifest.parent().unwrap_or(&canon_root).to_path_buf();
        return parse_manifest_info(&ws_dir, &manifest);
    }

    Ok(CargoWorkspaceInfo {
        has_cargo_toml: false,
        is_workspace: false,
        workspace_root: canon_root.display().to_string(),
        manifest_path: None,
        members: Vec::new(),
    })
}

fn parse_manifest_info(ws_dir: &Path, manifest_path: &Path) -> StudioResult<CargoWorkspaceInfo> {
    let raw = std::fs::read_to_string(manifest_path)?;
    let parsed: toml::Value = toml::from_str(&raw).map_err(|e| {
        StudioError::Lsp(format!(
            "Cargo.toml ayrıştırılamadı ({}): {e}",
            manifest_path.display()
        ))
    })?;

    let ws_table = parsed.get("workspace").and_then(toml::Value::as_table);
    let is_workspace = ws_table.is_some();
    let mut members = Vec::new();
    if let Some(ws) = ws_table
        && let Some(arr) = ws.get("members").and_then(toml::Value::as_array)
    {
        for item in arr {
            if let Some(pat) = item.as_str() {
                expand_member_pattern(ws_dir, pat, &mut members);
            }
        }
    }
    members.sort();
    members.dedup();

    Ok(CargoWorkspaceInfo {
        has_cargo_toml: true,
        is_workspace,
        workspace_root: ws_dir.display().to_string(),
        manifest_path: Some(manifest_path.display().to_string()),
        members,
    })
}

fn expand_member_pattern(ws_dir: &Path, pat: &str, out: &mut Vec<String>) {
    let clean = pat.trim_matches('/');
    if let Some(prefix) = clean.strip_suffix("/*") {
        let base = ws_dir.join(prefix);
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("Cargo.toml").is_file() {
                    if let Ok(rel) = p.strip_prefix(ws_dir) {
                        out.push(rel.display().to_string().replace('\\', "/"));
                    }
                }
            }
        }
    } else if ws_dir.join(clean).join("Cargo.toml").is_file() {
        out.push(clean.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_cargo_workspace_and_nested_members() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\", \"app\"]\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("crates/core")).unwrap();
        std::fs::write(root.join("crates/core/Cargo.toml"), "[package]\nname=\"c\"\nversion=\"0.1.0\"\n").unwrap();
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(root.join("app/Cargo.toml"), "[package]\nname=\"a\"\nversion=\"0.1.0\"\n").unwrap();

        let info = discover_cargo_workspace(root).unwrap();
        assert!(info.has_cargo_toml);
        assert!(info.is_workspace);
        assert_eq!(info.members, vec!["app", "crates/core"]);
    }

    #[test]
    fn handles_non_cargo_directory_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let info = discover_cargo_workspace(tmp.path()).unwrap();
        assert!(!info.has_cargo_toml);
        assert!(!info.is_workspace);
    }
}
