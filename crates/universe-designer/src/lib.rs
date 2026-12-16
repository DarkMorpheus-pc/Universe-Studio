pub mod native_designers;
pub mod sync;
pub mod syntax;

pub use native_designers::{PreviewFramework, render_framework_preview_html};
pub use sync::{
    AstSyncOutcome, extract_protected_user_code, render_web_dom_preview_html, sync_code_to_document,
};
pub use syntax::{
    AstNodeInfo, JsxUiCandidate, SyntaxEngine, SyntaxLanguage, SyntaxParseSnapshot, SyntaxSymbol,
};

use serde::{Deserialize, Serialize};
use universe_core::{StudioError, StudioResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DesignerStage {
    #[serde(rename = "stage1-web")]
    Stage1Web,
    #[serde(rename = "stage2-desktop")]
    Stage2Desktop,
    #[serde(rename = "stage3-mobile")]
    Stage3Mobile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FrameworkKind {
    ReactTsx,
    HtmlCssTs,
    VueSfc,
    RustGtk4,
    Qt6Qml,
    RustEgui,
    RustSlint,
    CsharpWinforms,
    CsharpWpf,
    KotlinCompose,
    AndroidXml,
    FlutterDart,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum WidgetType {
    Heading,
    Label,
    Button,
    TextInput,
    CheckBox,
    Slider,
    Select,
    Card,
    ListView,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VisualNodeProperties {
    pub background: String,
    pub text_color: String,
    pub border_radius: f32,
    pub font_size: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_value: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct VisualNodeEvents {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VisualNodeMotion {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub easing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_scale: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VisualNode {
    pub id: String,
    #[serde(rename = "type")]
    pub widget_type: WidgetType,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub visible: bool,
    pub enabled: bool,
    pub properties: VisualNodeProperties,
    #[serde(default)]
    pub events: VisualNodeEvents,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<VisualNodeMotion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<VisualNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VisualDocument {
    pub canvas_title: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub canvas_background: String,
    #[serde(default = "default_layout_mode")]
    pub layout_mode: String,
    pub nodes: Vec<VisualNode>,
}

fn default_layout_mode() -> String {
    "absolute".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiSchemaEnvelope {
    #[serde(rename = "$schema")]
    pub schema_uri: String,
    pub version: String,
    pub project_name: String,
    pub package_id: String,
    pub framework: FrameworkKind,
    pub document: VisualDocument,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NodeLineMapping {
    pub node_id: String,
    pub file_path: String,
    pub declaration_line: usize,
    pub handler_line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AstSyncResult {
    pub updated_document: VisualDocument,
    pub extracted_custom_code: String,
    pub synced_count: usize,
}

/// Validates and parses a `ui.schema.json` envelope string.
pub fn parse_ui_schema(raw_json: &str) -> StudioResult<UiSchemaEnvelope> {
    serde_json::from_str(raw_json)
        .map_err(|e| StudioError::Designer(format!("Invalid UI schema JSON: {e}")))
}

/// Serializes a `UiSchemaEnvelope` into pretty JSON for disk persistence.
pub fn serialize_ui_schema(envelope: &UiSchemaEnvelope) -> StudioResult<String> {
    serde_json::to_string_pretty(envelope)
        .map_err(|e| StudioError::Serialization(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_schema_round_trip() {
        let env = UiSchemaEnvelope {
            schema_uri: "https://blazeos.local/schemas/universe-visual-document-v1.json".into(),
            version: "1.0.0".into(),
            project_name: "BlazeAuthPortal".into(),
            package_id: "com.blaze.webportal".into(),
            framework: FrameworkKind::ReactTsx,
            document: VisualDocument {
                canvas_title: "BlazeAuthPortal — Görsel Pencere".into(),
                canvas_width: 408,
                canvas_height: 396,
                canvas_background: "#14161B".into(),
                layout_mode: "absolute".into(),
                nodes: vec![VisualNode {
                    id: "login_button".into(),
                    widget_type: WidgetType::Button,
                    text: "Oturum Aç".into(),
                    x: 40.0,
                    y: 222.0,
                    width: 168.0,
                    height: 44.0,
                    visible: true,
                    enabled: true,
                    properties: VisualNodeProperties {
                        background: "#3B4252".into(),
                        text_color: "#FFFFFF".into(),
                        border_radius: 8.0,
                        font_size: 14.0,
                        placeholder: None,
                        checked: None,
                        slider_value: None,
                        options: None,
                        align: Some("center".into()),
                        border_color: None,
                    },
                    events: VisualNodeEvents {
                        click: Some("handleLogin".into()),
                        change: None,
                    },
                    motion: None,
                    children: vec![],
                }],
            },
        };

        let json = serialize_ui_schema(&env).expect("serialize");
        let parsed = parse_ui_schema(&json).expect("deserialize");
        assert_eq!(parsed, env);
    }
}
