use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::sync::{Mutex, mpsc};
use universe_core::{StudioError, StudioResult};

pub const DEFAULT_OLLAMA_URL: &str = "http://127.0.0.1:11434";
pub const DEFAULT_LLAMACPP_URL: &str = "http://127.0.0.1:8080";
const MAX_STREAM_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LlmBackendKind {
    Ollama,
    LlamaCpp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmRuntimeStatus {
    pub ollama_online: bool,
    pub ollama_url: String,
    pub ollama_models: Vec<String>,
    pub llamacpp_online: bool,
    pub llamacpp_url: String,
    pub llamacpp_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamChunkEvent {
    pub request_id: String,
    pub delta: String,
    pub done: bool,
    pub model: String,
    pub persona_id: String,
}

#[derive(Default)]
pub struct ActiveStreamRegistry {
    tokens: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl ActiveStreamRegistry {
    pub async fn register(&self, request_id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.tokens
            .lock()
            .await
            .insert(request_id.to_string(), flag.clone());
        flag
    }

    pub async fn cancel(&self, request_id: &str) -> bool {
        if let Some(flag) = self.tokens.lock().await.get(request_id) {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub async fn remove(&self, request_id: &str) {
        self.tokens.lock().await.remove(request_id);
    }
}

pub fn resolve_ollama_url(override_url: Option<&str>) -> String {
    override_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .or_else(|| {
            std::env::var("OLLAMA_HOST")
                .ok()
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if s.starts_with("http://") || s.starts_with("https://") {
                        s
                    } else {
                        format!("http://{s}")
                    }
                })
        })
        .unwrap_or_else(|| DEFAULT_OLLAMA_URL.to_string())
}

pub fn resolve_llamacpp_url(override_url: Option<&str>) -> String {
    override_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .or_else(|| {
            std::env::var("LLAMACPP_URL")
                .ok()
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_LLAMACPP_URL.to_string())
}

fn build_http_client(timeout: Duration) -> StudioResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| StudioError::BlazeAi(format!("HTTP istemcisi başlatılamadı: {e}")))
}

pub async fn probe_llm_runtimes(
    ollama_override: Option<&str>,
    llamacpp_override: Option<&str>,
) -> LlmRuntimeStatus {
    let ollama_url = resolve_ollama_url(ollama_override);
    let llamacpp_url = resolve_llamacpp_url(llamacpp_override);
    let client = match build_http_client(Duration::from_millis(1200)) {
        Ok(c) => c,
        Err(_) => {
            return LlmRuntimeStatus {
                ollama_online: false,
                ollama_url,
                ollama_models: Vec::new(),
                llamacpp_online: false,
                llamacpp_url,
                llamacpp_models: Vec::new(),
            };
        }
    };

    let (ollama_online, ollama_models) = match client.get(format!("{ollama_url}/api/tags")).send().await {
        Ok(resp) if resp.status().is_success() => {
            let json: serde_json::Value = resp.json().await.unwrap_or_default();
            let models = json
                .get("models")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            (true, models)
        }
        _ => (false, Vec::new()),
    };

    let (llamacpp_online, llamacpp_models) =
        match client.get(format!("{llamacpp_url}/v1/models")).send().await {
            Ok(resp) if resp.status().is_success() => {
                let json: serde_json::Value = resp.json().await.unwrap_or_default();
                let models = json
                    .get("data")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|m| m.get("id").and_then(|n| n.as_str()).map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                (true, models)
            }
            _ => (false, Vec::new()),
        };

    LlmRuntimeStatus {
        ollama_online,
        ollama_url,
        ollama_models,
        llamacpp_online,
        llamacpp_url,
        llamacpp_models,
    }
}

pub async fn stream_chat_completion(
    backend: LlmBackendKind,
    base_url: &str,
    model: &str,
    messages: Vec<ChatMessage>,
    request_id: String,
    persona_id: String,
    cancel_flag: Arc<AtomicBool>,
    tx: mpsc::Sender<StreamChunkEvent>,
) -> StudioResult<String> {
    let client = build_http_client(Duration::from_secs(180))?;
    let base = base_url.trim_end_matches('/');

    let (url, body) = match backend {
        LlmBackendKind::Ollama => (
            format!("{base}/api/chat"),
            serde_json::json!({
                "model": model,
                "messages": messages,
                "stream": true,
            }),
        ),
        LlmBackendKind::LlamaCpp => (
            format!("{base}/v1/chat/completions"),
            serde_json::json!({
                "model": model,
                "messages": messages,
                "stream": true,
            }),
        ),
    };

    let mut resp = client.post(&url).json(&body).send().await.map_err(|e| {
        StudioError::BlazeAi(format!(
            "Yerel LLM sunucusuna bağlanılamadı ({url}): {e}. Ollama veya llama.cpp servisinin çalıştığından emin olun."
        ))
    })?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(StudioError::BlazeAi(format!(
            "LLM sunucusu hata döndürdü ({status}): {}",
            text.chars().take(240).collect::<String>()
        )));
    }

    let mut raw_buf: Vec<u8> = Vec::new();
    let mut full_text = String::new();
    let mut finished = false;

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            let _ = tx
                .send(StreamChunkEvent {
                    request_id: request_id.clone(),
                    delta: String::new(),
                    done: true,
                    model: model.to_string(),
                    persona_id: persona_id.clone(),
                })
                .await;
            return Ok(full_text);
        }

        let next_chunk = tokio::select! {
            res = resp.chunk() => {
                res.map_err(|e| StudioError::BlazeAi(format!("Akış okuma hatası: {e}")))?
            }
            _ = async {
                loop {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    if cancel_flag.load(Ordering::SeqCst) {
                        break;
                    }
                }
            } => {
                let _ = tx
                    .send(StreamChunkEvent {
                        request_id: request_id.clone(),
                        delta: String::new(),
                        done: true,
                        model: model.to_string(),
                        persona_id: persona_id.clone(),
                    })
                    .await;
                return Ok(full_text);
            }
        };

        let Some(chunk) = next_chunk else {
            break;
        };

        if full_text.len() + raw_buf.len() + chunk.len() > MAX_STREAM_BYTES {
            return Err(StudioError::BlazeAi(
                "Akış yanıt boyutu güvenlik sınırını (512 KB) aştı".into(),
            ));
        }

        raw_buf.extend_from_slice(&chunk);

        while let Some(nl) = raw_buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = raw_buf.drain(..=nl).collect();
            let line = String::from_utf8_lossy(&line_bytes).trim().to_string();
            if line.is_empty() {
                continue;
            }
            if let Some((delta, is_done)) = parse_stream_line(backend, &line)? {
                if !delta.is_empty() {
                    full_text.push_str(&delta);
                    let _ = tx
                        .send(StreamChunkEvent {
                            request_id: request_id.clone(),
                            delta,
                            done: false,
                            model: model.to_string(),
                            persona_id: persona_id.clone(),
                        })
                        .await;
                }
                if is_done {
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            break;
        }
    }

    let trailing = String::from_utf8_lossy(&raw_buf).trim().to_string();
    if !finished && !trailing.is_empty() {
        if let Some((delta, _)) = parse_stream_line(backend, &trailing)? {
            if !delta.is_empty() {
                full_text.push_str(&delta);
                let _ = tx
                    .send(StreamChunkEvent {
                        request_id: request_id.clone(),
                        delta,
                        done: false,
                        model: model.to_string(),
                        persona_id: persona_id.clone(),
                    })
                    .await;
            }
        }
    }

    let _ = tx
        .send(StreamChunkEvent {
            request_id,
            delta: String::new(),
            done: true,
            model: model.to_string(),
            persona_id,
        })
        .await;

    Ok(full_text)
}

fn parse_stream_line(backend: LlmBackendKind, line: &str) -> StudioResult<Option<(String, bool)>> {
    match backend {
        LlmBackendKind::Ollama => {
            let val: serde_json::Value = serde_json::from_str(line).map_err(|e| {
                StudioError::BlazeAi(format!("Geçersiz Ollama JSON satırı: {e}"))
            })?;
            if let Some(err) = val.get("error").and_then(|e| e.as_str()) {
                return Err(StudioError::BlazeAi(format!("Ollama hatası: {err}")));
            }
            let delta = val
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_str())
                .or_else(|| val.get("response").and_then(|r| r.as_str()))
                .unwrap_or("")
                .to_string();
            let done = val.get("done").and_then(|d| d.as_bool()).unwrap_or(false);
            Ok(Some((delta, done)))
        }
        LlmBackendKind::LlamaCpp => {
            let Some(payload) = line.strip_prefix("data:") else {
                return Ok(None);
            };
            let payload = payload.trim();
            if payload == "[DONE]" {
                return Ok(Some((String::new(), true)));
            }
            let val: serde_json::Value = serde_json::from_str(payload).map_err(|e| {
                StudioError::BlazeAi(format!("Geçersiz llama.cpp SSE JSON satırı: {e}"))
            })?;
            let delta = val
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("delta"))
                .and_then(|d| d.get("content"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let done = val
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("finish_reason"))
                .is_some_and(|r| !r.is_null());
            Ok(Some((delta, done)))
        }
    }
}
