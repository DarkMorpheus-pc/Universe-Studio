use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use universe_core::{StudioError, StudioResult};
use universe_fs::resolve_workspace_path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPreviewLaunchResult {
    pub url: String,
    pub port: u16,
    pub opened_in_browser: bool,
    pub browser_message: String,
}

#[derive(Default)]
pub struct LocalWebPreviewServer {
    inner: tokio::sync::Mutex<Option<RunningServer>>,
}

struct RunningServer {
    port: u16,
    active_root: Arc<Mutex<PathBuf>>,
}

fn has_blocked_web_segment(path: &Path) -> bool {
    for comp in path.components() {
        let seg = comp.as_os_str().to_string_lossy();
        if matches!(
            seg.as_ref(),
            ".git"
                | ".blaze-signing"
                | "blazeai_secrets.json"
                | ".ssh"
                | ".gnupg"
                | "id_rsa"
                | "id_ed25519"
        ) {
            return true;
        }
    }
    let raw = path.to_string_lossy();
    raw.contains(".blaze-signing")
        || raw.contains("blazeai_secrets.json")
        || raw.contains("/.gnupg")
        || raw.contains("/.ssh")
}

fn read_regular_file_nofollow(path: &Path, max_bytes: u64) -> std::io::Result<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "not a regular non-symlink file",
        ));
    }
    if meta.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds preview limit",
        ));
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = opts.open(path)?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    f.read_to_end(&mut buf)?;
    Ok(buf)
}

impl LocalWebPreviewServer {
    pub async fn serve_and_launch(
        &self,
        workspace_root: &Path,
        relative_entry: &str,
        open_external_browser: bool,
    ) -> StudioResult<WebPreviewLaunchResult> {
        let clean_entry = relative_entry.trim_start_matches('/');
        let check_rel = if clean_entry.is_empty() {
            Path::new("index.html")
        } else {
            Path::new(clean_entry)
        };
        if has_blocked_web_segment(check_rel) {
            return Err(StudioError::InvalidPath {
                path: check_rel.display().to_string(),
                reason: "Gizli veya korunan yol web önizlemesinde sunulamaz.".into(),
            });
        }
        let resolved_entry = resolve_workspace_path(workspace_root, check_rel)?;
        if has_blocked_web_segment(&resolved_entry) {
            return Err(StudioError::InvalidPath {
                path: check_rel.display().to_string(),
                reason: "Gizli veya korunan yol web önizlemesinde sunulamaz.".into(),
            });
        }
        let meta = std::fs::symlink_metadata(&resolved_entry)?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(StudioError::NotFound(format!(
                "Web önizleme dosyası diskte bulunamadı: {}",
                check_rel.display()
            )));
        }

        let port = self.ensure_listener(workspace_root).await?;
        let url_path = check_rel.to_string_lossy().replace('\\', "/");
        let url = format!("http://127.0.0.1:{port}/{url_path}");

        let mut opened_in_browser = false;
        let browser_message = if open_external_browser {
            match launch_default_browser(&url) {
                Ok(()) => {
                    opened_in_browser = true;
                    format!("Varsayılan web tarayıcısında açıldı: {url}")
                }
                Err(err) => {
                    format!("Yerel sunucu hazır ({url}), ancak tarayıcı başlatılamadı: {err}")
                }
            }
        } else {
            format!("Yerel HTTP önizleme sunucusu hazır: {url}")
        };

        Ok(WebPreviewLaunchResult {
            url,
            port,
            opened_in_browser,
            browser_message,
        })
    }

    async fn ensure_listener(&self, workspace_root: &Path) -> StudioResult<u16> {
        let mut guard = self.inner.lock().await;
        if let Some(existing) = guard.as_ref() {
            if let Ok(mut r) = existing.active_root.lock() {
                *r = workspace_root.to_path_buf();
            }
            return Ok(existing.port);
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| StudioError::Process(format!("Yerel HTTP sunucusu başlatılamadı: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| StudioError::Process(format!("Port okunamadı: {e}")))?
            .port();
        let active_root = Arc::new(Mutex::new(workspace_root.to_path_buf()));
        let loop_root = active_root.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let root_ref = loop_root.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 8192];
                    let Ok(n) = stream.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let raw_target = parts.next().unwrap_or("/");
                    if method != "GET" && method != "HEAD" {
                        let _ = write_http_response(
                            &mut stream,
                            "405 Method Not Allowed",
                            "text/plain; charset=utf-8",
                            b"Method Not Allowed",
                        )
                        .await;
                        return;
                    }

                    let path_only = raw_target.split('?').next().unwrap_or("/");
                    let decoded = percent_decode_path(path_only);
                    let rel_str = decoded.trim_start_matches('/');
                    let rel_str = if rel_str.is_empty() { "index.html" } else { rel_str };
                    let rel_path = Path::new(rel_str);
                    if has_blocked_web_segment(rel_path) {
                        let _ = write_http_response(
                            &mut stream,
                            "403 Forbidden",
                            "text/plain; charset=utf-8",
                            b"Forbidden",
                        )
                        .await;
                        return;
                    }

                    let root_dir = match root_ref.lock() {
                        Ok(g) => g.clone(),
                        Err(_) => return,
                    };

                    let resolved = match resolve_workspace_path(&root_dir, rel_path) {
                        Ok(p) => p,
                        Err(_) => {
                            let _ = write_http_response(
                                &mut stream,
                                "403 Forbidden",
                                "text/plain; charset=utf-8",
                                b"Forbidden",
                            )
                            .await;
                            return;
                        }
                    };

                    let target_file = if resolved.is_dir() {
                        match resolve_workspace_path(&root_dir, &rel_path.join("index.html")) {
                            Ok(idx) => idx,
                            Err(_) => {
                                let _ = write_http_response(
                                    &mut stream,
                                    "403 Forbidden",
                                    "text/plain; charset=utf-8",
                                    b"Forbidden",
                                )
                                .await;
                                return;
                            }
                        }
                    } else {
                        resolved
                    };

                    if has_blocked_web_segment(&target_file) {
                        let _ = write_http_response(
                            &mut stream,
                            "403 Forbidden",
                            "text/plain; charset=utf-8",
                            b"Forbidden",
                        )
                        .await;
                        return;
                    }

                    let read_path = target_file.clone();
                    let read_res = tokio::task::spawn_blocking(move || {
                        read_regular_file_nofollow(&read_path, 16 * 1024 * 1024)
                    })
                    .await;

                    match read_res {
                        Ok(Ok(bytes)) => {
                            let mime = guess_mime(&target_file);
                            let body = if method == "HEAD" { &[][..] } else { &bytes[..] };
                            let _ = write_http_response(&mut stream, "200 OK", mime, body).await;
                        }
                        Ok(Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                            let _ = write_http_response(
                                &mut stream,
                                "403 Forbidden",
                                "text/plain; charset=utf-8",
                                b"Forbidden",
                            )
                            .await;
                        }
                        _ => {
                            let _ = write_http_response(
                                &mut stream,
                                "404 Not Found",
                                "text/plain; charset=utf-8",
                                b"Not Found",
                            )
                            .await;
                        }
                    }
                });
            }
        });

        *guard = Some(RunningServer { port, active_root });
        Ok(port)
    }
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    if !body.is_empty() {
        stream.write_all(body).await?;
    }
    stream.flush().await
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn guess_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        _ => "text/plain; charset=utf-8",
    }
}

fn launch_default_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let mut child = std::process::Command::new("xdg-open")
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("xdg-open çalıştırılamadı: {e}"))?;
        // Reap exit status asynchronously so xdg-open never leaves a <defunct> zombie
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let mut child = std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("open çalıştırılamadı: {e}"))?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("start çalıştırılamadı: {e}"))
    }
}
