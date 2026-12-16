use crate::syntax::{SyntaxEngine, SyntaxLanguage, SyntaxSymbol};
use crate::{NodeLineMapping, VisualDocument, VisualNode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tree_sitter::{Node, Parser};
use universe_core::{StudioError, StudioResult};

const CUSTOM_START: &str = "// @blaze-user-code:start";
const CUSTOM_END: &str = "// @blaze-user-code:end";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AstSyncOutcome {
    pub updated_document: VisualDocument,
    pub extracted_custom_code: String,
    pub synced_count: usize,
    pub line_mappings: HashMap<String, NodeLineMapping>,
}

/// Extracts `@blaze-user-code:start ... @blaze-user-code:end` protected user blocks.
pub fn extract_protected_user_code(source: &str) -> String {
    let mut blocks = Vec::new();
    let mut rest = source;
    while let Some(start_idx) = rest.find(CUSTOM_START) {
        let after_start = &rest[start_idx..];
        let body_start = after_start.find('\n').map(|i| i + 1).unwrap_or(after_start.len());
        let after_header = &after_start[body_start..];
        if let Some(end_idx) = after_header.find(CUSTOM_END) {
            blocks.push(after_header[..end_idx].trim().to_string());
            rest = &after_header[end_idx + CUSTOM_END.len()..];
        } else {
            break;
        }
    }
    blocks.join("\n\n")
}

/// Synchronizes source code back into `VisualDocument` using Tree-sitter AST + `@node` metadata,
/// and computes accurate 1-based `NodeLineMapping`s for double-click code navigation.
pub fn sync_code_to_document(
    file_path: &str,
    source: &str,
    current_doc: &VisualDocument,
) -> StudioResult<AstSyncOutcome> {
    let extracted_custom_code = extract_protected_user_code(source);
    let mut updated = current_doc.clone();
    let mut synced_count = 0usize;
    let mut line_mappings: HashMap<String, NodeLineMapping> = HashMap::new();

    // Parse with Tree-sitter when the file language has a grammar
    let engine = SyntaxEngine::new();
    let mut fn_lines: HashMap<String, usize> = HashMap::new();
    let mut jsx_updates: HashMap<String, JsxPatch> = HashMap::new();

    if let Some(lang) = SyntaxLanguage::from_file_path(file_path) {
        let snap = engine.parse_document(file_path, lang, source)?;
        collect_fn_lines(&snap.symbols, &mut fn_lines);

        if matches!(lang, SyntaxLanguage::Tsx | SyntaxLanguage::JavaScript) {
            let mut parser = Parser::new();
            let ts_lang = match lang {
                SyntaxLanguage::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
                _ => tree_sitter_javascript::LANGUAGE.into(),
            };
            parser
                .set_language(&ts_lang)
                .map_err(|e| StudioError::Designer(format!("Tree-sitter grammar failed: {e}")))?;
            if let Some(tree) = parser.parse(source, None) {
                collect_jsx_patches(tree.root_node(), source.as_bytes(), &mut jsx_updates);
            }
        }
    }

    // Parse `@node` annotations line-by-line for deterministic geometry sync across all languages
    let mut node_comment_patches: HashMap<String, (usize, NodeCommentPatch)> = HashMap::new();
    for (idx, line) in source.lines().enumerate() {
        let line1 = idx + 1;
        if let Some(pos) = line.find("@node ") {
            let attrs = &line[pos + 6..];
            if let Some(id) = extract_attr_str(attrs, "id") {
                node_comment_patches.insert(
                    id,
                    (
                        line1,
                        NodeCommentPatch {
                            x: extract_attr_f32(attrs, "x"),
                            y: extract_attr_f32(attrs, "y"),
                            w: extract_attr_f32(attrs, "w"),
                            h: extract_attr_f32(attrs, "h"),
                            bg: extract_attr_str(attrs, "bg"),
                            radius: extract_attr_f32(attrs, "radius"),
                        },
                    ),
                );
            }
        }
    }

    for node in &mut updated.nodes {
        let mut changed = false;
        let mut decl_line: Option<usize> = None;

        if let Some((line1, patch)) = node_comment_patches.get(&node.id) {
            decl_line = Some(*line1);
            if let Some(x) = patch.x {
                node.x = x;
                changed = true;
            }
            if let Some(y) = patch.y {
                node.y = y;
                changed = true;
            }
            if let Some(w) = patch.w {
                node.width = w.max(24.0);
                changed = true;
            }
            if let Some(h) = patch.h {
                node.height = h.max(20.0);
                changed = true;
            }
            if let Some(ref bg) = patch.bg {
                node.properties.background = bg.clone();
                changed = true;
            }
            if let Some(r) = patch.radius {
                node.properties.border_radius = r;
                changed = true;
            }
        }

        if let Some(jsx) = jsx_updates.get(&node.id) {
            if decl_line.is_none() {
                decl_line = Some(jsx.line);
            }
            if let Some(ref txt) = jsx.text {
                node.text = txt.clone();
                changed = true;
            }
            if let Some(x) = jsx.left {
                node.x = x;
                changed = true;
            }
            if let Some(y) = jsx.top {
                node.y = y;
                changed = true;
            }
            if let Some(w) = jsx.width {
                node.width = w.max(24.0);
                changed = true;
            }
            if let Some(h) = jsx.height {
                node.height = h.max(20.0);
                changed = true;
            }
            if let Some(ref bg) = jsx.background {
                node.properties.background = bg.clone();
                changed = true;
            }
            if let Some(ref color) = jsx.color {
                node.properties.text_color = color.clone();
                changed = true;
            }
        }

        if changed {
            synced_count += 1;
        }

        let handler_line = node
            .events
            .click
            .as_ref()
            .or(node.events.change.as_ref())
            .and_then(|h| fn_lines.get(h).copied());

        if let Some(d_line) = decl_line.or(handler_line) {
            line_mappings.insert(
                node.id.clone(),
                NodeLineMapping {
                    node_id: node.id.clone(),
                    file_path: file_path.to_string(),
                    declaration_line: d_line,
                    handler_line,
                },
            );
        }
    }

    Ok(AstSyncOutcome {
        updated_document: updated,
        extracted_custom_code,
        synced_count,
        line_mappings,
    })
}

fn collect_fn_lines(symbols: &[SyntaxSymbol], out: &mut HashMap<String, usize>) {
    for sym in symbols {
        if sym.kind == "function" || sym.kind == "method" {
            out.entry(sym.name.clone()).or_insert(sym.start_line);
        }
        collect_fn_lines(&sym.children, out);
    }
}

struct NodeCommentPatch {
    x: Option<f32>,
    y: Option<f32>,
    w: Option<f32>,
    h: Option<f32>,
    bg: Option<String>,
    radius: Option<f32>,
}

#[derive(Default)]
struct JsxPatch {
    line: usize,
    text: Option<String>,
    left: Option<f32>,
    top: Option<f32>,
    width: Option<f32>,
    height: Option<f32>,
    background: Option<String>,
    color: Option<String>,
}

fn collect_jsx_patches(node: Node, src: &[u8], out: &mut HashMap<String, JsxPatch>) {
    if node.kind() == "jsx_element" || node.kind() == "jsx_self_closing_element" {
        let open = if node.kind() == "jsx_element" {
            node.child_by_field_name("open_tag")
        } else {
            Some(node)
        };
        if let Some(tag_node) = open {
            let mut id_val: Option<String> = None;
            let mut patch = JsxPatch {
                line: node.start_position().row + 1,
                ..Default::default()
            };
            let mut cur = tag_node.walk();
            for ch in tag_node.children(&mut cur) {
                if ch.kind() == "jsx_attribute" {
                    let text = ch.utf8_text(src).unwrap_or("");
                    if let Some(v) = extract_jsx_str_attr(text, "id")
                        .or_else(|| extract_jsx_str_attr(text, "data-testid"))
                        .or_else(|| extract_jsx_str_attr(text, "data-node-id"))
                    {
                        id_val = Some(v);
                    } else if text.trim_start().starts_with("style=") {
                        patch.left = extract_style_num(text, "left");
                        patch.top = extract_style_num(text, "top");
                        patch.width = extract_style_num(text, "width");
                        patch.height = extract_style_num(text, "height");
                        patch.background = extract_style_str(text, "background")
                            .or_else(|| extract_style_str(text, "backgroundColor"));
                        patch.color = extract_style_str(text, "color");
                    }
                }
            }
            if node.kind() == "jsx_element" {
                let mut text_parts = Vec::new();
                let mut ccur = node.walk();
                for ch in node.children(&mut ccur) {
                    if ch.kind() == "jsx_text" {
                        let t = ch.utf8_text(src).unwrap_or("").trim();
                        if !t.is_empty() {
                            text_parts.push(t.to_string());
                        }
                    }
                }
                if !text_parts.is_empty() {
                    patch.text = Some(text_parts.join(" "));
                }
            }
            if let Some(id) = id_val {
                out.insert(id, patch);
            }
        }
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_jsx_patches(ch, src, out);
    }
}

fn extract_attr_str(attrs: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = attrs.find(&needle)? + needle.len();
    let end = attrs[start..].find('"')?;
    Some(attrs[start..start + end].to_string())
}

fn extract_attr_f32(attrs: &str, key: &str) -> Option<f32> {
    let needle = format!("{key}=");
    let start = attrs.find(&needle)? + needle.len();
    let rest = &attrs[start..];
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    token.parse::<f32>().ok()
}

fn extract_jsx_str_attr(attr_text: &str, key: &str) -> Option<String> {
    let trimmed = attr_text.trim();
    let rest = trimmed.strip_prefix(&format!("{key}="))?;
    let rest = rest.trim();
    if rest.len() >= 2
        && ((rest.starts_with('"') && rest.ends_with('"'))
            || (rest.starts_with('\'') && rest.ends_with('\'')))
    {
        return Some(rest[1..rest.len() - 1].to_string());
    }
    None
}

fn extract_style_num(style_attr: &str, prop: &str) -> Option<f32> {
    let idx = style_attr.find(&format!("{prop}:"))?;
    let after = style_attr[idx + prop.len() + 1..].trim_start();
    let token: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    token.parse::<f32>().ok()
}

fn extract_style_str(style_attr: &str, prop: &str) -> Option<String> {
    let idx = style_attr.find(&format!("{prop}:"))?;
    let after = style_attr[idx + prop.len() + 1..].trim_start();
    let quote = after.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let inner = &after[1..];
    let end = inner.find(quote)?;
    Some(inner[..end].to_string())
}

/// Sanitizes a CSS color/value token so it cannot break out of a `style` property or inject `url(...)`.
pub(crate) fn sanitize_css_value(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.contains(';')
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains('<')
        || trimmed.contains('>')
        || trimmed.contains('"')
        || trimmed.contains('\'')
        || lower.contains("url(")
        || lower.contains("expression(")
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

/// Generates a real self-contained HTML5 DOM preview document for WebView `iframe srcDoc`.
/// Uses delegated DOM event listeners (never inline JS string interpolation) and posts
/// click/change events back to parent IDE via `window.parent.postMessage`.
pub fn render_web_dom_preview_html(doc: &VisualDocument) -> String {
    let mut body = String::new();
    for node in &doc.nodes {
        if !node.visible {
            continue;
        }
        let id = html_escape(&node.id);
        let text = html_escape(&node.text);
        let bg = html_escape(&sanitize_css_value(&node.properties.background, "#3B4252"));
        let fg = html_escape(&sanitize_css_value(&node.properties.text_color, "#FFFFFF"));
        let border = node
            .properties
            .border_color
            .as_deref()
            .map(|c| html_escape(&sanitize_css_value(c, "rgba(255,255,255,0.12)")))
            .unwrap_or_else(|| "rgba(255,255,255,0.12)".to_string());
        let style = format!(
            "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;background:{};color:{};border-radius:{}px;font-size:{}px;border:1px solid {};box-sizing:border-box;font-family:system-ui,sans-serif;{}",
            node.x,
            node.y,
            node.width,
            node.height,
            bg,
            fg,
            node.properties.border_radius,
            node.properties.font_size,
            border,
            if node.enabled { "" } else { "opacity:0.55;pointer-events:none;" }
        );
        let elem = match node.widget_type {
            crate::WidgetType::Button => format!(
                "<button type=\"button\" data-node-id=\"{id}\" data-evt=\"click\" style=\"{style};cursor:pointer;display:flex;align-items:center;justify-content:center;font-weight:600;\">{text}</button>"
            ),
            crate::WidgetType::TextInput => {
                let ph = html_escape(node.properties.placeholder.as_deref().unwrap_or(""));
                format!(
                    "<input data-node-id=\"{id}\" data-evt=\"change\" type=\"text\" value=\"{text}\" placeholder=\"{ph}\" style=\"{style};padding:0 10px;outline:none;\" />"
                )
            }
            crate::WidgetType::CheckBox => {
                let checked = if node.properties.checked.unwrap_or(false) { "checked" } else { "" };
                format!(
                    "<label data-node-id=\"{id}\" data-evt=\"change\" style=\"{style};display:flex;align-items:center;gap:8px;padding:0 8px;cursor:pointer;\"><input type=\"checkbox\" {checked} /><span>{text}</span></label>"
                )
            }
            crate::WidgetType::Slider => {
                let val = node.properties.slider_value.unwrap_or(50.0);
                format!(
                    "<div data-node-id=\"{id}\" data-evt=\"change\" style=\"{style};display:flex;align-items:center;padding:0 8px;\"><input type=\"range\" min=\"0\" max=\"100\" value=\"{val}\" style=\"width:100%;\" /></div>"
                )
            }
            _ => format!(
                "<div data-node-id=\"{id}\" style=\"{style};display:flex;align-items:center;padding:0 10px;\">{text}</div>"
            ),
        };
        body.push_str(&elem);
        body.push('\n');
    }

    let bg = html_escape(&sanitize_css_value(&doc.canvas_background, "#14161B"));
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"/><style>html,body{{margin:0;padding:0;background:{bg};width:100%;height:100%;overflow:hidden;position:relative;}}</style></head><body>{body}<script>document.addEventListener('click',function(e){{var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"click\"]'):null;if(el)window.parent.postMessage({{type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'click',value:null}},'*');}});document.addEventListener('input',function(e){{var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"change\"]'):null;if(el)window.parent.postMessage({{type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'change',value:e.target.value||null}},'*');}});document.addEventListener('change',function(e){{var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"change\"]'):null;if(el){{var v=e.target.type==='checkbox'?String(e.target.checked):(e.target.value||null);window.parent.postMessage({{type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'change',value:v}},'*');}}}});</script></body></html>"
    )
}

pub(crate) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Helper for tests / callers building a `VisualNode` quickly.
pub fn dummy_check_doc(nodes: Vec<VisualNode>) -> VisualDocument {
    VisualDocument {
        canvas_title: "Test".into(),
        canvas_width: 400,
        canvas_height: 400,
        canvas_background: "#14161B".into(),
        layout_mode: "absolute".into(),
        nodes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{VisualNodeEvents, VisualNodeProperties, WidgetType};

    fn sample_doc() -> VisualDocument {
        dummy_check_doc(vec![VisualNode {
            id: "login_button".into(),
            widget_type: WidgetType::Button,
            text: "Giriş".into(),
            x: 40.0,
            y: 200.0,
            width: 160.0,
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
                align: None,
                border_color: None,
            },
            events: VisualNodeEvents {
                click: Some("handleLogin".into()),
                change: None,
            },
            motion: None,
            children: vec![],
        }])
    }

    #[test]
    fn syncs_tsx_jsx_attributes_text_and_handler_lines_via_tree_sitter() {
        let tsx = r#"
// @blaze-user-code:start
const kept = 123;
// @blaze-user-code:end
export default function App() {
  function handleLogin() {
    console.log("clicked");
  }
  return (
    <button id="login_button" style={{ left: 96, top: 240, width: 180, height: 48, background: '#2B5B84' }} onClick={handleLogin}>
      Oturum Aç Şimdi
    </button>
  );
}
"#;
        let outcome = sync_code_to_document("src/App.tsx", tsx, &sample_doc()).unwrap();
        assert_eq!(outcome.extracted_custom_code, "const kept = 123;");
        assert_eq!(outcome.synced_count, 1);
        let n = &outcome.updated_document.nodes[0];
        assert_eq!(n.text, "Oturum Aç Şimdi");
        assert_eq!(n.x, 96.0);
        assert_eq!(n.y, 240.0);
        assert_eq!(n.width, 180.0);
        assert_eq!(n.properties.background, "#2B5B84");
        let map = outcome.line_mappings.get("login_button").unwrap();
        assert_eq!(map.declaration_line, 10);
        assert_eq!(map.handler_line, Some(6));
    }

    #[test]
    fn renders_escaped_dom_preview_html() {
        let html = render_web_dom_preview_html(&sample_doc());
        assert!(html.contains("data-node-id=\"login_button\""));
        assert!(!html.contains("onclick=\"emitEvt("), "must not interpolate inline JS");
        assert!(html.contains("addEventListener('click'"));
    }
}
