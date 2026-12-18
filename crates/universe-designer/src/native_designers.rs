use crate::sync::{html_escape, render_web_dom_preview_html, sanitize_css_value};
use crate::{VisualDocument, WidgetType};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PreviewFramework {
    Web,
    RustGtk4,
    QtQml,
}

impl PreviewFramework {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "rust-gtk4" | "gtk4" => Self::RustGtk4,
            "qt-qml" | "qt6-qml" | "qml" => Self::QtQml,
            _ => Self::Web,
        }
    }
}

pub fn render_framework_preview_html(doc: &VisualDocument, framework: PreviewFramework) -> String {
    match framework {
        PreviewFramework::Web => render_web_dom_preview_html(doc),
        PreviewFramework::RustGtk4 => render_native_chrome_preview(doc, true),
        PreviewFramework::QtQml => render_native_chrome_preview(doc, false),
    }
}

fn render_native_chrome_preview(doc: &VisualDocument, is_gtk4: bool) -> String {
    let mut body = String::new();
    let header_h: f32 = 38.0;
    let chrome_label = if is_gtk4 { "GTK4 · Libadwaita" } else { "Qt 6 · Quick Controls" };
    let header_bg = if is_gtk4 { "#242424" } else { "#1E222A" };
    let canvas_bg = html_escape(&sanitize_css_value(&doc.canvas_background, "#1E1E1E"));
    let title = html_escape(&doc.canvas_title);

    for node in &doc.nodes {
        let id = html_escape(&node.id);
        let text = html_escape(&node.text);
        let bg = html_escape(&sanitize_css_value(&node.properties.background, "#3584E4"));
        let color = html_escape(&sanitize_css_value(&node.properties.text_color, "#FFFFFF"));
        let radius = if is_gtk4 {
            node.properties.border_radius.max(6.0)
        } else {
            node.properties.border_radius.max(4.0)
        };
        let font_size = if node.properties.font_size > 0.0 {
            node.properties.font_size
        } else {
            13.0
        };
        let base_style = format!(
            "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;\
            background:{};color:{};border-radius:{}px;font-size:{}px;\
            box-sizing:border-box;font-family:Inter,Cantarell,sans-serif;",
            node.x,
            node.y + header_h,
            node.width,
            node.height,
            bg,
            color,
            radius,
            font_size
        );

        let elem = match node.widget_type {
            WidgetType::Button => format!(
                "<button type=\"button\" data-node-id=\"{id}\" data-evt=\"click\" \
                style=\"{base_style}border:1px solid rgba(255,255,255,0.14);font-weight:600;cursor:pointer;\
                box-shadow:0 1px 2px rgba(0,0,0,0.35);\">{text}</button>"
            ),
            WidgetType::TextInput => {
                let placeholder = html_escape(node.properties.placeholder.as_deref().unwrap_or(""));
                format!(
                    "<input type=\"text\" data-node-id=\"{id}\" data-evt=\"change\" value=\"{text}\" placeholder=\"{placeholder}\" \
                    style=\"{base_style}border:1px solid rgba(255,255,255,0.18);padding:0 10px;\" />"
                )
            }
            WidgetType::CheckBox => {
                let checked = if node.properties.checked.unwrap_or(false) { "checked" } else { "" };
                format!(
                    "<label data-node-id=\"{id}\" data-evt=\"change\" style=\"{base_style}display:flex;align-items:center;gap:8px;padding:0 8px;cursor:pointer;\">\
                    <input type=\"checkbox\" {checked} /><span>{text}</span></label>"
                )
            }
            WidgetType::Slider => {
                let val = node.properties.slider_value.unwrap_or(50.0);
                format!(
                    "<div data-node-id=\"{id}\" data-evt=\"change\" style=\"{base_style}display:flex;align-items:center;padding:0 8px;\">\
                    <input type=\"range\" min=\"0\" max=\"100\" value=\"{val}\" style=\"width:100%;accent-color:#3584E4;\" /></div>"
                )
            }
            WidgetType::Heading | WidgetType::Label => format!(
                "<div data-node-id=\"{id}\" style=\"{base_style}display:flex;align-items:center;padding:0 6px;font-weight:600;\">{text}</div>"
            ),
            _ => format!(
                "<div data-node-id=\"{id}\" style=\"{base_style}display:flex;align-items:center;padding:0 10px;border:1px solid rgba(255,255,255,0.1);\">{text}</div>"
            ),
        };
        body.push_str(&elem);
        body.push('\n');
    }

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"/><style>\
        html,body{{margin:0;padding:0;background:{canvas_bg};width:100%;height:100%;overflow:hidden;position:relative;color:#ECEFF4;font-family:Inter,Cantarell,sans-serif;}}\
        .native-hdr{{height:{header_h}px;background:{header_bg};border-bottom:1px solid rgba(255,255,255,0.1);display:flex;align-items:center;justify-content:space-between;padding:0 12px;font-size:12px;box-sizing:border-box;}}\
        .native-pill{{font-size:10px;padding:2px 6px;border-radius:4px;background:rgba(53,132,228,0.2);color:#99C1F1;border:1px solid rgba(53,132,228,0.35);}}\
        </style></head><body>\
        <div class=\"native-hdr\"><span>{title}</span><span class=\"native-pill\">{chrome_label}</span></div>\
        {body}\
        <script>document.addEventListener('click',function(e){{var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"click\"]'):null;if(el)window.parent.postMessage({{type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'click',value:null}},'*');}});document.addEventListener('input',function(e){{var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"change\"]'):null;if(el)window.parent.postMessage({{type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'change',value:e.target.value||null}},'*');}});document.addEventListener('change',function(e){{var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"change\"]'):null;if(el){{var v=e.target.type==='checkbox'?String(e.target.checked):(e.target.value||null);window.parent.postMessage({{type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'change',value:v}},'*');}}}});</script>\
        </body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::dummy_check_doc;
    use crate::{VisualNode, VisualNodeEvents, VisualNodeProperties};

    fn sample_doc() -> VisualDocument {
        dummy_check_doc(vec![VisualNode {
            id: "gtk_btn".into(),
            widget_type: WidgetType::Button,
            text: "Kaydet".into(),
            x: 24.0,
            y: 48.0,
            width: 140.0,
            height: 36.0,
            properties: VisualNodeProperties {
                background: "#3584E4".into(),
                text_color: "#FFFFFF".into(),
                border_radius: 6.0,
                border_color: None,
                placeholder: None,
                font_size: 13.0,
                align: None,
                options: None,
                checked: None,
                slider_value: None,
            },
            events: VisualNodeEvents::default(),
            visible: true,
            children: Vec::new(),
            motion: None,
            enabled: true,
        }])
    }

    #[test]
    fn renders_gtk4_and_qt_qml_live_previews() {
        let doc = sample_doc();
        let gtk_html = render_framework_preview_html(&doc, PreviewFramework::RustGtk4);
        assert!(gtk_html.contains("GTK4 · Libadwaita"));
        assert!(gtk_html.contains("data-node-id=\"gtk_btn\""));

        let qml_html = render_framework_preview_html(&doc, PreviewFramework::QtQml);
        assert!(qml_html.contains("Qt 6 · Quick Controls"));
        assert!(qml_html.contains("data-node-id=\"gtk_btn\""));
    }

    #[test]
    fn preview_inline_scripts_are_identical_and_match_tauri_csp_sha256() {
        const EXPECTED_SCRIPT: &str = "document.addEventListener('click',function(e){var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"click\"]'):null;if(el)window.parent.postMessage({type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'click',value:null},'*');});document.addEventListener('input',function(e){var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"change\"]'):null;if(el)window.parent.postMessage({type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'change',value:e.target.value||null},'*');});document.addEventListener('change',function(e){var el=e.target&&e.target.closest?e.target.closest('[data-node-id][data-evt=\"change\"]'):null;if(el){var v=e.target.type==='checkbox'?String(e.target.checked):(e.target.value||null);window.parent.postMessage({type:'blaze-preview-event',nodeId:el.dataset.nodeId,eventName:'change',value:v},'*');}});";
        let doc = sample_doc();
        let web_html = crate::sync::render_web_dom_preview_html(&doc);
        let native_html = render_framework_preview_html(&doc, PreviewFramework::RustGtk4);
        let extract = |html: &str| -> String {
            let start = html.find("<script>").expect("missing <script>") + "<script>".len();
            let end = html[start..].find("</script>").expect("missing </script>") + start;
            html[start..end].to_string()
        };
        let web_js = extract(&web_html);
        let native_js = extract(&native_html);
        assert_eq!(web_js, EXPECTED_SCRIPT, "sync.rs preview script changed; update CSP SHA-256");
        assert_eq!(native_js, EXPECTED_SCRIPT, "native_designers.rs preview script changed; update CSP SHA-256");
        let conf_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/tauri.conf.json");
        let conf = std::fs::read_to_string(&conf_path).expect("read tauri.conf.json");
        assert!(
            conf.contains("'sha256-utNTgMug1USbbk0KFPtrn96tyroo7nsxgt3vJP+QoWY='"),
            "tauri.conf.json missing pinned preview script SHA-256 CSP hash"
        );
    }
}
