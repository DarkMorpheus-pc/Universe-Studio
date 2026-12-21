use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use universe_core::{StudioError, StudioResult};
use universe_fs::resolve_workspace_path;
use uuid::Uuid;

const MAX_EXT_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
const EXT_IMG_PREFIX: &str = "/__blaze_ext_img/";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPreviewLaunchResult {
    pub url: String,
    pub port: u16,
    pub opened_in_browser: bool,
    pub browser_message: String,
    pub preview_token: String,
}

#[derive(Default)]
pub struct LocalWebPreviewServer {
    inner: tokio::sync::Mutex<Option<RunningServer>>,
}

struct RunningServer {
    port: u16,
    session_token: String,
    active_root: Arc<Mutex<PathBuf>>,
    overlay_files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    ext_img_handles: Arc<Mutex<HashMap<String, PathBuf>>>,
}

pub(crate) fn has_blocked_web_segment(path: &Path) -> bool {
    for comp in path.components() {
        let seg = comp.as_os_str().to_string_lossy();
        if matches!(
            seg.as_ref(),
            ".git"
                | ".blaze-signing"
                | "blazeai_secrets.json"
                | ".ssh"
                | ".gnupg"
                | ".config"
                | ".aws"
                | ".kube"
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
        || raw.contains("/.config")
        || raw.contains("/.aws")
        || raw.contains("/.kube")
        || raw.contains("/.local/share/keyrings")
}

fn is_allowed_image_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico"
    )
}

pub(crate) fn validate_external_image_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("Harici görsel yolu mutlak olmalıdır.".into());
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Üst dizin geçişi (..) engellendi.".into());
    }
    if has_blocked_web_segment(path) {
        return Err("Hassas veya engellenmiş dizindeki dosya sunulamaz.".into());
    }
    if !is_allowed_image_extension(path) {
        return Err("Yalnızca izinli görsel uzantıları sunulabilir.".into());
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Görsel okunamadı: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Sembolik bağ veya özel dosya sunulamaz.".into());
    }
    if meta.len() > MAX_EXT_IMAGE_BYTES {
        return Err("Görsel 25 MB sınırını aşıyor.".into());
    }
    let canon = std::fs::canonicalize(path)
        .map_err(|e| format!("Görsel yolu çözümlenemedi: {e}"))?;
    if has_blocked_web_segment(&canon) {
        return Err("Çözümlenen yol engellenmiş dizinde.".into());
    }
    Ok(canon)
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
    let f = opts.open(path)?;
    let mut buf = Vec::with_capacity(meta.len().min(max_bytes) as usize);
    f.take(max_bytes + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds preview limit",
        ));
    }
    Ok(buf)
}

fn normalize_rel_key(raw: &str) -> Option<String> {
    let cleaned = raw.replace('\\', "/");
    let trimmed = cleaned.trim_start_matches('/').trim_start_matches("./");
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute()
        || p.components().any(|c| matches!(c, Component::ParentDir))
        || has_blocked_web_segment(p)
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn workspace_has_rel_path(
    workspace_root: &Path,
    overlay: &HashMap<String, Vec<u8>>,
    rel_str: &str,
) -> bool {
    let Some(norm) = normalize_rel_key(rel_str) else {
        return false;
    };
    if overlay.contains_key(&norm) {
        return true;
    }
    if let Ok(resolved) = resolve_workspace_path(workspace_root, Path::new(&norm)) {
        if let Ok(meta) = std::fs::symlink_metadata(&resolved) {
            return !meta.file_type().is_symlink() && meta.is_file();
        }
    }
    false
}

fn register_or_get_handle(handles: &mut HashMap<String, PathBuf>, canon: PathBuf) -> String {
    if let Some((existing_id, _)) = handles.iter().find(|(_, p)| *p == &canon) {
        return format!("{EXT_IMG_PREFIX}{existing_id}");
    }
    let id = Uuid::new_v4().simple().to_string();
    handles.insert(id.clone(), canon);
    format!("{EXT_IMG_PREFIX}{id}")
}

fn maybe_rewrite_abs_image_url(
    raw_url: &str,
    workspace_root: &Path,
    overlay: &HashMap<String, Vec<u8>>,
    handles: &mut HashMap<String, PathBuf>,
) -> Option<String> {
    let trimmed = raw_url.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") || trimmed.starts_with(EXT_IMG_PREFIX) {
        return None;
    }
    let path_part = trimmed.split(&['?', '#'][..]).next().unwrap_or(trimmed);
    let decoded = percent_decode_path(path_part);
    let rel_candidate = decoded.trim_start_matches('/');
    if workspace_has_rel_path(workspace_root, overlay, rel_candidate) {
        return None;
    }
    let canon = validate_external_image_path(Path::new(&decoded)).ok()?;
    Some(register_or_get_handle(handles, canon))
}

pub(crate) fn transform_preview_css(
    css: &str,
    workspace_root: &Path,
    overlay: &HashMap<String, Vec<u8>>,
    handles: &mut HashMap<String, PathBuf>,
) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        // Skip /* ... */ CSS comments verbatim
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            out.push_str(&css[start..i]);
            continue;
        }

        // Match case-insensitive `url(`
        if i + 4 <= bytes.len()
            && css[i..].len() >= 4
            && bytes[i].eq_ignore_ascii_case(&b'u')
            && bytes[i + 1].eq_ignore_ascii_case(&b'r')
            && bytes[i + 2].eq_ignore_ascii_case(&b'l')
            && bytes[i + 3] == b'('
        {
            out.push_str(&css[i..i + 4]);
            i += 4;
            let ws_start = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push_str(&css[ws_start..i]);

            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                out.push(quote as char);
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                let val = &css[val_start..i];
                if let Some(rewritten) =
                    maybe_rewrite_abs_image_url(val, workspace_root, overlay, handles)
                {
                    out.push_str(&rewritten);
                } else {
                    out.push_str(val);
                }
                if i < bytes.len() {
                    out.push(quote as char);
                    i += 1;
                }
            } else {
                let val_start = i;
                while i < bytes.len() && bytes[i] != b')' {
                    i += 1;
                }
                let val = &css[val_start..i];
                if let Some(rewritten) =
                    maybe_rewrite_abs_image_url(val, workspace_root, overlay, handles)
                {
                    out.push_str(&rewritten);
                } else {
                    out.push_str(val);
                }
            }
            continue;
        }

        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn find_ascii_case_insensitive(haystack: &str, needle_lower: &str) -> Option<usize> {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return None;
    }
    hb.windows(nb.len())
        .position(|w| w.iter().zip(nb.iter()).all(|(a, b)| a.to_ascii_lowercase() == *b))
}

fn rewrite_tag_attributes(
    attrs: &str,
    workspace_root: &Path,
    overlay: &HashMap<String, Vec<u8>>,
    handles: &mut HashMap<String, PathBuf>,
) -> String {
    let mut out = String::with_capacity(attrs.len());
    let bytes = attrs.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        // Copy whitespace or non-name separators
        if bytes[i].is_ascii_whitespace() || bytes[i] == b'/' {
            let ch = attrs[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        // Read attribute name
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let name = &attrs[name_start..i];
        out.push_str(name);

        let ws1_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&attrs[ws1_start..i]);

        if i < bytes.len() && bytes[i] == b'=' {
            out.push('=');
            i += 1;
            let ws2_start = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push_str(&attrs[ws2_start..i]);

            let name_lower = name.to_ascii_lowercase();
            let is_url_attr = matches!(name_lower.as_str(), "src" | "poster" | "href");
            let is_style_attr = name_lower == "style";

            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                out.push(quote as char);
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let val = &attrs[val_start..i];
                if is_url_attr {
                    if let Some(rewritten) =
                        maybe_rewrite_abs_image_url(val, workspace_root, overlay, handles)
                    {
                        out.push_str(&rewritten);
                    } else {
                        out.push_str(val);
                    }
                } else if is_style_attr {
                    out.push_str(&transform_preview_css(val, workspace_root, overlay, handles));
                } else {
                    out.push_str(val);
                }
                if i < bytes.len() {
                    out.push(quote as char);
                    i += 1;
                }
            } else {
                let val_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                let val = &attrs[val_start..i];
                if is_url_attr {
                    if let Some(rewritten) =
                        maybe_rewrite_abs_image_url(val, workspace_root, overlay, handles)
                    {
                        out.push_str(&rewritten);
                    } else {
                        out.push_str(val);
                    }
                } else {
                    out.push_str(val);
                }
            }
        }
    }

    out
}

fn build_preview_bridge_script(token: &str) -> String {
    let safe_token = token
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>();
    format!(
        r##"<script data-blaze-bridge="1">(function(){{var T="{safe_token}";var inspectOn=false;var ov=null;var badge=null;function send(p){{try{{p.token=T;window.parent.postMessage(p,"*");}}catch(_){{}}}}function fmt(a){{try{{if(typeof a==="string")return a;if(a instanceof Error)return a.stack||a.message||String(a);return JSON.stringify(a);}}catch(_){{return String(a);}}}}["log","warn","error"].forEach(function(lv){{var orig=console[lv];console[lv]=function(){{var parts=[];for(var i=0;i<arguments.length;i++)parts.push(fmt(arguments[i]));send({{type:"blaze-live-console",level:lv,message:parts.join(" "),line:null}});if(orig)return orig.apply(console,arguments);}};}});window.addEventListener("error",function(e){{var t=e.target;if(t&&t!==window&&t.tagName==="IMG"){{send({{type:"blaze-live-console",level:"error",message:"Görsel yüklenemedi: "+(t.getAttribute("src")||""),line:Number(t.getAttribute("data-blaze-line"))||null}});return;}}send({{type:"blaze-live-console",level:"error",message:e.message||"Betik hatası",line:e.lineno||null}});}},true);window.addEventListener("unhandledrejection",function(e){{send({{type:"blaze-live-console",level:"error",message:"Yakalanmamış Promise hatası: "+fmt(e.reason),line:null}});}});function ensureOverlay(){{if(ov)return;ov=document.createElement("div");ov.setAttribute("data-blaze-inspector","1");ov.style.cssText="position:fixed;pointer-events:none;z-index:2147483646;border:2px solid #3B82F6;background:rgba(59,130,246,0.14);border-radius:2px;display:none;box-sizing:border-box;";badge=document.createElement("div");badge.setAttribute("data-blaze-inspector","1");badge.style.cssText="position:fixed;pointer-events:none;z-index:2147483647;background:#1E293B;color:#E2E8F0;font:11px/1.3 monospace;padding:2px 6px;border-radius:3px;border:1px solid #3B82F6;display:none;white-space:nowrap;";document.documentElement.appendChild(ov);document.documentElement.appendChild(badge);}}function hideOverlay(){{if(ov)ov.style.display="none";if(badge)badge.style.display="none";}}function targetEl(node){{if(!node||node.nodeType!==1)return null;if(node.getAttribute&&node.getAttribute("data-blaze-inspector"))return null;return node.closest?node.closest("[data-blaze-line]")||node:node;}}document.addEventListener("mousemove",function(e){{if(!inspectOn)return;var el=targetEl(e.target);if(!el){{hideOverlay();return;}}ensureOverlay();var r=el.getBoundingClientRect();ov.style.display="block";ov.style.left=r.left+"px";ov.style.top=r.top+"px";ov.style.width=r.width+"px";ov.style.height=r.height+"px";var lbl=el.tagName.toLowerCase()+(el.id?"#"+el.id:"")+(typeof el.className==="string"&&el.className.trim()?"."+el.className.trim().split(/\s+/).slice(0,2).join("."):"")+"  "+Math.round(r.width)+"x"+Math.round(r.height);badge.textContent=lbl;badge.style.display="block";badge.style.left=Math.max(4,Math.min(window.innerWidth-220,r.left))+"px";badge.style.top=(r.top>26?r.top-24:r.bottom+4)+"px";}},true);document.addEventListener("click",function(e){{if(!inspectOn)return;var el=targetEl(e.target);if(!el)return;e.preventDefault();e.stopPropagation();var ln=Number(el.getAttribute("data-blaze-line"))||0;send({{type:"blaze-inspect-select",line:ln,tag:el.tagName.toLowerCase(),id:el.id||"",className:typeof el.className==="string"?el.className:"",textPreview:(el.textContent||"").trim().slice(0,80)}});}},true);window.addEventListener("message",function(e){{if(!e.data||e.data.token!==T)return;if(e.data.type==="blaze-inspect-mode"){{inspectOn=Boolean(e.data.enabled);document.documentElement.style.cursor=inspectOn?"crosshair":"";if(!inspectOn)hideOverlay();}}}});try{{var sk="blaze_scroll_"+location.pathname;var saved=sessionStorage.getItem(sk);if(saved){{var xy=JSON.parse(saved);window.scrollTo(xy[0]||0,xy[1]||0);}}window.addEventListener("beforeunload",function(){{try{{sessionStorage.setItem(sk,JSON.stringify([window.scrollX,window.scrollY]));}}catch(_){{}}}});}}catch(_){{}}}})();</script>"##
    )
}

pub(crate) fn transform_preview_html(
    html: &str,
    token: &str,
    workspace_root: &Path,
    overlay: &HashMap<String, Vec<u8>>,
    handles: &mut HashMap<String, PathBuf>,
) -> String {
    let mut out = String::with_capacity(html.len() + 2048);
    let bytes = html.as_bytes();
    let mut i = 0usize;
    let mut line: usize = 1;
    let mut last_body_close_offset: Option<usize> = None;

    while i < bytes.len() {
        if bytes[i] != b'<' {
            let ch = html[i..].chars().next().unwrap();
            if ch == '\n' {
                line += 1;
            }
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        // HTML comment <!-- ... -->
        if html[i..].starts_with("<!--") {
            let start = i;
            if let Some(rel_end) = html[i + 4..].find("-->") {
                i = i + 4 + rel_end + 3;
            } else {
                i = bytes.len();
            }
            let chunk = &html[start..i];
            line += chunk.bytes().filter(|&b| b == b'\n').count();
            out.push_str(chunk);
            continue;
        }

        // Declaration <!...> or processing instruction <?...>
        if i + 1 < bytes.len() && (bytes[i + 1] == b'!' || bytes[i + 1] == b'?') {
            let start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            out.push_str(&html[start..i]);
            continue;
        }

        // Closing tag </...>
        if i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            let close_tag = &html[start..i];
            let close_inner = close_tag
                .trim_start_matches("</")
                .trim_end_matches('>')
                .trim();
            if close_inner.eq_ignore_ascii_case("body") {
                last_body_close_offset = Some(out.len());
            }
            out.push_str(close_tag);
            continue;
        }

        // Opening tag <tagName ...>
        let tag_start_line = line;
        let tag_start = i;
        i += 1; // skip '<'
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b':')
        {
            i += 1;
        }
        if i == name_start {
            // Bare '<' not starting a valid tag
            out.push('<');
            continue;
        }
        let tag_name = &html[name_start..i];
        let tag_lower = tag_name.to_ascii_lowercase();

        // Scan until closing '>' respecting quoted attribute values
        let attrs_start = i;
        let mut quote: Option<u8> = None;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\n' {
                line += 1;
            }
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                quote = Some(b);
            } else if b == b'>' {
                break;
            }
            i += 1;
        }
        if i >= bytes.len() {
            out.push_str(&html[tag_start..]);
            break;
        }
        let attrs_raw = &html[attrs_start..i];
        i += 1; // consume '>'

        let rewritten_attrs = rewrite_tag_attributes(attrs_raw, workspace_root, overlay, handles);
        let skip_line_tag = matches!(
            tag_lower.as_str(),
            "html" | "head" | "meta" | "title" | "link" | "base" | "script" | "style"
        ) || attrs_raw.contains("data-blaze-line=");

        out.push('<');
        out.push_str(tag_name);
        if !skip_line_tag {
            out.push_str(&format!(" data-blaze-line=\"{tag_start_line}\""));
        }
        out.push_str(&rewritten_attrs);
        out.push('>');

        // Raw text elements: <script> and <style>
        if tag_lower == "script" && !attrs_raw.trim_end().ends_with('/') {
            let body_start = i;
            if let Some(rel_close) = find_ascii_case_insensitive(&html[i..], "</script") {
                let body = &html[body_start..i + rel_close];
                line += body.bytes().filter(|&b| b == b'\n').count();
                out.push_str(body);
                i += rel_close;
            } else {
                let body = &html[body_start..];
                line += body.bytes().filter(|&b| b == b'\n').count();
                out.push_str(body);
                i = bytes.len();
            }
        } else if tag_lower == "style" && !attrs_raw.trim_end().ends_with('/') {
            let body_start = i;
            if let Some(rel_close) = find_ascii_case_insensitive(&html[i..], "</style") {
                let body = &html[body_start..i + rel_close];
                line += body.bytes().filter(|&b| b == b'\n').count();
                out.push_str(&transform_preview_css(body, workspace_root, overlay, handles));
                i += rel_close;
            } else {
                let body = &html[body_start..];
                line += body.bytes().filter(|&b| b == b'\n').count();
                out.push_str(&transform_preview_css(body, workspace_root, overlay, handles));
                i = bytes.len();
            }
        }
    }

    let bridge = build_preview_bridge_script(token);
    if let Some(body_close) = last_body_close_offset {
        let mut final_html = String::with_capacity(out.len() + bridge.len());
        final_html.push_str(&out[..body_close]);
        final_html.push_str(&bridge);
        final_html.push_str(&out[body_close..]);
        final_html
    } else {
        out.push_str(&bridge);
        out
    }
}

fn parse_query_params(raw_target: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some((_, qs)) = raw_target.split_once('?') else {
        return map;
    };
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode_path(k), percent_decode_path(v));
    }
    map
}

impl LocalWebPreviewServer {
    pub async fn sync_buffers(
        &self,
        workspace_root: &Path,
        files: HashMap<String, String>,
    ) -> StudioResult<()> {
        let _ = self.ensure_listener(workspace_root).await?;
        let guard = self.inner.lock().await;
        if let Some(srv) = guard.as_ref() {
            if let Ok(mut overlay) = srv.overlay_files.lock() {
                overlay.clear();
                for (k, v) in files {
                    if let Some(norm) = normalize_rel_key(&k) {
                        overlay.insert(norm, v.into_bytes());
                    }
                }
            }
        }
        Ok(())
    }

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

        let (port, preview_token) = self.ensure_listener(workspace_root).await?;

        let has_in_overlay = {
            let guard = self.inner.lock().await;
            let norm = normalize_rel_key(&check_rel.to_string_lossy());
            match (guard.as_ref(), norm) {
                (Some(srv), Some(k)) => srv
                    .overlay_files
                    .lock()
                    .map(|m| m.contains_key(&k))
                    .unwrap_or(false),
                _ => false,
            }
        };

        if !has_in_overlay {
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
        }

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
            preview_token,
        })
    }

    async fn ensure_listener(&self, workspace_root: &Path) -> StudioResult<(u16, String)> {
        let mut guard = self.inner.lock().await;
        if let Some(existing) = guard.as_ref() {
            let root_changed = existing
                .active_root
                .lock()
                .map(|mut r| {
                    if *r != workspace_root {
                        *r = workspace_root.to_path_buf();
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if root_changed {
                if let Ok(mut ov) = existing.overlay_files.lock() {
                    ov.clear();
                }
                if let Ok(mut hm) = existing.ext_img_handles.lock() {
                    hm.clear();
                }
            }
            return Ok((existing.port, existing.session_token.clone()));
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| StudioError::Process(format!("Yerel HTTP sunucusu başlatılamadı: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| StudioError::Process(format!("Port okunamadı: {e}")))?
            .port();
        let session_token = Uuid::new_v4().simple().to_string();
        let active_root = Arc::new(Mutex::new(workspace_root.to_path_buf()));
        let overlay_files = Arc::new(Mutex::new(HashMap::<String, Vec<u8>>::new()));
        let ext_img_handles = Arc::new(Mutex::new(HashMap::<String, PathBuf>::new()));

        let loop_root = active_root.clone();
        let loop_overlay = overlay_files.clone();
        let loop_handles = ext_img_handles.clone();
        let loop_token = session_token.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let root_ref = loop_root.clone();
                let overlay_ref = loop_overlay.clone();
                let handles_ref = loop_handles.clone();
                let tok_ref = loop_token.clone();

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
                            &[],
                        )
                        .await;
                        return;
                    }

                    let path_only = raw_target.split('?').next().unwrap_or("/");
                    let decoded = percent_decode_path(path_only);
                    let query_params = parse_query_params(raw_target);

                    // Route 1: Opaque registered host image handle /__blaze_ext_img/<id>
                    if let Some(handle_id) = decoded.strip_prefix(EXT_IMG_PREFIX) {
                        let looked_up = handles_ref
                            .lock()
                            .ok()
                            .and_then(|m| m.get(handle_id).cloned());
                        let Some(img_path) = looked_up else {
                            let _ = write_http_response(
                                &mut stream,
                                "404 Not Found",
                                "text/plain; charset=utf-8",
                                b"Not Found",
                                &[],
                            )
                            .await;
                            return;
                        };
                        if validate_external_image_path(&img_path).is_err() {
                            let _ = write_http_response(
                                &mut stream,
                                "403 Forbidden",
                                "text/plain; charset=utf-8",
                                b"Forbidden",
                                &[],
                            )
                            .await;
                            return;
                        }
                        let read_path = img_path.clone();
                        let read_res = tokio::task::spawn_blocking(move || {
                            read_regular_file_nofollow(&read_path, MAX_EXT_IMAGE_BYTES)
                        })
                        .await;
                        match read_res {
                            Ok(Ok(bytes)) => {
                                let mime = guess_mime(&img_path);
                                let body = if method == "HEAD" { &[][..] } else { &bytes[..] };
                                let _ = write_http_response(
                                    &mut stream,
                                    "200 OK",
                                    mime,
                                    body,
                                    &[
                                        ("Content-Security-Policy", "sandbox"),
                                        ("X-Content-Type-Options", "nosniff"),
                                    ],
                                )
                                .await;
                            }
                            _ => {
                                let _ = write_http_response(
                                    &mut stream,
                                    "404 Not Found",
                                    "text/plain; charset=utf-8",
                                    b"Not Found",
                                    &[],
                                )
                                .await;
                            }
                        }
                        return;
                    }

                    // Route 2: Workspace asset or overlay buffer
                    let rel_str = decoded.trim_start_matches('/');
                    let rel_str = if rel_str.is_empty() { "index.html" } else { rel_str };
                    let rel_path = Path::new(rel_str);
                    if has_blocked_web_segment(rel_path) {
                        let _ = write_http_response(
                            &mut stream,
                            "403 Forbidden",
                            "text/plain; charset=utf-8",
                            b"Forbidden",
                            &[],
                        )
                        .await;
                        return;
                    }

                    let root_dir = match root_ref.lock() {
                        Ok(g) => g.clone(),
                        Err(_) => return,
                    };

                    let overlay_snapshot = overlay_ref
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();

                    let norm_key = normalize_rel_key(rel_str);
                    let (file_path_for_mime, raw_bytes_opt) =
                        if let Some(ref k) = norm_key {
                            if let Some(ov_bytes) = overlay_snapshot.get(k) {
                                (PathBuf::from(k), Some(Ok(ov_bytes.clone())))
                            } else {
                                (PathBuf::new(), None)
                            }
                        } else {
                            (PathBuf::new(), None)
                        };

                    let (target_file, bytes_result) = if let Some(res) = raw_bytes_opt {
                        (file_path_for_mime, res)
                    } else {
                        let resolved = match resolve_workspace_path(&root_dir, rel_path) {
                            Ok(p) => p,
                            Err(_) => {
                                let _ = write_http_response(
                                    &mut stream,
                                    "403 Forbidden",
                                    "text/plain; charset=utf-8",
                                    b"Forbidden",
                                    &[],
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
                                        &[],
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
                                &[],
                            )
                            .await;
                            return;
                        }
                        let read_path = target_file.clone();
                        let read_res = tokio::task::spawn_blocking(move || {
                            read_regular_file_nofollow(&read_path, 16 * 1024 * 1024)
                        })
                        .await
                        .unwrap_or_else(|_| {
                            Err(std::io::Error::new(std::io::ErrorKind::Other, "join error"))
                        });
                        (target_file, read_res)
                    };

                    match bytes_result {
                        Ok(bytes) => {
                            let mime = guess_mime(&target_file);
                            let ext_lower = target_file
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            let is_preview_req = query_params.get("__blaze_preview").map(|v| v.as_str()) == Some("1")
                                && query_params.get("token").map(|v| v.as_str()) == Some(tok_ref.as_str());

                            if (ext_lower == "html" || ext_lower == "htm") && is_preview_req {
                                let html_str = String::from_utf8_lossy(&bytes);
                                let transformed = {
                                    let mut handles_guard = match handles_ref.lock() {
                                        Ok(g) => g,
                                        Err(_) => return,
                                    };
                                    transform_preview_html(
                                        &html_str,
                                        &tok_ref,
                                        &root_dir,
                                        &overlay_snapshot,
                                        &mut handles_guard,
                                    )
                                };
                                let t_bytes = transformed.into_bytes();
                                let body = if method == "HEAD" { &[][..] } else { &t_bytes[..] };
                                let _ = write_http_response(
                                    &mut stream,
                                    "200 OK",
                                    mime,
                                    body,
                                    &[("Referrer-Policy", "no-referrer")],
                                )
                                .await;
                            } else if ext_lower == "css" {
                                let css_str = String::from_utf8_lossy(&bytes);
                                let transformed = {
                                    let mut handles_guard = match handles_ref.lock() {
                                        Ok(g) => g,
                                        Err(_) => return,
                                    };
                                    transform_preview_css(
                                        &css_str,
                                        &root_dir,
                                        &overlay_snapshot,
                                        &mut handles_guard,
                                    )
                                };
                                let t_bytes = transformed.into_bytes();
                                let body = if method == "HEAD" { &[][..] } else { &t_bytes[..] };
                                let _ = write_http_response(
                                    &mut stream,
                                    "200 OK",
                                    mime,
                                    body,
                                    &[],
                                )
                                .await;
                            } else {
                                let body = if method == "HEAD" { &[][..] } else { &bytes[..] };
                                let _ = write_http_response(
                                    &mut stream,
                                    "200 OK",
                                    mime,
                                    body,
                                    &[],
                                )
                                .await;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                            let _ = write_http_response(
                                &mut stream,
                                "403 Forbidden",
                                "text/plain; charset=utf-8",
                                b"Forbidden",
                                &[],
                            )
                            .await;
                        }
                        Err(_) => {
                            let _ = write_http_response(
                                &mut stream,
                                "404 Not Found",
                                "text/plain; charset=utf-8",
                                b"Not Found",
                                &[],
                            )
                            .await;
                        }
                    }
                });
            }
        });

        *guard = Some(RunningServer {
            port,
            session_token: session_token.clone(),
            active_root,
            overlay_files,
            ext_img_handles,
        });
        Ok((port, session_token))
    }
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    extra_headers: &[(&str, &str)],
) -> std::io::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        header.push_str(k);
        header.push_str(": ");
        header.push_str(v);
        header.push_str("\r\n");
    }
    header.push_str("Connection: close\r\n\r\n");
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
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    async fn http_get(port: u16, target: &str) -> (String, String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect loopback");
        let req = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.expect("write req");
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).await.expect("read resp");
        let split = resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("http header separator");
        let header_str = String::from_utf8_lossy(&resp[..split]).into_owned();
        let status_line = header_str.lines().next().unwrap_or("").to_string();
        let body = resp[split + 4..].to_vec();
        (status_line, header_str, body)
    }

    #[tokio::test]
    async fn overlay_buffer_takes_precedence_over_disk_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(tmp.path().join("src")).expect("mkdir src");
        std::fs::write(tmp.path().join("src/index.html"), "<h1>Disk</h1>").expect("write disk");

        let server = LocalWebPreviewServer::default();
        let launched = server
            .serve_and_launch(tmp.path(), "src/index.html", false)
            .await
            .expect("launch");
        assert!(!launched.preview_token.is_empty());

        let mut buffers = HashMap::new();
        buffers.insert(
            "src/index.html".to_string(),
            "<h1>Overlay Live</h1>".to_string(),
        );
        server
            .sync_buffers(tmp.path(), buffers)
            .await
            .expect("sync buffers");

        let (status, _headers, body) = http_get(launched.port, "/src/index.html").await;
        assert!(status.starts_with("HTTP/1.1 200 OK"), "status={status}");
        assert_eq!(String::from_utf8_lossy(&body), "<h1>Overlay Live</h1>");
    }

    #[test]
    fn html_transform_tags_lines_without_corrupting_script_or_style() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let html = "<!DOCTYPE html>\n<html>\n<head>\n<style>.a > .b { color: red; }</style>\n</head>\n<body>\n<!-- <div class=\"commented\">ignored</div> -->\n<div class=\"container\">\n  <button class=\"btn\">Tikla</button>\n</div>\n<script>if (a < b && c > d) { console.log(\"<p>ok</p>\"); }</script>\n</body>\n</html>";
        let overlay = HashMap::new();
        let mut handles = HashMap::new();

        let out = transform_preview_html(html, "tok123", tmp.path(), &overlay, &mut handles);
        assert!(
            out.contains("<div data-blaze-line=\"8\" class=\"container\">"),
            "out={out}"
        );
        assert!(
            out.contains("<button data-blaze-line=\"9\" class=\"btn\">Tikla</button>"),
            "out={out}"
        );
        assert!(out.contains("<style>.a > .b { color: red; }</style>"));
        assert!(out.contains("if (a < b && c > d) { console.log(\"<p>ok</p>\"); }"));
        assert!(out.contains("<!-- <div class=\"commented\">ignored</div> -->"));
    }

    #[tokio::test]
    async fn html_and_css_workspace_first_image_rewrite_handles_turkish_and_spaces() {
        let ws = tempfile::tempdir().expect("ws");
        let ext = tempfile::tempdir().expect("ext");
        std::fs::create_dir_all(ws.path().join("src")).expect("mkdir src");
        std::fs::create_dir_all(ws.path().join("assets")).expect("mkdir assets");
        std::fs::create_dir_all(ws.path().join("styles")).expect("mkdir styles");
        let png_bytes = b"\x89PNG\r\n\x1a\nfake-png-data";
        std::fs::write(ws.path().join("assets/logo.png"), png_bytes).expect("write ws img");
        let ext_img = ext.path().join("Yapıştırılan resim.png");
        std::fs::write(&ext_img, png_bytes).expect("write ext img");

        let html = format!(
            "<!doctype html><html><head><link rel=\"stylesheet\" href=\"../styles/app.css\"></head><body><img src=\"/assets/logo.png\"><img src=\"{}\"></body></html>",
            ext_img.display()
        );
        let css = format!(
            ".hero {{ background-image: url(\"{}\"); }} .ws {{ background: url(\"/assets/logo.png\"); }}",
            ext_img.display()
        );
        std::fs::write(ws.path().join("src/index.html"), &html).expect("write html");
        std::fs::write(ws.path().join("styles/app.css"), &css).expect("write css");

        let server = LocalWebPreviewServer::default();
        let launched = server
            .serve_and_launch(ws.path(), "src/index.html", false)
            .await
            .expect("launch");

        let preview_target = format!(
            "/src/index.html?__blaze_preview=1&token={}",
            launched.preview_token
        );
        let (status, headers, body) = http_get(launched.port, &preview_target).await;
        assert!(status.starts_with("HTTP/1.1 200 OK"), "status={status}");
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("referrer-policy: no-referrer")
        );
        let body_str = String::from_utf8_lossy(&body);
        assert!(
            body_str.contains("src=\"/assets/logo.png\""),
            "workspace root-relative kept: {body_str}"
        );
        assert!(
            !body_str.contains(&ext_img.display().to_string()),
            "host path rewritten: {body_str}"
        );

        let marker = "/__blaze_ext_img/";
        let start = body_str.find(marker).expect("opaque handle in html");
        let rest = &body_str[start..];
        let end = rest.find('"').expect("closing quote");
        let opaque_url = &rest[..end];

        let (img_status, img_headers, img_body) = http_get(launched.port, opaque_url).await;
        assert!(
            img_status.starts_with("HTTP/1.1 200 OK"),
            "img_status={img_status}"
        );
        assert!(
            img_headers
                .to_ascii_lowercase()
                .contains("content-security-policy: sandbox")
        );
        assert!(
            img_headers
                .to_ascii_lowercase()
                .contains("x-content-type-options: nosniff")
        );
        assert_eq!(img_body, png_bytes);

        let (css_status, _css_headers, css_body) = http_get(launched.port, "/styles/app.css").await;
        assert!(css_status.starts_with("HTTP/1.1 200 OK"));
        let css_str = String::from_utf8_lossy(&css_body);
        assert!(
            css_str.contains("url(\"/assets/logo.png\")"),
            "ws css kept: {css_str}"
        );
        assert!(
            css_str.contains("/__blaze_ext_img/"),
            "ext css rewritten: {css_str}"
        );
    }

    #[tokio::test]
    async fn ext_img_rejects_unregistered_handles_symlinks_non_images_and_secret_dirs() {
        let ws = tempfile::tempdir().expect("ws");
        std::fs::create_dir_all(ws.path().join("src")).expect("mkdir src");
        std::fs::write(ws.path().join("src/index.html"), "<p>ok</p>").expect("write html");

        let server = LocalWebPreviewServer::default();
        let launched = server
            .serve_and_launch(ws.path(), "src/index.html", false)
            .await
            .expect("launch");

        let (status, _, _) = http_get(launched.port, "/__blaze_ext_img/deadbeef1234").await;
        assert!(
            status.starts_with("HTTP/1.1 404") || status.starts_with("HTTP/1.1 403"),
            "unknown handle must be rejected, got {status}"
        );

        let tmp = tempfile::tempdir().expect("tmp");
        let txt = tmp.path().join("notes.txt");
        std::fs::write(&txt, "secret").expect("write txt");
        assert!(validate_external_image_path(&txt).is_err());

        let ssh_dir = tmp.path().join(".ssh");
        std::fs::create_dir_all(&ssh_dir).expect("mkdir .ssh");
        let ssh_png = ssh_dir.join("key.png");
        std::fs::write(&ssh_png, b"png").expect("write ssh png");
        assert!(validate_external_image_path(&ssh_png).is_err());

        let real_png = tmp.path().join("real.png");
        std::fs::write(&real_png, b"png").expect("write real png");
        #[cfg(unix)]
        {
            let link_png = tmp.path().join("link.png");
            std::os::unix::fs::symlink(&real_png, &link_png).expect("symlink");
            assert!(validate_external_image_path(&link_png).is_err());
        }
    }

    #[tokio::test]
    async fn preview_html_injects_bridge_only_with_valid_token() {
        let ws = tempfile::tempdir().expect("ws");
        std::fs::create_dir_all(ws.path().join("src")).expect("mkdir src");
        std::fs::write(
            ws.path().join("src/index.html"),
            "<html><body><p>Hello</p></body></html>",
        )
        .expect("write html");

        let server = LocalWebPreviewServer::default();
        let launched = server
            .serve_and_launch(ws.path(), "src/index.html", false)
            .await
            .expect("launch");

        let (_s1, _h1, raw_body) = http_get(launched.port, "/src/index.html").await;
        assert!(!String::from_utf8_lossy(&raw_body).contains("blaze-live-console"));

        let (_s2, _h2, bad_tok_body) =
            http_get(launched.port, "/src/index.html?__blaze_preview=1&token=wrong").await;
        assert!(!String::from_utf8_lossy(&bad_tok_body).contains("blaze-live-console"));

        let good = format!(
            "/src/index.html?__blaze_preview=1&token={}",
            launched.preview_token
        );
        let (_s3, h3, good_body) = http_get(launched.port, &good).await;
        let good_str = String::from_utf8_lossy(&good_body);
        assert!(good_str.contains("blaze-live-console"));
        assert!(good_str.contains("blaze-inspect-select"));
        assert!(
            h3.to_ascii_lowercase()
                .contains("referrer-policy: no-referrer")
        );
    }

    #[test]
    fn html_bridge_injection_ignores_closing_body_literal_inside_script() {
        let tmp = tempfile::tempdir().expect("tmp");
        let html = "<html><body><script>var s = \"</body>\";</script><p>ok</p></body></html>";
        let overlay = HashMap::new();
        let mut handles = HashMap::new();
        let out = transform_preview_html(html, "tok1", tmp.path(), &overlay, &mut handles);
        assert!(
            out.contains("<script>var s = \"</body>\";</script>"),
            "script literal corrupted: {out}"
        );
        let script_end = out.find("</script>").expect("script end");
        let bridge_pos = out.find("data-blaze-bridge=\"1\"").expect("bridge injected");
        assert!(bridge_pos > script_end, "bridge must be injected after script, out={out}");
    }
}
