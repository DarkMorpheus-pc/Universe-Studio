use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(untagged)]
pub enum RequestId {
    Number(i64),
    String(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: RequestId,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RpcNotification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: RequestId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IncomingRpc {
    Response(RpcResponse),
    Request(RpcRequest),
    Notification(RpcNotification),
}

impl IncomingRpc {
    /// Parses a raw JSON-RPC 2.0 payload into Response / Request / Notification.
    pub fn from_value(v: Value) -> Result<Self, String> {
        let obj = v.as_object().ok_or_else(|| "JSON-RPC payload must be an object".to_string())?;
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Err("JSON-RPC payload missing jsonrpc=\"2.0\"".to_string());
        }
        let has_id = obj.contains_key("id") && !obj.get("id").is_some_and(Value::is_null);
        let has_method = obj.get("method").and_then(Value::as_str).is_some();

        if has_id && has_method {
            serde_json::from_value::<RpcRequest>(v)
                .map(IncomingRpc::Request)
                .map_err(|e| format!("Invalid JSON-RPC request: {e}"))
        } else if has_id {
            serde_json::from_value::<RpcResponse>(v)
                .map(IncomingRpc::Response)
                .map_err(|e| format!("Invalid JSON-RPC response: {e}"))
        } else if has_method {
            serde_json::from_value::<RpcNotification>(v)
                .map(IncomingRpc::Notification)
                .map_err(|e| format!("Invalid JSON-RPC notification: {e}"))
        } else {
            Err("JSON-RPC object has neither method nor id".to_string())
        }
    }
}

/// Wire diagnostic shape emitted by LSP `textDocument/publishDiagnostics`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WirePosition {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WireRange {
    pub start: WirePosition,
    pub end: WirePosition,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WireDiagnostic {
    pub range: WireRange,
    #[serde(default)]
    pub severity: Option<u32>,
    pub message: String,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublishDiagnosticsParams {
    pub uri: String,
    #[serde(default)]
    pub version: Option<i32>,
    #[serde(default)]
    pub diagnostics: Vec<WireDiagnostic>,
}

pub fn severity_label(severity: Option<u32>) -> &'static str {
    match severity {
        Some(1) => "error",
        Some(2) => "warning",
        Some(3) => "information",
        Some(4) => "hint",
        _ => "info",
    }
}
