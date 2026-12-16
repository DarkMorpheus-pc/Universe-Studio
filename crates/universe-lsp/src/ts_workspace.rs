use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use universe_core::{StudioError, StudioResult, find_binary_in_path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TypeScriptServerStatus {
    pub available: bool,
    pub node_available: bool,
    pub node_version: Option<String>,
    pub binary_path: Option<String>,
    pub args: Vec<String>,
    pub version: Option<String>,
    pub project_typescript_version: Option<String>,
    pub project_tsserver_lib: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TsWorkspaceInfo {
    pub has_ts_or_js_project: bool,
    pub workspace_root: String,
    pub config_path: Option<String>,
    pub config_kind: Option<String>,
    pub extends_target: Option<String>,
    pub references: Vec<String>,
    pub package_manager_workspace: Option<String>,
    pub workspace_packages: Vec<String>,
}

fn find_bin_in_node_dirs(bin_name: &str) -> Option<PathBuf> {
    if let Some(p) = find_binary_in_path(bin_name) {
        return Some(p);
    }
    let mut candidates = Vec::new();
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".local/opt/node/bin").join(bin_name));
        candidates.push(home.join(".npm-global/bin").join(bin_name));
        candidates.push(home.join(".local/share/npm/bin").join(bin_name));
    }
    if let Some(node_bin) = find_binary_in_path("node")
        && let Some(node_dir) = node_bin.parent()
    {
        candidates.push(node_dir.join(bin_name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn find_ts_lsp_binary() -> Option<PathBuf> {
    find_bin_in_node_dirs("typescript-language-server")
}

fn find_native_ts7_lsp_binary() -> Option<(PathBuf, String)> {
    let tsc = find_bin_in_node_dirs("tsc")?;
    let canon = std::fs::canonicalize(&tsc).ok()?;
    let out = Command::new(&canon).args(["--lsp", "--help"]).output().ok()?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() || combined.contains("-stdio") {
        let ver = Command::new(&canon)
            .arg("--version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|| "7.x".to_string());
        return Some((canon, ver));
    }
    None
}

fn find_global_typescript_lib(ts_lsp_canon: &Path) -> Option<String> {
    // e.g. .../node_modules/typescript-language-server/lib/cli.mjs -> .../node_modules/typescript/lib/tsserver.js
    for anc in ts_lsp_canon.ancestors() {
        if anc.file_name().and_then(|s| s.to_str()) == Some("node_modules") {
            let candidate = anc.join("typescript").join("lib").join("tsserver.js");
            if candidate.is_file() {
                return Some(candidate.display().to_string());
            }
        }
    }
    None
}

fn find_project_typescript(project_root: &Path) -> (Option<String>, Option<String>) {
    let ts_dir = project_root.join("node_modules").join("typescript");
    let tsserver_js = ts_dir.join("lib").join("tsserver.js");
    let pkg_json = ts_dir.join("package.json");
    if !tsserver_js.is_file() {
        return (None, None);
    }
    let version = std::fs::read_to_string(&pkg_json)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("version").and_then(Value::as_str).map(ToString::to_string));
    let lib_str = std::fs::canonicalize(&tsserver_js)
        .ok()
        .map(|p| p.display().to_string());
    (version, lib_str)
}

/// Discovers `node`, `typescript-language-server`, and optional project-local `node_modules/typescript`.
/// Never auto-installs anything.
pub fn discover_typescript_server(project_root: Option<&Path>) -> TypeScriptServerStatus {
    let node_bin = find_binary_in_path("node");
    let node_version = node_bin.as_ref().and_then(|p| {
        Command::new(p)
            .arg("--version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    });

    let (project_typescript_version, project_tsserver_lib) = project_root
        .map(find_project_typescript)
        .unwrap_or((None, None));

    if node_bin.is_none() {
        return TypeScriptServerStatus {
            available: false,
            node_available: false,
            node_version: None,
            binary_path: None,
            args: Vec::new(),
            version: None,
            project_typescript_version,
            project_tsserver_lib,
            error: Some("Node.js runtime bulunamadı; typescript-language-server için Node.js gerekir".into()),
        };
    }

    // If a TS4/5 `tsserver.js` exists (project-local or global), prefer `typescript-language-server --stdio`.
    // If TS7+ native `tsc --lsp --stdio` is available (no `tsserver.js`), use it directly.
    if project_tsserver_lib.is_none()
        && let Some((native_tsc, native_ver)) = find_native_ts7_lsp_binary()
    {
        return TypeScriptServerStatus {
            available: true,
            node_available: true,
            node_version,
            binary_path: Some(native_tsc.display().to_string()),
            args: vec!["--lsp".into(), "--stdio".into()],
            version: Some(format!("TypeScript {native_ver} (native LSP)")),
            project_typescript_version,
            project_tsserver_lib: None,
            error: None,
        };
    }

    let Some(found) = find_ts_lsp_binary() else {
        return TypeScriptServerStatus {
            available: false,
            node_available: true,
            node_version,
            binary_path: None,
            args: Vec::new(),
            version: None,
            project_typescript_version,
            project_tsserver_lib,
            error: Some(
                "typescript-language-server kurulu değil (kurulum için: npm i -g typescript-language-server typescript)"
                    .into(),
            ),
        };
    };

    let canon = match std::fs::canonicalize(&found) {
        Ok(p) => p,
        Err(e) => {
            return TypeScriptServerStatus {
                available: false,
                node_available: true,
                node_version,
                binary_path: Some(found.display().to_string()),
                args: Vec::new(),
                version: None,
                project_typescript_version,
                project_tsserver_lib,
                error: Some(format!("typescript-language-server yolu çözümlenemedi: {e}")),
            };
        }
    };

    let version = Command::new(&canon)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(|s| s.trim().to_string())
        });

    let ts_lib = project_tsserver_lib.or_else(|| find_global_typescript_lib(&canon));
    if ts_lib.is_none()
        && let Some((native_tsc, native_ver)) = find_native_ts7_lsp_binary()
    {
        return TypeScriptServerStatus {
            available: true,
            node_available: true,
            node_version,
            binary_path: Some(native_tsc.display().to_string()),
            args: vec!["--lsp".into(), "--stdio".into()],
            version: Some(format!("TypeScript {native_ver} (native LSP)")),
            project_typescript_version,
            project_tsserver_lib: None,
            error: None,
        };
    }

    TypeScriptServerStatus {
        available: true,
        node_available: true,
        node_version,
        binary_path: Some(canon.display().to_string()),
        args: vec!["--stdio".into()],
        version,
        project_typescript_version,
        project_tsserver_lib: ts_lib,
        error: None,
    }
}

/// Strips `//` and `/* ... */` comments outside JSON strings so real `tsconfig.json` / `jsconfig.json` files parse.
fn strip_jsonc_comments(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            out.push(b as char);
            i += 1;
        }
    }
    out
}

fn find_ts_or_js_config(dir: &Path) -> Option<(PathBuf, &'static str)> {
    let ts = dir.join("tsconfig.json");
    if ts.is_file() {
        return Some((ts, "tsconfig"));
    }
    let js = dir.join("jsconfig.json");
    if js.is_file() {
        return Some((js, "jsconfig"));
    }
    None
}

pub fn discover_ts_workspace(project_root: &Path) -> StudioResult<TsWorkspaceInfo> {
    let canon_root = std::fs::canonicalize(project_root).map_err(|e| StudioError::InvalidPath {
        path: project_root.display().to_string(),
        reason: format!("Proje kökü çözümlenemedi: {e}"),
    })?;

    let mut cfg = find_ts_or_js_config(&canon_root);
    if cfg.is_none() {
        // Check 1 level deep for nested TS/JS config
        if let Ok(entries) = std::fs::read_dir(&canon_root) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && e.file_name() != "node_modules" && e.file_name() != ".git" {
                    if let Some(found) = find_ts_or_js_config(&p) {
                        cfg = Some(found);
                        break;
                    }
                }
            }
        }
    }

    let mut extends_target = None;
    let mut references = Vec::new();
    let (config_path, config_kind) = match cfg {
        Some((p, kind)) => {
            if let Ok(raw) = std::fs::read_to_string(&p) {
                let clean = strip_jsonc_comments(&raw);
                if let Ok(val) = serde_json::from_str::<Value>(&clean) {
                    extends_target = val
                        .get("extends")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    if let Some(refs) = val.get("references").and_then(Value::as_array) {
                        for r in refs {
                            if let Some(rp) = r.get("path").and_then(Value::as_str) {
                                references.push(rp.to_string());
                            }
                        }
                    }
                }
            }
            (Some(p.display().to_string()), Some(kind.to_string()))
        }
        None => (None, None),
    };

    let mut package_manager_workspace = None;
    let mut workspace_packages = Vec::new();

    let pnpm_ws = canon_root.join("pnpm-workspace.yaml");
    if pnpm_ws.is_file() {
        package_manager_workspace = Some("pnpm".to_string());
        if let Ok(raw) = std::fs::read_to_string(&pnpm_ws) {
            for line in raw.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("- ") {
                    let pkg = rest.trim().trim_matches(&['\'', '"'][..]);
                    if !pkg.is_empty() {
                        workspace_packages.push(pkg.to_string());
                    }
                }
            }
        }
    }

    let pkg_json = canon_root.join("package.json");
    if pkg_json.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&pkg_json)
            && let Ok(val) = serde_json::from_str::<Value>(&raw)
            && let Some(ws) = val.get("workspaces")
        {
            if package_manager_workspace.is_none() {
                let kind = if canon_root.join("yarn.lock").is_file() {
                    "yarn"
                } else {
                    "npm"
                };
                package_manager_workspace = Some(kind.to_string());
            }
            if let Some(arr) = ws.as_array() {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        workspace_packages.push(s.to_string());
                    }
                }
            } else if let Some(arr) = ws.get("packages").and_then(Value::as_array) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        workspace_packages.push(s.to_string());
                    }
                }
            }
        }
    }

    let has_ts_or_js_project = config_path.is_some() || pkg_json.is_file();

    Ok(TsWorkspaceInfo {
        has_ts_or_js_project,
        workspace_root: canon_root.display().to_string(),
        config_path,
        config_kind,
        extends_target,
        references,
        package_manager_workspace,
        workspace_packages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tsconfig_extends_references_and_monorepo_workspaces() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(
            root.join("tsconfig.json"),
            "// comment\n{\n  \"extends\": \"./tsconfig.base.json\",\n  \"references\": [{ \"path\": \"./packages/shared\" }]\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("package.json"),
            r#"{"name":"mono","private":true,"workspaces":["packages/*"]}"#,
        )
        .unwrap();

        let info = discover_ts_workspace(root).unwrap();
        assert!(info.has_ts_or_js_project);
        assert_eq!(info.config_kind.as_deref(), Some("tsconfig"));
        assert_eq!(info.extends_target.as_deref(), Some("./tsconfig.base.json"));
        assert_eq!(info.references, vec!["./packages/shared"]);
        assert_eq!(info.package_manager_workspace.as_deref(), Some("npm"));
        assert_eq!(info.workspace_packages, vec!["packages/*"]);
    }

    #[test]
    fn discovers_pnpm_workspace_and_jsconfig() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("jsconfig.json"), r#"{"compilerOptions":{"checkJs":true}}"#).unwrap();
        std::fs::write(root.join("pnpm-workspace.yaml"), "packages:\n  - 'apps/*'\n").unwrap();

        let info = discover_ts_workspace(root).unwrap();
        assert_eq!(info.config_kind.as_deref(), Some("jsconfig"));
        assert_eq!(info.package_manager_workspace.as_deref(), Some("pnpm"));
        assert_eq!(info.workspace_packages, vec!["apps/*"]);
    }
}
