pub mod config;
pub mod error;
pub mod logging;
pub mod sdk;

pub use config::{StudioConfig, StudioPaths};
pub use error::{StudioError, StudioErrorPayload, StudioResult};
pub use logging::init_logging;
pub use sdk::{ToolProbeStatus, find_binary_in_path, probe_environment};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_in_temp_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg_path = dir.path().join("studio.toml");
        let cfg = StudioConfig {
            editor_font_size: 14.0,
            default_ai_model: "qwen3.5:9b".to_string(),
            ..StudioConfig::default()
        };
        cfg.save(&cfg_path).expect("save config");
        let loaded = StudioConfig::load_or_default(&cfg_path).expect("load config");
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn studio_paths_resolve_without_hardcoded_user() {
        let paths = StudioPaths::resolve().expect("resolve studio paths");
        assert!(paths.blazeai_motion_dir.ends_with("solarui/blazeai"));
        assert!(paths.default_projects_dir.ends_with("Projects"));
    }

    #[test]
    fn sdk_probe_returns_expected_entries() {
        let probed = probe_environment();
        assert!(probed.iter().any(|p| p.id == "dep-rust-toolchain"));
        assert!(probed.iter().any(|p| p.id == "dep-cargo"));
    }
}
