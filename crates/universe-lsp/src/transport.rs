use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use universe_core::{StudioError, StudioResult};

pub const MAX_HEADER_BYTES: usize = 8 * 1024;
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Encodes a JSON-RPC payload with an exact UTF-8 byte `Content-Length` header.
pub fn encode_frame(payload: &Value) -> StudioResult<Vec<u8>> {
    let body = serde_json::to_vec(payload)
        .map_err(|e| StudioError::Lsp(format!("JSON-RPC encode failed: {e}")))?;
    if body.len() > MAX_MESSAGE_BYTES {
        return Err(StudioError::Lsp(format!(
            "Outgoing LSP message exceeds limit ({} > {} bytes)",
            body.len(),
            MAX_MESSAGE_BYTES
        )));
    }
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Writes one framed JSON-RPC message and flushes the stream.
pub async fn write_frame<W: AsyncWrite + Unpin>(writer: &mut W, payload: &Value) -> StudioResult<()> {
    let frame = encode_frame(payload)?;
    writer
        .write_all(&frame)
        .await
        .map_err(|e| StudioError::Lsp(format!("Failed writing LSP frame: {e}")))?;
    writer
        .flush()
        .await
        .map_err(|e| StudioError::Lsp(format!("Failed flushing LSP frame: {e}")))?;
    Ok(())
}

/// Reads one `Content-Length`-framed JSON-RPC payload from `reader`.
/// Returns `Ok(None)` on clean EOF before any header bytes are read.
pub async fn read_frame<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_message_bytes: usize,
) -> StudioResult<Option<Value>> {
    let mut header_bytes = 0usize;
    let mut content_length: Option<usize> = None;
    let mut saw_any_header_line = false;

    loop {
        let mut line_buf = Vec::new();
        let n = reader
            .read_until(b'\n', &mut line_buf)
            .await
            .map_err(|e| StudioError::Lsp(format!("LSP header read error: {e}")))?;
        if n == 0 {
            if !saw_any_header_line {
                return Ok(None);
            }
            return Err(StudioError::Lsp("Unexpected EOF while reading LSP headers".into()));
        }

        header_bytes = header_bytes.saturating_add(n);
        if header_bytes > MAX_HEADER_BYTES {
            return Err(StudioError::Lsp(format!(
                "LSP header exceeds {MAX_HEADER_BYTES} bytes"
            )));
        }

        if !line_buf.ends_with(b"\n") {
            return Err(StudioError::Lsp("Incomplete LSP header line at EOF".into()));
        }

        let trimmed = std::str::from_utf8(&line_buf)
            .map_err(|_| StudioError::Lsp("LSP header is not valid UTF-8".into()))?
            .trim_end_matches(&['\r', '\n'][..]);

        if trimmed.is_empty() {
            if !saw_any_header_line {
                return Err(StudioError::Lsp("Empty LSP header block without Content-Length".into()));
            }
            break;
        }

        saw_any_header_line = true;
        let (name, val) = trimmed
            .split_once(':')
            .ok_or_else(|| StudioError::Lsp(format!("Malformed LSP header line: {trimmed:?}")))?;
        if name.trim().eq_ignore_ascii_case("Content-Length") {
            let parsed: usize = val
                .trim()
                .parse()
                .map_err(|_| StudioError::Lsp(format!("Invalid Content-Length value: {val:?}")))?;
            if let Some(prev) = content_length
                && prev != parsed
            {
                return Err(StudioError::Lsp(
                    "Conflicting Content-Length headers in LSP frame".into(),
                ));
            }
            content_length = Some(parsed);
        }
    }

    let len = content_length
        .ok_or_else(|| StudioError::Lsp("Missing Content-Length header in LSP frame".into()))?;
    if len == 0 {
        return Err(StudioError::Lsp("LSP frame has zero Content-Length".into()));
    }
    if len > max_message_bytes {
        return Err(StudioError::Lsp(format!(
            "LSP message size {len} exceeds maximum allowed {max_message_bytes} bytes"
        )));
    }

    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .await
        .map_err(|e| StudioError::Lsp(format!("Truncated or unreadable LSP body ({len} bytes): {e}")))?;

    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| StudioError::Lsp(format!("Invalid JSON in LSP body: {e}")))?;
    Ok(Some(val))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use tokio::io::{AsyncRead, BufReader, ReadBuf};

    struct ChunkedReader {
        chunks: Vec<Vec<u8>>,
        idx: usize,
        offset: usize,
    }

    impl ChunkedReader {
        fn new(chunks: Vec<&[u8]>) -> Self {
            Self {
                chunks: chunks.into_iter().map(|c| c.to_vec()).collect(),
                idx: 0,
                offset: 0,
            }
        }
    }

    impl AsyncRead for ChunkedReader {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            if self.idx >= self.chunks.len() {
                return Poll::Ready(Ok(()));
            }
            let chunk = &self.chunks[self.idx];
            let chunk_len = chunk.len();
            let rem = &chunk[self.offset..];
            let n = rem.len().min(buf.remaining());
            buf.put_slice(&rem[..n]);
            self.offset += n;
            if self.offset >= chunk_len {
                self.idx += 1;
                self.offset = 0;
            }
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn frames_exact_utf8_byte_length_for_multibyte_chars() {
        let msg = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "test/utf8",
            "params": { "text": "ığüşöç 🚀 中文" }
        });
        let encoded = encode_frame(&msg).unwrap();
        let body_bytes = serde_json::to_vec(&msg).unwrap();
        let text_str = std::str::from_utf8(&body_bytes).unwrap();
        assert!(body_bytes.len() > text_str.chars().count());
        let expected_hdr = format!("Content-Length: {}\r\n\r\n", body_bytes.len());
        assert!(encoded.starts_with(expected_hdr.as_bytes()));

        let mut reader = BufReader::new(std::io::Cursor::new(encoded));
        let decoded = read_frame(&mut reader, MAX_MESSAGE_BYTES).await.unwrap().unwrap();
        assert_eq!(decoded, msg);
    }

    #[tokio::test]
    async fn handles_fragmented_header_and_body_across_reads() {
        let msg = json!({"jsonrpc": "2.0", "method": "ping", "params": {"k": "değer"}});
        let frame = encode_frame(&msg).unwrap();
        // Split every 3 bytes to fragment both header and body
        let parts: Vec<&[u8]> = frame.chunks(3).collect();
        let mut reader = BufReader::new(ChunkedReader::new(parts));
        let out = read_frame(&mut reader, MAX_MESSAGE_BYTES).await.unwrap().unwrap();
        assert_eq!(out, msg);
        assert!(read_frame(&mut reader, MAX_MESSAGE_BYTES).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn handles_coalesced_multiple_messages_in_single_buffer() {
        let m1 = json!({"jsonrpc": "2.0", "id": 1, "result": "one"});
        let m2 = json!({"jsonrpc": "2.0", "id": 2, "result": "two"});
        let mut combined = encode_frame(&m1).unwrap();
        combined.extend_from_slice(&encode_frame(&m2).unwrap());

        let mut reader = BufReader::new(std::io::Cursor::new(combined));
        assert_eq!(read_frame(&mut reader, MAX_MESSAGE_BYTES).await.unwrap().unwrap(), m1);
        assert_eq!(read_frame(&mut reader, MAX_MESSAGE_BYTES).await.unwrap().unwrap(), m2);
        assert!(read_frame(&mut reader, MAX_MESSAGE_BYTES).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn rejects_malformed_and_oversized_messages() {
        // Missing Content-Length
        let mut r1 = BufReader::new(std::io::Cursor::new(b"Content-Type: application/vscode-jsonrpc\r\n\r\n{}"));
        assert!(read_frame(&mut r1, MAX_MESSAGE_BYTES).await.is_err());

        // Malformed header without colon
        let mut r2 = BufReader::new(std::io::Cursor::new(b"BrokenHeader\r\n\r\n"));
        assert!(read_frame(&mut r2, MAX_MESSAGE_BYTES).await.is_err());

        // Oversized Content-Length
        let mut r3 = BufReader::new(std::io::Cursor::new(b"Content-Length: 99999999\r\n\r\n{}"));
        let err = read_frame(&mut r3, 1024).await.unwrap_err().to_string();
        assert!(err.contains("exceeds maximum"), "{err}");

        // Truncated body
        let mut r4 = BufReader::new(std::io::Cursor::new(b"Content-Length: 20\r\n\r\n{\"a\":1}"));
        assert!(read_frame(&mut r4, MAX_MESSAGE_BYTES).await.is_err());
    }
}
