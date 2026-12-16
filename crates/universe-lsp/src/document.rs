use std::collections::HashMap;
use std::path::Path;
use universe_core::{StudioError, StudioResult};

/// Converts an absolute canonical path into a normalized `file://` URI.
pub fn path_to_file_uri(abs_path: &Path) -> StudioResult<String> {
    let raw = abs_path.to_str().ok_or_else(|| StudioError::InvalidPath {
        path: abs_path.display().to_string(),
        reason: "Non-UTF-8 path cannot be represented as LSP URI".into(),
    })?;
    let normalized = raw.replace('\\', "/");
    let mut encoded = String::with_capacity(normalized.len() + 16);
    encoded.push_str("file://");
    if !normalized.starts_with('/') {
        encoded.push('/');
    }
    for b in normalized.as_bytes() {
        let ch = *b;
        let safe = ch.is_ascii_alphanumeric() || matches!(ch, b'/' | b'-' | b'_' | b'.' | b'~' | b':');
        if safe {
            encoded.push(ch as char);
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{ch:02X}"));
        }
    }
    Ok(encoded)
}

/// Normalizes a `file://` URI so that equivalent encodings (case of hex escapes,
/// redundant `./`, trailing slashes) compare equal.
pub fn normalize_file_uri(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix("file://") else {
        return uri.to_string();
    };
    let decoded = percent_decode(rest);
    let mut parts: Vec<&str> = Vec::new();
    for seg in decoded.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let clean = format!("/{}", parts.join("/"));
    path_to_file_uri(Path::new(&clean)).unwrap_or_else(|_| uri.to_string())
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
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
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Debug, Clone)]
pub struct OpenDocument {
    pub uri: String,
    pub relative_path: String,
    pub language_id: String,
    pub version: i32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenAction {
    Opened(i32),
    AlreadyOpenChanged(i32),
}

#[derive(Debug, Default)]
pub struct DocumentStore {
    docs: HashMap<String, OpenDocument>,
}

impl DocumentStore {
    pub fn open(&mut self, uri: String, relative_path: String, language_id: String, text: String) -> OpenAction {
        let norm = normalize_file_uri(&uri);
        if let Some(existing) = self.docs.get_mut(&norm) {
            // Duplicate open: treat as monotonic version bump via didChange rather than illegal double didOpen.
            existing.version += 1;
            existing.text = text;
            existing.language_id = language_id;
            return OpenAction::AlreadyOpenChanged(existing.version);
        }
        self.docs.insert(
            norm.clone(),
            OpenDocument {
                uri: norm,
                relative_path,
                language_id,
                version: 1,
                text,
            },
        );
        OpenAction::Opened(1)
    }

    pub fn change(&mut self, uri: &str, text: String, expected_version: Option<i32>) -> StudioResult<i32> {
        let norm = normalize_file_uri(uri);
        let doc = self
            .docs
            .get_mut(&norm)
            .ok_or_else(|| StudioError::Lsp(format!("Document not open in LSP session: {norm}")))?;
        if let Some(exp) = expected_version
            && exp < doc.version
        {
            return Err(StudioError::Lsp(format!(
                "Rejected stale document change for {norm}: client version {exp} < current {}",
                doc.version
            )));
        }
        doc.version += 1;
        doc.text = text;
        Ok(doc.version)
    }

    pub fn save(&self, uri: &str) -> StudioResult<&OpenDocument> {
        let norm = normalize_file_uri(uri);
        self.docs
            .get(&norm)
            .ok_or_else(|| StudioError::Lsp(format!("Cannot save closed document in LSP: {norm}")))
    }

    /// Idempotent close: returns `Some(uri)` if the document was open, `None` if already closed.
    pub fn close(&mut self, uri: &str) -> Option<OpenDocument> {
        let norm = normalize_file_uri(uri);
        self.docs.remove(&norm)
    }

    pub fn get(&self, uri: &str) -> Option<&OpenDocument> {
        self.docs.get(&normalize_file_uri(uri))
    }

    /// Returns true if an incoming `publishDiagnostics` notification is fresh enough to accept.
    /// Rejects diagnostics for closed documents or explicitly older document versions.
    pub fn accept_diagnostics(&self, uri: &str, diag_version: Option<i32>) -> Option<&OpenDocument> {
        let doc = self.get(uri)?;
        if let Some(v) = diag_version
            && v < doc.version
        {
            return None;
        }
        Some(doc)
    }

    pub fn list_uris(&self) -> Vec<String> {
        self.docs.keys().cloned().collect()
    }

    pub fn all_versions(&self) -> std::collections::BTreeMap<String, i32> {
        self.docs
            .values()
            .map(|d| (d.relative_path.clone(), d.version))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_file_uris_consistently() {
        let p = Path::new("/tmp/my project/src/main.rs");
        let uri = path_to_file_uri(p).unwrap();
        assert_eq!(uri, "file:///tmp/my%20project/src/main.rs");
        assert_eq!(normalize_file_uri("file:///tmp/my%20project/./src/../src/main.rs"), uri);
        assert_eq!(normalize_file_uri("file:///tmp/my%20project/src/main.rs"), uri);
    }

    #[test]
    fn rejects_stale_versions_and_handles_duplicate_open_close() {
        let mut store = DocumentStore::default();
        let uri = "file:///ws/src/lib.rs".to_string();
        assert_eq!(
            store.open(uri.clone(), "src/lib.rs".into(), "rust".into(), "v1".into()),
            OpenAction::Opened(1)
        );
        // Duplicate open becomes monotonic version 2
        assert_eq!(
            store.open(uri.clone(), "src/lib.rs".into(), "rust".into(), "v2".into()),
            OpenAction::AlreadyOpenChanged(2)
        );
        assert_eq!(store.change(&uri, "v3".into(), Some(2)).unwrap(), 3);
        // Stale change rejected
        assert!(store.change(&uri, "old".into(), Some(1)).is_err());

        // Stale diagnostics rejected, current diagnostics accepted
        assert!(store.accept_diagnostics(&uri, Some(2)).is_none());
        assert!(store.accept_diagnostics(&uri, Some(3)).is_some());
        assert!(store.accept_diagnostics(&uri, None).is_some());

        // Duplicate close is safe/idempotent
        assert!(store.close(&uri).is_some());
        assert!(store.close(&uri).is_none());
        assert!(store.accept_diagnostics(&uri, None).is_none());
    }
}
