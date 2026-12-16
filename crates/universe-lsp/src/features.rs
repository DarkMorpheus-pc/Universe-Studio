use crate::LspCompletionItem;
use crate::document::normalize_file_uri;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use universe_core::{StudioError, StudioResult};
use universe_fs::{read_workspace_file, resolve_workspace_path, write_workspace_file};

pub const DEFAULT_PLAN_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspRange {
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspCompletionRichItem {
    pub label: String,
    pub kind: Option<u32>,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub insert_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspHoverResult {
    pub contents: String,
    pub range: Option<LspRange>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspLocation {
    pub relative_path: Option<String>,
    pub uri: String,
    pub range: LspRange,
    pub inside_workspace: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspTextEditPreview {
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
    pub new_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspFileEditPlan {
    pub relative_path: String,
    pub edits: Vec<LspTextEditPreview>,
    pub new_content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEditPlan {
    pub workspace_root: String,
    pub files: Vec<LspFileEditPlan>,
    pub blocked_reasons: Vec<String>,
    pub plan_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEditApplyResult {
    pub applied_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspPrepareRenameResult {
    pub can_rename: bool,
    pub range: Option<LspRange>,
    pub placeholder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LspCodeActionItem {
    pub title: String,
    pub kind: Option<String>,
    pub is_preferred: bool,
    pub edit_plan: Option<WorkspaceEditPlan>,
}

pub fn parse_range(v: &Value) -> Option<LspRange> {
    let s = v.get("start")?;
    let e = v.get("end")?;
    Some(LspRange {
        start_line: s.get("line")?.as_u64()? as u32,
        start_character: s.get("character")?.as_u64()? as u32,
        end_line: e.get("line")?.as_u64()? as u32,
        end_character: e.get("character")?.as_u64()? as u32,
    })
}

fn percent_decode_path(raw_uri: &str) -> Option<PathBuf> {
    let norm = normalize_file_uri(raw_uri);
    let rest = norm.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(val) = u8::from_str_radix(hex, 16)
            {
                out.push(val);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let s = String::from_utf8(out).ok()?;
    Some(PathBuf::from(s))
}

/// Maps a `file://` URI to a workspace-relative path ONLY if it stays inside `workspace_canon`.
pub fn uri_to_workspace_relative(workspace_canon: &Path, uri: &str) -> Option<String> {
    let abs = percent_decode_path(uri)?;
    let canon = std::fs::canonicalize(&abs).ok()?;
    let rel = canon.strip_prefix(workspace_canon).ok()?;
    let rel_str = rel.to_str()?.replace('\\', "/");
    if rel_str.is_empty() || rel_str == ".git" || rel_str.starts_with(".git/") {
        return None;
    }
    Some(rel_str)
}

pub fn parse_completion_response(raw: &Value) -> Vec<LspCompletionRichItem> {
    let items_val = if let Some(arr) = raw.as_array() {
        arr.as_slice()
    } else if let Some(arr) = raw.get("items").and_then(Value::as_array) {
        arr.as_slice()
    } else {
        return Vec::new();
    };

    items_val
        .iter()
        .take(200)
        .filter_map(|item| {
            let label = item.get("label")?.as_str()?.to_string();
            let kind = item.get("kind").and_then(Value::as_u64).map(|k| k as u32);
            let detail = item.get("detail").and_then(Value::as_str).map(ToString::to_string);
            let insert_text = item
                .get("textEdit")
                .and_then(|te| te.get("newText"))
                .and_then(Value::as_str)
                .or_else(|| item.get("insertText").and_then(Value::as_str))
                .map(ToString::to_string);
            let documentation = match item.get("documentation") {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Object(obj)) => obj.get("value").and_then(Value::as_str).map(ToString::to_string),
                _ => None,
            };
            Some(LspCompletionRichItem {
                label,
                kind,
                detail,
                documentation,
                insert_text,
            })
        })
        .collect()
}

pub fn to_basic_completion_items(items: Vec<LspCompletionRichItem>) -> Vec<LspCompletionItem> {
    items
        .into_iter()
        .map(|i| LspCompletionItem {
            label: i.label,
            detail: i.detail,
            insert_text: i.insert_text,
        })
        .collect()
}

pub fn parse_hover_response(raw: &Value) -> Option<LspHoverResult> {
    if raw.is_null() {
        return None;
    }
    let contents = extract_hover_contents(raw.get("contents")?)?;
    if contents.trim().is_empty() {
        return None;
    }
    let range = raw.get("range").and_then(parse_range);
    Some(LspHoverResult { contents, range })
}

fn extract_hover_contents(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(obj) => {
            if let Some(val) = obj.get("value").and_then(Value::as_str) {
                if let Some(lang) = obj.get("language").and_then(Value::as_str) {
                    return Some(format!("```{lang}\n{val}\n```"));
                }
                return Some(val.to_string());
            }
            None
        }
        Value::Array(arr) => {
            let parts: Vec<String> = arr.iter().filter_map(extract_hover_contents).collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n\n"))
            }
        }
        _ => None,
    }
}

pub fn parse_locations_response(workspace_canon: &Path, raw: &Value) -> Vec<LspLocation> {
    let mut list = Vec::new();
    if raw.is_null() {
        return list;
    }
    let arr: Vec<&Value> = if let Some(a) = raw.as_array() {
        a.iter().collect()
    } else if raw.is_object() {
        vec![raw]
    } else {
        return list;
    };

    for item in arr {
        // Supports both Location { uri, range } and LocationLink { targetUri, targetSelectionRange / targetRange }
        let (uri_opt, range_opt) = if let Some(uri) = item.get("uri").and_then(Value::as_str) {
            (Some(uri), item.get("range").and_then(parse_range))
        } else if let Some(uri) = item.get("targetUri").and_then(Value::as_str) {
            let r = item
                .get("targetSelectionRange")
                .and_then(parse_range)
                .or_else(|| item.get("targetRange").and_then(parse_range));
            (Some(uri), r)
        } else {
            (None, None)
        };

        if let (Some(uri), Some(range)) = (uri_opt, range_opt) {
            let rel = uri_to_workspace_relative(workspace_canon, uri);
            list.push(LspLocation {
                inside_workspace: rel.is_some(),
                relative_path: rel,
                uri: normalize_file_uri(uri),
                range,
            });
        }
    }
    list
}

pub fn parse_prepare_rename_response(raw: &Value) -> LspPrepareRenameResult {
    if raw.is_null() {
        return LspPrepareRenameResult {
            can_rename: false,
            range: None,
            placeholder: None,
        };
    }
    if raw.get("defaultBehavior").and_then(Value::as_bool) == Some(true) {
        return LspPrepareRenameResult {
            can_rename: true,
            range: None,
            placeholder: None,
        };
    }
    if let Some(range) = raw.get("range").and_then(parse_range) {
        return LspPrepareRenameResult {
            can_rename: true,
            range: Some(range),
            placeholder: raw.get("placeholder").and_then(Value::as_str).map(ToString::to_string),
        };
    }
    if let Some(range) = parse_range(raw) {
        return LspPrepareRenameResult {
            can_rename: true,
            range: Some(range),
            placeholder: None,
        };
    }
    LspPrepareRenameResult {
        can_rename: false,
        range: None,
        placeholder: None,
    }
}

/// Converts an LSP `(line, utf16_col)` position to a byte offset in `text`.
fn lsp_pos_to_byte_offset(text: &str, target_line: u32, target_utf16_col: u32) -> StudioResult<usize> {
    let mut line: u32 = 0;
    let mut byte_idx = 0usize;
    for chunk in text.split_inclusive('\n') {
        if line == target_line {
            let line_no_nl = chunk.strip_suffix('\n').unwrap_or(chunk);
            let line_no_crlf = line_no_nl.strip_suffix('\r').unwrap_or(line_no_nl);
            let mut utf16_count: u32 = 0;
            for (rel_byte, ch) in line_no_crlf.char_indices() {
                if utf16_count >= target_utf16_col {
                    return Ok(byte_idx + rel_byte);
                }
                utf16_count += ch.len_utf16() as u32;
            }
            return Ok(byte_idx + line_no_crlf.len());
        }
        byte_idx += chunk.len();
        line += 1;
    }
    if line == target_line {
        return Ok(text.len());
    }
    Err(StudioError::Lsp(format!(
        "LSP TextEdit line {target_line} out of bounds (file has {line} lines)"
    )))
}

fn apply_text_edits_to_string(original: &str, edits: &[LspTextEditPreview]) -> StudioResult<String> {
    let mut indexed: Vec<(usize, usize, &str)> = Vec::with_capacity(edits.len());
    for e in edits {
        let start = lsp_pos_to_byte_offset(original, e.start_line, e.start_character)?;
        let end = lsp_pos_to_byte_offset(original, e.end_line, e.end_character)?;
        if end < start {
            return Err(StudioError::Lsp("Invalid LSP TextEdit: end precedes start".into()));
        }
        indexed.push((start, end, e.new_text.as_str()));
    }
    // Sort descending by start byte so earlier offsets remain valid as we splice
    indexed.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut out = original.to_string();
    let mut prev_start = usize::MAX;
    for (start, end, new_text) in indexed {
        if end > prev_start {
            return Err(StudioError::Lsp("Overlapping LSP TextEdits rejected".into()));
        }
        out.replace_range(start..end, new_text);
        prev_start = start;
    }
    Ok(out)
}

fn content_digest(bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0xaf63bd4c8601b7df;
    for &b in bytes {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.rotate_left(7) ^ u64::from(b);
        h2 = h2.wrapping_mul(0x9e3779b97f4a7c15);
    }
    format!("{:016x}{:016x}:{}", h1, h2, bytes.len())
}

#[derive(Debug, Clone)]
struct StoredWorkspacePlan {
    workspace_root: String,
    files: Vec<LspFileEditPlan>,
    base_hashes: BTreeMap<String, String>,
    doc_versions: BTreeMap<String, i32>,
    expires_at: Instant,
}

/// Server-side registry of `WorkspaceEditPlan`s with cryptographic random one-time nonces,
/// TTL expiration, document version binding, and pre-apply disk content re-verification.
#[derive(Debug, Default)]
pub struct WorkspaceEditPlanStore {
    plans: Mutex<HashMap<String, StoredWorkspacePlan>>,
}

impl WorkspaceEditPlanStore {
    pub fn register(
        &self,
        mut plan: WorkspaceEditPlan,
        base_hashes: BTreeMap<String, String>,
        doc_versions: BTreeMap<String, i32>,
        ttl: Duration,
    ) -> WorkspaceEditPlan {
        let nonce = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        plan.plan_token = nonce.clone();
        let now = Instant::now();
        let mut guard = self.plans.lock().unwrap_or_else(|p| p.into_inner());
        guard.retain(|_, v| v.expires_at > now);
        guard.insert(
            nonce,
            StoredWorkspacePlan {
                workspace_root: plan.workspace_root.clone(),
                files: plan.files.clone(),
                base_hashes,
                doc_versions,
                expires_at: now + ttl,
            },
        );
        plan
    }

    pub fn consume_and_apply(
        &self,
        workspace_root: &Path,
        plan: &WorkspaceEditPlan,
        current_doc_versions: &BTreeMap<String, i32>,
        confirm: bool,
    ) -> StudioResult<WorkspaceEditApplyResult> {
        if !confirm {
            return Err(StudioError::Lsp(
                "WorkspaceEdit açık kullanıcı onayı olmadan uygulanmaz (confirm=true gerekir)".into(),
            ));
        }
        if !plan.blocked_reasons.is_empty() {
            return Err(StudioError::Lsp(format!(
                "WorkspaceEdit güvenlik nedeniyle engellendi: {}",
                plan.blocked_reasons.join("; ")
            )));
        }
        let stored = {
            let mut guard = self.plans.lock().unwrap_or_else(|p| p.into_inner());
            guard.remove(&plan.plan_token)
        }
        .ok_or_else(|| {
            StudioError::Lsp(
                "WorkspaceEdit plan token geçersiz, süresi dolmuş veya daha önce kullanılmış".into(),
            )
        })?;

        if Instant::now() > stored.expires_at {
            return Err(StudioError::Lsp(
                "WorkspaceEdit plan süresi doldu; lütfen yeniden önizleme oluşturun".into(),
            ));
        }

        let ws_canon = std::fs::canonicalize(workspace_root)?;
        let ws_str = ws_canon.display().to_string();
        if stored.workspace_root != ws_str || plan.workspace_root != ws_str {
            return Err(StudioError::InvalidPath {
                path: plan.workspace_root.clone(),
                reason: "WorkspaceEdit plan belongs to a different workspace".into(),
            });
        }
        if stored.files != plan.files {
            return Err(StudioError::Lsp(
                "WorkspaceEdit plan içeriği sunucu kaydıyla uyuşmuyor".into(),
            ));
        }

        for f in &stored.files {
            if let Some(expected_ver) = stored.doc_versions.get(&f.relative_path)
                && current_doc_versions.get(&f.relative_path) != Some(expected_ver)
            {
                return Err(StudioError::Lsp(format!(
                    "'{}' belgesi plan oluşturulduktan sonra değişti; yeniden planlayın",
                    f.relative_path
                )));
            }
            resolve_workspace_path(&ws_canon, Path::new(&f.relative_path))?;
            let current_disk = read_workspace_file(&ws_canon, Path::new(&f.relative_path))?;
            let expected_hash = stored.base_hashes.get(&f.relative_path).ok_or_else(|| {
                StudioError::Lsp(format!("'{}' için baz içerik özeti eksik", f.relative_path))
            })?;
            if &content_digest(current_disk.content.as_bytes()) != expected_hash {
                return Err(StudioError::Lsp(format!(
                    "'{}' dosyası disk üzerinde plan oluşturulduktan sonra değişmiş; işlem durduruldu",
                    f.relative_path
                )));
            }
        }

        let mut applied_files = Vec::with_capacity(stored.files.len());
        for f in &stored.files {
            write_workspace_file(&ws_canon, Path::new(&f.relative_path), &f.new_content)?;
            applied_files.push(f.relative_path.clone());
        }
        Ok(WorkspaceEditApplyResult { applied_files })
    }
}

pub fn plan_workspace_edit_with_hashes(
    workspace_root: &Path,
    raw_edit: &Value,
) -> StudioResult<(WorkspaceEditPlan, BTreeMap<String, String>)> {
    let ws_canon = std::fs::canonicalize(workspace_root)?;
    let mut per_uri: BTreeMap<String, Vec<LspTextEditPreview>> = BTreeMap::new();
    let mut blocked_reasons = Vec::new();

    if let Some(changes) = raw_edit.get("changes").and_then(Value::as_object) {
        for (uri, edits_val) in changes {
            if let Some(arr) = edits_val.as_array() {
                let entry = per_uri.entry(uri.to_string()).or_default();
                for e in arr {
                    if let (Some(r), Some(nt)) = (
                        e.get("range").and_then(parse_range),
                        e.get("newText").and_then(Value::as_str),
                    ) {
                        entry.push(LspTextEditPreview {
                            start_line: r.start_line,
                            start_character: r.start_character,
                            end_line: r.end_line,
                            end_character: r.end_character,
                            new_text: nt.to_string(),
                        });
                    }
                }
            }
        }
    }

    if let Some(doc_changes) = raw_edit.get("documentChanges").and_then(Value::as_array) {
        for item in doc_changes {
            if let Some(kind) = item.get("kind").and_then(Value::as_str) {
                blocked_reasons.push(format!(
                    "Dosya düzeyinde '{kind}' WorkspaceEdit işlemi güvenlik nedeniyle otomatik desteklenmiyor"
                ));
                continue;
            }
            if let (Some(uri), Some(edits_arr)) = (
                item.get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Value::as_str),
                item.get("edits").and_then(Value::as_array),
            ) {
                let entry = per_uri.entry(uri.to_string()).or_default();
                for e in edits_arr {
                    if let (Some(r), Some(nt)) = (
                        e.get("range").and_then(parse_range),
                        e.get("newText").and_then(Value::as_str),
                    ) {
                        entry.push(LspTextEditPreview {
                            start_line: r.start_line,
                            start_character: r.start_character,
                            end_line: r.end_line,
                            end_character: r.end_character,
                            new_text: nt.to_string(),
                        });
                    }
                }
            }
        }
    }

    let mut files = Vec::new();
    let mut base_hashes = BTreeMap::new();
    for (uri, edits) in per_uri {
        if edits.is_empty() {
            continue;
        }
        let Some(rel_path) = uri_to_workspace_relative(&ws_canon, &uri) else {
            blocked_reasons.push(format!(
                "'{uri}' aktif proje kapsamı dışında veya güvensiz; WorkspaceEdit reddedildi"
            ));
            continue;
        };
        if let Err(err) = resolve_workspace_path(&ws_canon, Path::new(&rel_path)) {
            blocked_reasons.push(format!("'{rel_path}': {err}"));
            continue;
        }
        let current = read_workspace_file(&ws_canon, Path::new(&rel_path))?;
        base_hashes.insert(rel_path.clone(), content_digest(current.content.as_bytes()));
        let new_content = apply_text_edits_to_string(&current.content, &edits)?;
        files.push(LspFileEditPlan {
            relative_path: rel_path,
            edits,
            new_content,
        });
    }

    let ws_str = ws_canon.display().to_string();
    let plan = WorkspaceEditPlan {
        workspace_root: ws_str,
        files,
        blocked_reasons,
        plan_token: format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()),
    };
    Ok((plan, base_hashes))
}

/// Converts a raw LSP `WorkspaceEdit` JSON value into a validated, previewable plan.
/// Never writes to disk. Rejects any edit targeting paths outside `workspace_root`, `.git`, or symlinks.
pub fn plan_workspace_edit(workspace_root: &Path, raw_edit: &Value) -> StudioResult<WorkspaceEditPlan> {
    Ok(plan_workspace_edit_with_hashes(workspace_root, raw_edit)?.0)
}

/// Direct helper (used in unit/integration tests that do not go through `LspManager::plan_store`).
pub fn apply_workspace_edit(
    workspace_root: &Path,
    plan: &WorkspaceEditPlan,
    confirm: bool,
) -> StudioResult<WorkspaceEditApplyResult> {
    if !confirm {
        return Err(StudioError::Lsp(
            "WorkspaceEdit açık kullanıcı onayı olmadan uygulanmaz (confirm=true gerekir)".into(),
        ));
    }
    if !plan.blocked_reasons.is_empty() {
        return Err(StudioError::Lsp(format!(
            "WorkspaceEdit güvenlik nedeniyle engellendi: {}",
            plan.blocked_reasons.join("; ")
        )));
    }
    let ws_canon = std::fs::canonicalize(workspace_root)?;
    let ws_str = ws_canon.display().to_string();
    if plan.workspace_root != ws_str {
        return Err(StudioError::InvalidPath {
            path: plan.workspace_root.clone(),
            reason: "WorkspaceEdit plan belongs to a different workspace".into(),
        });
    }
    for f in &plan.files {
        resolve_workspace_path(&ws_canon, Path::new(&f.relative_path))?;
    }
    let mut applied_files = Vec::with_capacity(plan.files.len());
    for f in &plan.files {
        write_workspace_file(&ws_canon, Path::new(&f.relative_path), &f.new_content)?;
        applied_files.push(f.relative_path.clone());
    }
    Ok(WorkspaceEditApplyResult { applied_files })
}

pub fn parse_code_actions_response_with_store(
    workspace_root: &Path,
    raw: &Value,
    store: Option<(&WorkspaceEditPlanStore, &BTreeMap<String, i32>)>,
) -> StudioResult<Vec<LspCodeActionItem>> {
    let Some(arr) = raw.as_array() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in arr.iter().take(50) {
        let Some(title) = item.get("title").and_then(Value::as_str) else {
            continue;
        };
        let kind = item
            .get("kind")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let is_preferred = item
            .get("isPreferred")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let edit_plan = match item.get("edit") {
            Some(edit_val) if edit_val.is_object() => {
                let (plan, hashes) = plan_workspace_edit_with_hashes(workspace_root, edit_val)?;
                if let Some((st, vers)) = store {
                    Some(st.register(plan, hashes, vers.clone(), DEFAULT_PLAN_TTL))
                } else {
                    Some(plan)
                }
            }
            _ => None,
        };
        out.push(LspCodeActionItem {
            title: title.to_string(),
            kind,
            is_preferred,
            edit_plan,
        });
    }
    Ok(out)
}

pub fn parse_code_actions_response(
    workspace_root: &Path,
    raw: &Value,
) -> StudioResult<Vec<LspCodeActionItem>> {
    parse_code_actions_response_with_store(workspace_root, raw, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blocks_workspace_edit_escaping_project_or_without_confirm() {
        let ws = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let outside_file = outside.path().join("secret.rs");
        std::fs::write(&outside_file, "fn secret() {}\n").unwrap();
        std::fs::write(ws.path().join("main.rs"), "fn old_name() {}\n").unwrap();

        let outside_uri = crate::document::path_to_file_uri(&outside_file).unwrap();
        let raw_bad = json!({
            "changes": {
                outside_uri: [{
                    "range": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 9}},
                    "newText": "pwned"
                }]
            }
        });
        let plan_bad = plan_workspace_edit(ws.path(), &raw_bad).unwrap();
        assert!(!plan_bad.blocked_reasons.is_empty());
        assert!(apply_workspace_edit(ws.path(), &plan_bad, true).is_err());
        assert_eq!(std::fs::read_to_string(&outside_file).unwrap(), "fn secret() {}\n");

        let inside_uri =
            crate::document::path_to_file_uri(&std::fs::canonicalize(ws.path().join("main.rs")).unwrap())
                .unwrap();
        let raw_ok = json!({
            "changes": {
                inside_uri: [{
                    "range": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 11}},
                    "newText": "new_name"
                }]
            }
        });
        let plan_ok = plan_workspace_edit(ws.path(), &raw_ok).unwrap();
        assert!(plan_ok.blocked_reasons.is_empty());
        assert!(apply_workspace_edit(ws.path(), &plan_ok, false).is_err());
        let applied = apply_workspace_edit(ws.path(), &plan_ok, true).unwrap();
        assert_eq!(applied.applied_files, vec!["main.rs"]);
        assert_eq!(
            std::fs::read_to_string(ws.path().join("main.rs")).unwrap(),
            "fn new_name() {}\n"
        );
    }

    #[test]
    fn plan_store_enforces_one_time_nonce_ttl_and_disk_reverification() {
        let ws = tempfile::tempdir().unwrap();
        let ws_canon = std::fs::canonicalize(ws.path()).unwrap();
        std::fs::write(ws_canon.join("a.rs"), "fn alpha() {}\n").unwrap();
        let uri = crate::document::path_to_file_uri(&ws_canon.join("a.rs")).unwrap();
        let raw = json!({
            "changes": {
                uri: [{
                    "range": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 8}},
                    "newText": "beta"
                }]
            }
        });

        let store = WorkspaceEditPlanStore::default();
        let mut vers = BTreeMap::new();
        vers.insert("a.rs".to_string(), 1);

        // 1. One-time consumption
        let (p1, h1) = plan_workspace_edit_with_hashes(&ws_canon, &raw).unwrap();
        let reg1 = store.register(p1, h1, vers.clone(), Duration::from_secs(60));
        assert!(store.consume_and_apply(&ws_canon, &reg1, &vers, false).is_err());
        assert!(store.consume_and_apply(&ws_canon, &reg1, &vers, true).is_ok());
        assert!(
            store.consume_and_apply(&ws_canon, &reg1, &vers, true).is_err(),
            "reusing same token must fail"
        );

        // 2. Expired TTL rejected
        let (p2, h2) = plan_workspace_edit_with_hashes(&ws_canon, &raw).unwrap();
        let reg2 = store.register(p2, h2, vers.clone(), Duration::from_millis(0));
        std::thread::sleep(Duration::from_millis(5));
        assert!(store.consume_and_apply(&ws_canon, &reg2, &vers, true).is_err());

        // 3. Stale disk content rejected
        let (p3, h3) = plan_workspace_edit_with_hashes(&ws_canon, &raw).unwrap();
        let reg3 = store.register(p3, h3, vers.clone(), Duration::from_secs(60));
        std::fs::write(ws_canon.join("a.rs"), "fn external_change() {}\n").unwrap();
        let err = store.consume_and_apply(&ws_canon, &reg3, &vers, true).unwrap_err();
        assert!(err.to_string().contains("disk üzerinde"), "{err}");
    }
}
