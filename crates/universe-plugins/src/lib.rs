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

fn ensure_not_symlink(path: &Path) -> StudioResult<()> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(StudioError::Config(format!(
                "Güvenlik hatası: hedef yol sembolik bağ olamaz ({})",
                path.display()
            )));
        }
    }
    Ok(())
}

fn save_state_map(state_file: &Path, map: &HashMap<String, bool>) -> StudioResult<()> {
    if let Some(parent) = state_file.parent() {
        ensure_not_symlink(parent)?;
        std::fs::create_dir_all(parent).map_err(|e| {
            StudioError::Config(format!("Eklenti durum klasörü oluşturulamadı: {e}"))
        })?;
    }
    ensure_not_symlink(state_file)?;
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPluginPack {
    pub manifest: PluginManifest,
    pub category: String,
    pub installed: bool,
}

pub fn builtin_catalog_manifests() -> Vec<(String, PluginManifest)> {
    vec![
        (
            "Dil & Otomasyon".into(),
            PluginManifest {
                id: "python-tools".into(),
                name: "Python Language & Runner Pack".into(),
                version: "1.2.0".into(),
                description: "Python 3 betik çalıştırma, sanal ortam ve pytest kısayolları.".into(),
                author: "BlazeOS Official".into(),
                permissions: vec!["workspace:read".into(), "terminal:run".into()],
                contributed_commands: vec!["python.runActiveFile".into(), "python.pytest".into()],
            },
        ),
        (
            "Sistem & Hata Ayıklama".into(),
            PluginManifest {
                id: "c-cpp-gdb-pack".into(),
                name: "C / C++ & GDB/MI Debug Pack".into(),
                version: "1.1.0".into(),
                description: "GCC/Clang hızlı derleme ve GDB/MI kesme noktası yardımcıları.".into(),
                author: "BlazeOS Official".into(),
                permissions: vec!["workspace:read".into(), "debugger:gdb".into()],
                contributed_commands: vec!["cpp.compileAndDebug".into()],
            },
        ),
        (
            "Web & Önizleme".into(),
            PluginManifest {
                id: "live-web-server".into(),
                name: "Blaze Live Server (HTTP Preview)".into(),
                version: "1.4.0".into(),
                description: "HTML/CSS/JS projelerini yerel HTTP sunucusunda ve sistem tarayıcısında açar.".into(),
                author: "BlazeOS Official".into(),
                permissions: vec!["workspace:read".into(), "network:loopback".into()],
                contributed_commands: vec!["web.openInBrowser".into()],
            },
        ),
        (
            "Rust & GTK4".into(),
            PluginManifest {
                id: "rust-cargo-suite".into(),
                name: "Rust Cargo & Clippy Suite".into(),
                version: "1.3.0".into(),
                description: "Cargo check, test, clippy ve GTK4/Libadwaita şablon araçları.".into(),
                author: "BlazeOS Official".into(),
                permissions: vec!["workspace:read".into(), "toolchain:cargo".into()],
                contributed_commands: vec!["rust.cargoCheck".into(), "rust.cargoTest".into()],
            },
        ),
        (
            "Tema & Görünüm".into(),
            PluginManifest {
                id: "solarui-theme-pack".into(),
                name: "SolarUI & Darcula Theme Pack".into(),
                version: "1.0.0".into(),
                description: "Blaze Dark, VS Code Dark+, Android Darcula ve Midnight Obsidian temaları.".into(),
                author: "BlazeOS Official".into(),
                permissions: vec!["theme:read".into()],
                contributed_commands: vec!["theme.switch".into()],
            },
        ),
    ]
}

pub fn list_catalog_packs(
    paths: &StudioPaths,
    workspace_root: Option<&Path>,
) -> StudioResult<Vec<CatalogPluginPack>> {
    let installed = discover_plugins(paths, workspace_root)?;
    let installed_ids: std::collections::HashSet<String> =
        installed.into_iter().map(|p| p.manifest.id).collect();
    Ok(builtin_catalog_manifests()
        .into_iter()
        .map(|(category, manifest)| {
            let is_inst = installed_ids.contains(&manifest.id);
            CatalogPluginPack {
                manifest,
                category,
                installed: is_inst,
            }
        })
        .collect())
}

pub fn install_catalog_pack(paths: &StudioPaths, plugin_id: &str) -> StudioResult<DiscoveredPlugin> {
    if !valid_plugin_id(plugin_id) {
        return Err(StudioError::Config(format!("Geçersiz eklenti kimliği: {plugin_id}")));
    }
    let (_, manifest) = builtin_catalog_manifests()
        .into_iter()
        .find(|(_, m)| m.id == plugin_id)
        .ok_or_else(|| StudioError::NotFound(format!("Katalogda eklenti bulunamadı: {plugin_id}")))?;

    let plugins_root = paths.config_dir.join("plugins");
    ensure_not_symlink(&plugins_root)?;
    let plugin_dir = plugins_root.join(&manifest.id);
    ensure_not_symlink(&plugin_dir)?;
    std::fs::create_dir_all(&plugin_dir)
        .map_err(|e| StudioError::Config(format!("Eklenti klasörü oluşturulamadı: {e}")))?;
    let manifest_path = plugin_dir.join("plugin.json");
    ensure_not_symlink(&manifest_path)?;
    let raw = serde_json::to_string_pretty(&manifest)
        .map_err(|e| StudioError::Config(format!("Manifest serileştirilemedi: {e}")))?;
    std::fs::write(&manifest_path, raw)
        .map_err(|e| StudioError::Config(format!("Manifest yazılamadı: {e}")))?;
    set_plugin_enabled(paths, &manifest.id, true)?;

    Ok(DiscoveredPlugin {
        manifest,
        source: PluginSourceKind::Global,
        enabled: true,
        manifest_path: manifest_path.display().to_string(),
    })
}

pub fn uninstall_global_plugin(paths: &StudioPaths, plugin_id: &str) -> StudioResult<bool> {
    if !valid_plugin_id(plugin_id) {
        return Err(StudioError::Config(format!("Geçersiz eklenti kimliği: {plugin_id}")));
    }
    let plugin_dir = paths.config_dir.join("plugins").join(plugin_id);
    if !is_real_dir(&plugin_dir) {
        return Ok(false);
    }
    std::fs::remove_dir_all(&plugin_dir)
        .map_err(|e| StudioError::Config(format!("Eklenti kaldırılamadı: {e}")))?;
    Ok(true)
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

        let cat = list_catalog_packs(&paths, Some(&ws)).expect("catalog");
        assert!(cat.iter().any(|c| c.manifest.id == "python-tools" && !c.installed));
        install_catalog_pack(&paths, "python-tools").expect("install python-tools");
        let cat2 = list_catalog_packs(&paths, Some(&ws)).expect("catalog 2");
        assert!(cat2.iter().any(|c| c.manifest.id == "python-tools" && c.installed));
        assert!(uninstall_global_plugin(&paths, "python-tools").expect("uninstall"));
    }
}
