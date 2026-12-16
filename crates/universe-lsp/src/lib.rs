pub mod document;
pub mod features;
pub mod manager;
pub mod protocol;
pub mod rust_workspace;
pub mod security;
pub mod session;
pub mod transport;
pub mod ts_workspace;

pub use document::{DocumentStore, normalize_file_uri, path_to_file_uri};
pub use features::{
    LspCodeActionItem, LspCompletionRichItem, LspFileEditPlan, LspHoverResult, LspLocation,
    LspPrepareRenameResult, LspRange, LspTextEditPreview, WorkspaceEditApplyResult,
    WorkspaceEditPlan, apply_workspace_edit, parse_code_actions_response,
    parse_completion_response, parse_hover_response, parse_locations_response,
    parse_prepare_rename_response, plan_workspace_edit,
};
pub use manager::{LspManager, LspStartRequest, MAX_LSP_SESSIONS, noop_emitter};
pub use rust_workspace::{
    CargoWorkspaceInfo, RustAnalyzerStatus, discover_cargo_workspace, discover_rust_analyzer,
};
pub use ts_workspace::{
    TsWorkspaceInfo, TypeScriptServerStatus, discover_ts_workspace, discover_typescript_server,
};
pub use security::KNOWN_SERVER_BINARIES;
pub use session::{LspEvent, LspEventSink, LspSessionInfo, LspSessionState};

use serde::{Deserialize, Serialize};
use universe_core::{StudioResult, find_binary_in_path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspServerSpec {
    pub language_id: String,
    pub binary: String,
    pub args: Vec<String>,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspPosition {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspDiagnostic {
    pub file_path: String,
    pub line: u32,
    pub character: u32,
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspCompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub insert_text: Option<String>,
}

/// Lists supported Language Server specifications and whether their binaries exist on `$PATH`.
pub fn discover_language_servers() -> StudioResult<Vec<LspServerSpec>> {
    Ok(KNOWN_SERVER_BINARIES
        .iter()
        .map(|(language_id, binary, args)| LspServerSpec {
            language_id: (*language_id).to_string(),
            binary: (*binary).to_string(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
            available: find_binary_in_path(binary).is_some(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_known_language_server_specs() {
        let specs = discover_language_servers().expect("discover");
        assert!(specs.iter().any(|s| s.language_id == "rust" && s.binary == "rust-analyzer"));
        assert!(specs.iter().any(|s| s.language_id == "typescript"));
    }
}
