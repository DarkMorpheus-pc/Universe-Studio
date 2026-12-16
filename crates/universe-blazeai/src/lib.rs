pub mod client;
pub mod patch;
pub mod personas;

pub use client::{
    ActiveStreamRegistry, ChatMessage, LlmBackendKind, LlmRuntimeStatus, StreamChunkEvent,
    probe_llm_runtimes, resolve_llamacpp_url, resolve_ollama_url, stream_chat_completion,
};
pub use patch::{
    BlazeApplyEditResult, BlazeDiffLine, BlazeDiffLineKind, BlazeEditPlanStore, BlazeEditPlanView,
    compute_line_diff, extract_edit_proposals,
};
pub use personas::{
    BlazePersonaDescriptor, WorkspaceContextInput, build_context_system_prompt, discover_personas,
    select_persona,
};

use serde::{Deserialize, Serialize};
use std::path::Path;
use universe_core::{StudioConfig, StudioPaths, StudioResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ModelSourceKind {
    BlazeMotionLocal,
    ApiProvider,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlazeModelDescriptor {
    pub id: String,
    pub display_name: String,
    pub source: ModelSourceKind,
    pub provider: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UserMemoryContext {
    pub memory_available: bool,
    pub wiki_index_available: bool,
    pub memory_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlazeMotionCapabilities {
    pub blazeai_dir_exists: bool,
    pub ollama_runtime_detected: bool,
    pub local_models: Vec<BlazeModelDescriptor>,
    pub api_models: Vec<BlazeModelDescriptor>,
    pub personas: Vec<BlazePersonaDescriptor>,
    pub memory: UserMemoryContext,
}

/// Scans `$BLAZEAI_HOME/ollama-models/manifests/registry.ollama.ai/library` for installed local models.
pub fn scan_local_ollama_manifests(blazeai_dir: &Path) -> Vec<BlazeModelDescriptor> {
    let library_dir = blazeai_dir
        .join("ollama-models")
        .join("manifests")
        .join("registry.ollama.ai")
        .join("library");

    let Ok(model_dirs) = std::fs::read_dir(&library_dir) else {
        return Vec::new();
    };

    let mut models = Vec::new();
    for entry in model_dirs.flatten() {
        let model_path = entry.path();
        if !model_path.is_dir() {
            continue;
        }
        let model_name = entry.file_name().to_string_lossy().to_string();
        if let Ok(tags) = std::fs::read_dir(&model_path) {
            for tag_entry in tags.flatten() {
                if tag_entry.path().is_file() {
                    let tag = tag_entry.file_name().to_string_lossy().to_string();
                    let full_id = format!("{model_name}:{tag}");
                    models.push(BlazeModelDescriptor {
                        id: full_id.clone(),
                        display_name: format!("{full_id} (Blaze AI Motion Yerel)"),
                        source: ModelSourceKind::BlazeMotionLocal,
                        provider: "ollama-local".to_string(),
                        available: true,
                    });
                }
            }
        }
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models
}

pub(crate) fn is_regular_non_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
}

pub(crate) fn is_real_non_symlink_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_dir())
}

/// Reads non-secret Blaze AI Motion memory context (`brain/memory.md` and `brain/wiki/index.md`).
/// Never reads or inspects `blazeai_secrets.json` or private key material, and refuses symlinks
/// on both intermediate directories (`brain`, `brain/wiki`) and leaf files.
pub fn read_non_secret_memory_context(blazeai_dir: &Path) -> UserMemoryContext {
    let brain_dir = blazeai_dir.join("brain");
    let brain_safe = is_real_non_symlink_dir(&brain_dir);
    let memory_md = brain_dir.join("memory.md");
    let wiki_dir = brain_dir.join("wiki");
    let wiki_safe = brain_safe && is_real_non_symlink_dir(&wiki_dir);
    let wiki_index = wiki_dir.join("index.md");

    let memory_preview = if brain_safe && is_regular_non_symlink(&memory_md) {
        std::fs::read_to_string(&memory_md).ok().map(|text| {
            text.lines()
                .take(8)
                .collect::<Vec<_>>()
                .join("\n")
        })
    } else {
        None
    };

    UserMemoryContext {
        memory_available: memory_preview.is_some()
            || is_regular_non_symlink(&blazeai_dir.join("memory.json")),
        wiki_index_available: wiki_safe && is_regular_non_symlink(&wiki_index),
        memory_preview,
    }
}

/// Discovers Blaze AI Motion local models, memory readiness, and configured API provider models.
/// Checks only presence of non-secret API configuration markers; never exposes API secrets.
pub fn discover_capabilities(paths: &StudioPaths, _config: &StudioConfig) -> StudioResult<BlazeMotionCapabilities> {
    let dir = &paths.blazeai_motion_dir;
    let local_models = scan_local_ollama_manifests(dir);
    let ollama_runtime_detected = dir.join("runtime").join("ollama").join("bin").is_dir()
        || universe_core::find_binary_in_path("ollama").is_some();

    let has_gemini = std::env::var_os("GEMINI_API_KEY").is_some_and(|v| !v.is_empty());
    let has_openai = std::env::var_os("OPENAI_API_KEY").is_some_and(|v| !v.is_empty());
    let has_anthropic = std::env::var_os("ANTHROPIC_API_KEY").is_some_and(|v| !v.is_empty());

    let mut api_models = Vec::new();
    if has_gemini {
        api_models.push(BlazeModelDescriptor {
            id: "gemini-2.5-pro".into(),
            display_name: "Gemini 2.5 Pro (API)".into(),
            source: ModelSourceKind::ApiProvider,
            provider: "gemini".into(),
            available: true,
        });
    }
    if has_openai {
        api_models.push(BlazeModelDescriptor {
            id: "gpt-4.1".into(),
            display_name: "GPT-4.1 (OpenAI API)".into(),
            source: ModelSourceKind::ApiProvider,
            provider: "openai".into(),
            available: true,
        });
    }
    if has_anthropic {
        api_models.push(BlazeModelDescriptor {
            id: "claude-sonnet-4".into(),
            display_name: "Claude Sonnet 4 (Anthropic API)".into(),
            source: ModelSourceKind::ApiProvider,
            provider: "anthropic".into(),
            available: true,
        });
    }

    Ok(BlazeMotionCapabilities {
        blazeai_dir_exists: dir.is_dir(),
        ollama_runtime_detected,
        local_models,
        api_models,
        personas: discover_personas(dir),
        memory: read_non_secret_memory_context(dir),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_local_ollama_manifests_and_memory_safely() {
        let dir = tempfile::tempdir().expect("tempdir");
        let manifest_dir = dir
            .path()
            .join("ollama-models/manifests/registry.ollama.ai/library/qwen3.5");
        std::fs::create_dir_all(&manifest_dir).expect("mkdir");
        std::fs::write(manifest_dir.join("9b"), "{}").expect("write manifest");

        let brain_dir = dir.path().join("brain");
        std::fs::create_dir_all(brain_dir.join("wiki")).expect("mkdir brain");
        std::fs::write(brain_dir.join("memory.md"), "# User\nPrefers Rust\n").expect("write mem");
        std::fs::write(brain_dir.join("wiki/index.md"), "# Index\n").expect("write index");

        let models = scan_local_ollama_manifests(dir.path());
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "qwen3.5:9b");

        let mem = read_non_secret_memory_context(dir.path());
        assert!(mem.memory_available);
        assert!(mem.wiki_index_available);
        assert!(mem.memory_preview.unwrap().contains("Prefers Rust"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_in_memory_context() {
        let outside = tempfile::tempdir().expect("outside");
        std::fs::write(outside.path().join("memory.md"), "SECRET_OUTSIDE").expect("write");
        std::fs::write(outside.path().join("index.md"), "OUTSIDE_INDEX").expect("write");

        // 1. Leaf file symlink rejected
        let base1 = tempfile::tempdir().expect("base1");
        let brain1 = base1.path().join("brain");
        std::fs::create_dir_all(brain1.join("wiki")).expect("mkdir");
        std::os::unix::fs::symlink(outside.path().join("memory.md"), brain1.join("memory.md"))
            .expect("symlink leaf");
        std::os::unix::fs::symlink(outside.path().join("index.md"), brain1.join("wiki/index.md"))
            .expect("symlink wiki leaf");
        let mem1 = read_non_secret_memory_context(base1.path());
        assert!(!mem1.memory_available);
        assert!(!mem1.wiki_index_available);
        assert!(mem1.memory_preview.is_none());

        // 2. Intermediate brain/ directory symlink rejected
        let base2 = tempfile::tempdir().expect("base2");
        std::os::unix::fs::symlink(outside.path(), base2.path().join("brain"))
            .expect("symlink brain dir");
        let mem2 = read_non_secret_memory_context(base2.path());
        assert!(!mem2.memory_available);
        assert!(mem2.memory_preview.is_none());

        // 3. Intermediate brain/wiki/ directory symlink rejected
        let base3 = tempfile::tempdir().expect("base3");
        std::fs::create_dir_all(base3.path().join("brain")).expect("mkdir");
        std::os::unix::fs::symlink(outside.path(), base3.path().join("brain/wiki"))
            .expect("symlink wiki dir");
        let mem3 = read_non_secret_memory_context(base3.path());
        assert!(!mem3.wiki_index_available);
    }
}
