use crate::error::{StudioError, StudioResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Dynamically resolved runtime directories (never hardcoded `/home/<user>` paths).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub default_projects_dir: PathBuf,
    pub blazeai_motion_dir: PathBuf,
}

fn non_empty_env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl StudioPaths {
    /// Resolves OS-standard XDG/platform paths with optional non-empty environment overrides.
    pub fn resolve() -> StudioResult<Self> {
        let home_dir = dirs::home_dir()
            .ok_or_else(|| StudioError::Config("Unable to resolve user home directory".into()))?;

        let config_dir = non_empty_env_path("UNIVERSE_STUDIO_CONFIG_DIR")
            .or_else(|| dirs::config_dir().map(|d| d.join("universe-motion-studio")))
            .unwrap_or_else(|| home_dir.join(".config/universe-motion-studio"));

        let data_dir = non_empty_env_path("UNIVERSE_STUDIO_DATA_DIR")
            .or_else(|| dirs::data_local_dir().map(|d| d.join("universe-motion-studio")))
            .unwrap_or_else(|| home_dir.join(".local/share/universe-motion-studio"));

        let blazeai_motion_dir = non_empty_env_path("BLAZEAI_HOME")
            .or_else(|| dirs::data_local_dir().map(|d| d.join("solarui/blazeai")))
            .unwrap_or_else(|| home_dir.join(".local/share/solarui/blazeai"));

        let default_projects_dir = home_dir.join("Projects");

        Ok(Self {
            config_dir,
            data_dir,
            default_projects_dir,
            blazeai_motion_dir,
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("studio.toml")
    }

    pub fn recent_projects_file(&self) -> PathBuf {
        self.data_dir.join("recent_projects.json")
    }
}

/// Persistent studio configuration stored in `studio.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct StudioConfig {
    pub ui_font: String,
    pub mono_font: String,
    pub editor_font_size: f32,
    pub snap_to_grid: bool,
    pub default_ai_model: String,
    pub default_ai_permission_level: u8,
    pub ollama_endpoint: String,
    pub blazeai_memory_enabled: bool,
}

impl Default for StudioConfig {
    fn default() -> Self {
        Self {
            ui_font: "Google Sans Flex".to_string(),
            mono_font: "JetBrains Mono".to_string(),
            editor_font_size: 12.5,
            snap_to_grid: true,
            default_ai_model: "qwen3.5:9b".to_string(),
            default_ai_permission_level: 2,
            ollama_endpoint: "http://127.0.0.1:11434".to_string(),
            blazeai_memory_enabled: true,
        }
    }
}

impl StudioConfig {
    /// Loads configuration from disk, returning defaults if the file does not exist yet.
    pub fn load_or_default(path: &Path) -> StudioResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        toml::from_str(&raw).map_err(|e| StudioError::Config(format!("Invalid TOML: {e}")))
    }

    /// Saves configuration atomically via `tempfile::NamedTempFile::persist`, creating parent directories if needed.
    pub fn save(&self, path: &Path) -> StudioResult<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent)?;
        let serialized = toml::to_string_pretty(self)
            .map_err(|e| StudioError::Serialization(e.to_string()))?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        std::io::Write::write_all(&mut tmp, serialized.as_bytes())?;
        tmp.persist(path).map_err(|e| StudioError::Io(e.error))?;
        Ok(())
    }
}
