use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use universe_core::{StudioError, StudioPaths, StudioResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PluginSourceKind {
    Global,
    Workspace,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub contributed_commands: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPlugin {
    pub manifest: PluginManifest,
    pub source: PluginSourceKind,
    pub enabled: bool,
    pub manifest_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PluginStateFile {
    enabled_map: HashMap<String, bool>,
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir())
}

fn is_real_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
}

fn valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id != "."
        && id != ".."
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

fn load_state_map(state_file: &Path) -> HashMap<String, bool> {
    if !is_real_file(state_file) {
        return HashMap::new();
    }
    std::fs::read_to_string(state_file)
        .ok()
        .and_then(|raw| serde_json::from_str::<PluginStateFile>(&raw).ok())
        .map(|s| s.enabled_map)
        .unwrap_or_default()
}

fn save_state_map(state_file: &Path, map: &HashMap<String, bool>) -> StudioResult<()> {
    if let Some(parent) = state_file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            StudioError::Config(format!("Eklenti durum klasörü oluşturulamadı: {e}"))
        })?;
    }
    let payload = serde_json::to_string_pretty(&PluginStateFile {
        enabled_map: map.clone(),
    })
    .map_err(|e| StudioError::Config(format!("Eklenti durumu serileştirilemedi: {e}")))?;
    std::fs::write(state_file, payload).map_err(|e| {
        StudioError::Config(format!("Eklenti durumu diske yazılamadı: {e}"))
    })
}

fn scan_plugins_dir(
    root: &Path,
    source: PluginSourceKind,
    state_map: &HashMap<String, bool>,
    out: &mut Vec<DiscoveredPlugin>,
) {
    if !is_real_dir(root) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let p_dir = entry.path();
        if !is_real_dir(&p_dir) {
            continue;
        }
        let manifest_path = p_dir.join("plugin.json");
        if !is_real_file(&manifest_path) {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<PluginManifest>(&raw) else {
            continue;
        };
        if !valid_plugin_id(&manifest.id) {
            continue;
        }
        let enabled = state_map.get(&manifest.id).copied().unwrap_or(true);
        out.push(DiscoveredPlugin {
            manifest,
            source: source.clone(),
            enabled,
            manifest_path: manifest_path.display().to_string(),
        });
    }
}

pub fn discover_plugins(
    paths: &StudioPaths,
    workspace_root: Option<&Path>,
) -> StudioResult<Vec<DiscoveredPlugin>> {
    let state_file = paths.config_dir.join("plugins_state.json");
    let state_map = load_state_map(&state_file);
    let mut out = Vec::new();

    let global_dir = paths.config_dir.join("plugins");
    scan_plugins_dir(&global_dir, PluginSourceKind::Global, &state_map, &mut out);

    if let Some(ws) = workspace_root {
        let blaze_dir = ws.join(".blaze");
        if is_real_dir(&blaze_dir) {
            let ws_plugins = blaze_dir.join("plugins");
            scan_plugins_dir(&ws_plugins, PluginSourceKind::Workspace, &state_map, &mut out);
        }
    }

    out.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    Ok(out)
}

pub fn set_plugin_enabled(
    paths: &StudioPaths,
    plugin_id: &str,
    enabled: bool,
) -> StudioResult<bool> {
    if !valid_plugin_id(plugin_id) {
        return Err(StudioError::Config(format!(
            "Geçersiz eklenti kimliği: {plugin_id}"
        )));
    }
    let state_file: PathBuf = paths.config_dir.join("plugins_state.json");
    let mut state_map = load_state_map(&state_file);
    state_map.insert(plugin_id.to_string(), enabled);
    save_state_map(&state_file, &state_map)?;
    Ok(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths(base: &Path) -> StudioPaths {
        StudioPaths {
            config_dir: base.join("config"),
            data_dir: base.join("data"),
            default_projects_dir: base.join("Projects"),
            blazeai_motion_dir: base.join("blazeai"),
        }
    }

    #[test]
    fn discovers_workspace_and_global_plugins_persists_toggle_and_rejects_symlinks() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let paths = test_paths(tmp.path());
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(paths.config_dir.join("plugins/theme-solar")).expect("mkdir");
        std::fs::write(
            paths.config_dir.join("plugins/theme-solar/plugin.json"),
            r#"{"id":"theme-solar","name":"Solar Theme","version":"1.0.0","description":"BlazeOS tema eklentisi","permissions":["theme:read"],"contributedCommands":["solar.apply"]}"#,
        )
        .expect("write");

        std::fs::create_dir_all(ws.join(".blaze/plugins/rust-fmt")).expect("mkdir ws");
        std::fs::write(
            ws.join(".blaze/plugins/rust-fmt/plugin.json"),
            r#"{"id":"rust-fmt","name":"Rust Format Helper","version":"0.2.0","description":"Cargo fmt kısayolu","permissions":["workspace:read"]}"#,
        )
        .expect("write ws");

        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().expect("outside");
            std::fs::write(
                outside.path().join("plugin.json"),
                r#"{"id":"evil","name":"Evil","version":"1.0.0","description":"symlink"}"#,
            )
            .expect("write outside");
            std::os::unix::fs::symlink(outside.path(), ws.join(".blaze/plugins/evil")).expect("sym");
        }

        let list = discover_plugins(&paths, Some(&ws)).expect("discover");
        let ids: Vec<&str> = list.iter().map(|p| p.manifest.id.as_str()).collect();
        assert_eq!(ids, vec!["rust-fmt", "theme-solar"]);

        set_plugin_enabled(&paths, "rust-fmt", false).expect("disable");
        let list2 = discover_plugins(&paths, Some(&ws)).expect("discover 2");
        assert!(!list2[0].enabled);
        assert!(list2[1].enabled);
    }
}
