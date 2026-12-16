use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use tree_sitter::{InputEdit, Language, Node, Parser, Point, Tree};
use universe_core::{StudioError, StudioResult};

const MAX_CACHED_TREES: usize = 64;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SyntaxLanguage {
    Rust,
    TypeScript,
    Tsx,
    JavaScript,
}

impl SyntaxLanguage {
    pub fn from_file_path(path: &str) -> Option<Self> {
        let lower = path.to_lowercase();
        if lower.ends_with(".rs") {
            Some(Self::Rust)
        } else if lower.ends_with(".tsx") {
            Some(Self::Tsx)
        } else if lower.ends_with(".ts") {
            Some(Self::TypeScript)
        } else if lower.ends_with(".js") || lower.ends_with(".jsx") {
            Some(Self::JavaScript)
        } else {
            None
        }
    }

    fn ts_language(self) -> Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxSymbol {
    pub name: String,
    pub kind: String,
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
    #[serde(default)]
    pub children: Vec<SyntaxSymbol>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AstNodeInfo {
    pub kind: String,
    pub is_named: bool,
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub parent_kind: Option<String>,
    pub text_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JsxUiCandidate {
    pub tag: String,
    pub id_attr: Option<String>,
    pub line: usize,
    pub end_line: usize,
    pub props: Vec<String>,
    #[serde(default)]
    pub children: Vec<JsxUiCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxParseSnapshot {
    pub language: SyntaxLanguage,
    pub incremental: bool,
    pub has_errors: bool,
    pub error_count: usize,
    pub symbols: Vec<SyntaxSymbol>,
    pub ui_candidates: Vec<JsxUiCandidate>,
}

struct CachedDoc {
    language: SyntaxLanguage,
    source: String,
    tree: Tree,
    tick: u64,
}

/// Stateful incremental Tree-sitter syntax engine.
#[derive(Default)]
pub struct SyntaxEngine {
    docs: Mutex<HashMap<String, CachedDoc>>,
    tick_counter: Mutex<u64>,
}

impl SyntaxEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_tick(&self) -> u64 {
        let mut g = self.tick_counter.lock().unwrap_or_else(|p| p.into_inner());
        *g += 1;
        *g
    }

    /// Parses `source` for `doc_key`. Reuses and incrementally edits the cached `Tree`
    /// whenever the same document & language was previously parsed.
    pub fn parse_document(
        &self,
        doc_key: &str,
        language: SyntaxLanguage,
        source: &str,
    ) -> StudioResult<SyntaxParseSnapshot> {
        let mut parser = Parser::new();
        parser
            .set_language(&language.ts_language())
            .map_err(|e| StudioError::Designer(format!("Tree-sitter grammar load failed: {e}")))?;

        let tick = self.next_tick();
        let mut guard = self.docs.lock().unwrap_or_else(|p| p.into_inner());

        let (tree, incremental) = if let Some(prev) = guard.get_mut(doc_key)
            && prev.language == language
        {
            if prev.source == source {
                prev.tick = tick;
                return Ok(build_snapshot(language, true, &prev.tree, source));
            }
            let edit = compute_input_edit(&prev.source, source);
            prev.tree.edit(&edit);
            let new_tree = parser
                .parse(source, Some(&prev.tree))
                .ok_or_else(|| StudioError::Designer("Tree-sitter incremental parse returned None".into()))?;
            (new_tree, true)
        } else {
            let new_tree = parser
                .parse(source, None)
                .ok_or_else(|| StudioError::Designer("Tree-sitter parse returned None".into()))?;
            (new_tree, false)
        };

        if guard.len() >= MAX_CACHED_TREES && !guard.contains_key(doc_key) {
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, d)| d.tick)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }

        let snap = build_snapshot(language, incremental, &tree, source);
        guard.insert(
            doc_key.to_string(),
            CachedDoc {
                language,
                source: source.to_string(),
                tree,
                tick,
            },
        );
        Ok(snap)
    }

    pub fn clear_document(&self, doc_key: &str) {
        self.docs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(doc_key);
    }

    pub fn node_at(&self, doc_key: &str, line1: usize, col1: usize) -> Option<AstNodeInfo> {
        let guard = self.docs.lock().unwrap_or_else(|p| p.into_inner());
        let doc = guard.get(doc_key)?;
        let pt = Point::new(line1.saturating_sub(1), col1.saturating_sub(1));
        let node = doc
            .tree
            .root_node()
            .descendant_for_point_range(pt, pt)?;
        let raw_text = node.utf8_text(doc.source.as_bytes()).unwrap_or("");
        let preview: String = raw_text.chars().take(80).collect();
        Some(AstNodeInfo {
            kind: node.kind().to_string(),
            is_named: node.is_named(),
            start_line: node.start_position().row + 1,
            start_column: node.start_position().column + 1,
            end_line: node.end_position().row + 1,
            end_column: node.end_position().column + 1,
            parent_kind: node.parent().map(|p| p.kind().to_string()),
            text_preview: preview,
        })
    }

    pub fn enclosing_symbols(&self, doc_key: &str, line1: usize, col1: usize) -> Vec<SyntaxSymbol> {
        let guard = self.docs.lock().unwrap_or_else(|p| p.into_inner());
        let Some(doc) = guard.get(doc_key) else {
            return Vec::new();
        };
        let symbols = extract_symbols(doc.language, doc.tree.root_node(), doc.source.as_bytes());
        let mut chain = Vec::new();
        find_enclosing_chain(&symbols, line1, col1, &mut chain);
        chain
    }
}

fn find_enclosing_chain(
    symbols: &[SyntaxSymbol],
    line1: usize,
    col1: usize,
    out: &mut Vec<SyntaxSymbol>,
) {
    for sym in symbols {
        let after_start =
            line1 > sym.start_line || (line1 == sym.start_line && col1 >= sym.start_column);
        let before_end = line1 < sym.end_line || (line1 == sym.end_line && col1 <= sym.end_column);
        if after_start && before_end {
            out.push(sym.clone());
            find_enclosing_chain(&sym.children, line1, col1, out);
            return;
        }
    }
}

/// Computes a single minimal `InputEdit` transforming `old` into `new` for Tree-sitter incremental parsing.
pub fn compute_input_edit(old: &str, new: &str) -> InputEdit {
    let old_bytes = old.as_bytes();
    let new_bytes = new.as_bytes();

    let mut prefix = 0usize;
    let min_len = old_bytes.len().min(new_bytes.len());
    while prefix < min_len && old_bytes[prefix] == new_bytes[prefix] {
        prefix += 1;
    }
    // Snap back to UTF-8 char boundary
    while prefix > 0 && !old.is_char_boundary(prefix) {
        prefix -= 1;
    }

    let mut old_end = old_bytes.len();
    let mut new_end = new_bytes.len();
    while old_end > prefix && new_end > prefix && old_bytes[old_end - 1] == new_bytes[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    while old_end < old_bytes.len() && !old.is_char_boundary(old_end) {
        old_end += 1;
    }
    while new_end < new_bytes.len() && !new.is_char_boundary(new_end) {
        new_end += 1;
    }

    InputEdit {
        start_byte: prefix,
        old_end_byte: old_end,
        new_end_byte: new_end,
        start_position: byte_to_point(old, prefix),
        old_end_position: byte_to_point(old, old_end),
        new_end_position: byte_to_point(new, new_end),
    }
}

fn byte_to_point(src: &str, byte_idx: usize) -> Point {
    let slice = &src[..byte_idx.min(src.len())];
    let row = slice.bytes().filter(|&b| b == b'\n').count();
    let col = match slice.rfind('\n') {
        Some(nl) => slice.len() - nl - 1,
        None => slice.len(),
    };
    Point::new(row, col)
}

fn build_snapshot(
    language: SyntaxLanguage,
    incremental: bool,
    tree: &Tree,
    source: &str,
) -> SyntaxParseSnapshot {
    let root = tree.root_node();
    let error_count = count_errors(root);
    let symbols = extract_symbols(language, root, source.as_bytes());
    let ui_candidates = if matches!(language, SyntaxLanguage::Tsx | SyntaxLanguage::JavaScript) {
        extract_jsx_candidates(root, source.as_bytes())
    } else {
        Vec::new()
    };
    SyntaxParseSnapshot {
        language,
        incremental,
        has_errors: error_count > 0 || root.has_error(),
        error_count,
        symbols,
        ui_candidates,
    }
}

fn count_errors(node: Node) -> usize {
    let mut count = usize::from(node.is_error() || node.is_missing());
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.has_error() || child.is_error() || child.is_missing() {
            count += count_errors(child);
        }
    }
    count
}

fn extract_symbols(lang: SyntaxLanguage, root: Node, src: &[u8]) -> Vec<SyntaxSymbol> {
    let mut out = Vec::new();
    match lang {
        SyntaxLanguage::Rust => collect_rust_symbols(root, src, &mut out),
        SyntaxLanguage::TypeScript | SyntaxLanguage::Tsx | SyntaxLanguage::JavaScript => {
            collect_ts_symbols(root, src, &mut out)
        }
    }
    out
}

fn node_text(node: Node, src: &[u8]) -> String {
    node.utf8_text(src).unwrap_or("").trim().to_string()
}

fn sym_from_node(name: String, kind: &str, node: Node, children: Vec<SyntaxSymbol>) -> SyntaxSymbol {
    SyntaxSymbol {
        name,
        kind: kind.to_string(),
        start_line: node.start_position().row + 1,
        start_column: node.start_position().column + 1,
        end_line: node.end_position().row + 1,
        end_column: node.end_position().column + 1,
        children,
    }
}

fn collect_rust_symbols(node: Node, src: &[u8], out: &mut Vec<SyntaxSymbol>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "function_item" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    out.push(sym_from_node(node_text(name_n, src), "function", child, vec![]));
                }
            }
            "struct_item" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    out.push(sym_from_node(node_text(name_n, src), "struct", child, vec![]));
                }
            }
            "enum_item" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    out.push(sym_from_node(node_text(name_n, src), "enum", child, vec![]));
                }
            }
            "trait_item" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    let mut methods = Vec::new();
                    if let Some(body) = child.child_by_field_name("body") {
                        collect_rust_symbols(body, src, &mut methods);
                    }
                    out.push(sym_from_node(node_text(name_n, src), "trait", child, methods));
                }
            }
            "impl_item" => {
                let ty = child
                    .child_by_field_name("type")
                    .map(|n| node_text(n, src))
                    .unwrap_or_else(|| "<impl>".to_string());
                let mut methods = Vec::new();
                if let Some(body) = child.child_by_field_name("body") {
                    collect_rust_symbols(body, src, &mut methods);
                }
                out.push(sym_from_node(format!("impl {ty}"), "impl", child, methods));
            }
            "mod_item" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    let mut nested = Vec::new();
                    if let Some(body) = child.child_by_field_name("body") {
                        collect_rust_symbols(body, src, &mut nested);
                    }
                    out.push(sym_from_node(node_text(name_n, src), "module", child, nested));
                }
            }
            "type_item" | "const_item" | "static_item" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    let kind = child.kind().trim_end_matches("_item");
                    out.push(sym_from_node(node_text(name_n, src), kind, child, vec![]));
                }
            }
            _ => {}
        }
    }
}

fn collect_ts_symbols(node: Node, src: &[u8], out: &mut Vec<SyntaxSymbol>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "export_statement" => {
                collect_ts_symbols(child, src, out);
            }
            "function_declaration" | "generator_function_declaration" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    let mut nested = Vec::new();
                    if let Some(body) = child.child_by_field_name("body") {
                        collect_ts_symbols(body, src, &mut nested);
                    }
                    out.push(sym_from_node(node_text(name_n, src), "function", child, nested));
                }
            }
            "class_declaration" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    let mut methods = Vec::new();
                    if let Some(body) = child.child_by_field_name("body") {
                        collect_ts_class_members(body, src, &mut methods);
                    }
                    out.push(sym_from_node(node_text(name_n, src), "class", child, methods));
                }
            }
            "interface_declaration" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    out.push(sym_from_node(node_text(name_n, src), "interface", child, vec![]));
                }
            }
            "type_alias_declaration" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    out.push(sym_from_node(node_text(name_n, src), "type", child, vec![]));
                }
            }
            "enum_declaration" => {
                if let Some(name_n) = child.child_by_field_name("name") {
                    out.push(sym_from_node(node_text(name_n, src), "enum", child, vec![]));
                }
            }
            "lexical_declaration" | "variable_declaration" => {
                let mut decl_cur = child.walk();
                for decl in child.children(&mut decl_cur) {
                    if decl.kind() == "variable_declarator"
                        && let Some(name_n) = decl.child_by_field_name("name")
                        && let Some(val_n) = decl.child_by_field_name("value")
                    {
                        if matches!(
                            val_n.kind(),
                            "arrow_function" | "function_expression" | "class"
                        ) {
                            out.push(sym_from_node(node_text(name_n, src), "function", decl, vec![]));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_ts_class_members(body: Node, src: &[u8], out: &mut Vec<SyntaxSymbol>) {
    let mut cursor = body.walk();
    for child in body.children(&mut cursor) {
        if child.kind() == "method_definition"
            && let Some(name_n) = child.child_by_field_name("name")
        {
            out.push(sym_from_node(node_text(name_n, src), "method", child, vec![]));
        }
    }
}

/// Extracts JSX element hierarchy from TSX/JSX ASTs for Visual Designer schema synchronization.
fn extract_jsx_candidates(node: Node, src: &[u8]) -> Vec<JsxUiCandidate> {
    let mut out = Vec::new();
    collect_jsx_recursive(node, src, &mut out);
    out
}

fn collect_jsx_recursive(node: Node, src: &[u8], out: &mut Vec<JsxUiCandidate>) {
    match node.kind() {
        "jsx_self_closing_element" => {
            if let Some(cand) = build_jsx_candidate(node, node, src, Vec::new()) {
                out.push(cand);
                return;
            }
        }
        "jsx_element" => {
            if let Some(open) = node.child_by_field_name("open_tag") {
                let mut children = Vec::new();
                let mut cur = node.walk();
                for ch in node.children(&mut cur) {
                    if ch.id() != open.id() {
                        collect_jsx_recursive(ch, src, &mut children);
                    }
                }
                if let Some(cand) = build_jsx_candidate(open, node, src, children) {
                    out.push(cand);
                    return;
                }
            }
        }
        _ => {}
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_jsx_recursive(ch, src, out);
    }
}

fn build_jsx_candidate(
    tag_node: Node,
    span_node: Node,
    src: &[u8],
    children: Vec<JsxUiCandidate>,
) -> Option<JsxUiCandidate> {
    let name_n = tag_node.child_by_field_name("name")?;
    let tag = node_text(name_n, src);
    let mut id_attr = None;
    let mut props = Vec::new();

    let mut cur = tag_node.walk();
    for ch in tag_node.children(&mut cur) {
        if ch.kind() == "jsx_attribute" {
            let mut attr_cur = ch.walk();
            let mut attr_name = None;
            let mut attr_val = None;
            for part in ch.children(&mut attr_cur) {
                if part.kind() == "property_identifier" || part.kind() == "identifier" {
                    attr_name = Some(node_text(part, src));
                } else if part.kind() == "string" {
                    let raw = node_text(part, src);
                    attr_val = Some(raw.trim_matches(&['"', '\''][..]).to_string());
                }
            }
            if let Some(an) = attr_name {
                if (an == "id" || an == "data-testid") && id_attr.is_none() {
                    id_attr = attr_val;
                }
                props.push(an);
            }
        }
    }

    Some(JsxUiCandidate {
        tag,
        id_attr,
        line: span_node.start_position().row + 1,
        end_line: span_node.end_position().row + 1,
        props,
        children,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_rust_parse_extracts_symbols_and_detects_syntax_errors() {
        let engine = SyntaxEngine::new();
        let src1 = r#"
pub struct UserCard {
    name: String,
}

impl UserCard {
    pub fn render(&self) -> usize {
        self.name.len()
    }
}
"#;
        let s1 = engine
            .parse_document("src/lib.rs", SyntaxLanguage::Rust, src1)
            .unwrap();
        assert!(!s1.incremental);
        assert!(!s1.has_errors);
        assert_eq!(s1.symbols.len(), 2);
        assert_eq!(s1.symbols[0].name, "UserCard");
        assert_eq!(s1.symbols[0].kind, "struct");
        assert_eq!(s1.symbols[1].name, "impl UserCard");
        assert_eq!(s1.symbols[1].children[0].name, "render");

        // Incremental edit inside render()
        let src2 = src1.replace("self.name.len()", "self.name.len() + 1");
        let s2 = engine
            .parse_document("src/lib.rs", SyntaxLanguage::Rust, &src2)
            .unwrap();
        assert!(s2.incremental);
        assert!(!s2.has_errors);

        // Enclosing symbol breadcrumb at `render` body (line 8)
        let chain = engine.enclosing_symbols("src/lib.rs", 8, 10);
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].name, "impl UserCard");
        assert_eq!(chain[1].name, "render");

        let node = engine.node_at("src/lib.rs", 8, 10).unwrap();
        assert!(!node.kind.is_empty());

        // Broken syntax detected
        let broken = "pub fn broken( { }";
        let s3 = engine
            .parse_document("src/lib.rs", SyntaxLanguage::Rust, broken)
            .unwrap();
        assert!(s3.has_errors && s3.error_count > 0);
    }

    #[test]
    fn tsx_parse_extracts_components_classes_and_jsx_ui_candidates() {
        let engine = SyntaxEngine::new();
        let tsx = r#"
export interface Props { title: string }

export class Controller {
  handleClick() {}
}

export const LoginForm = (p: Props) => {
  return (
    <div id="login_card" className="card">
      <button id="login_btn" onClick={() => {}}>Sign In</button>
    </div>
  );
};
"#;
        let snap = engine
            .parse_document("src/Login.tsx", SyntaxLanguage::Tsx, tsx)
            .unwrap();
        assert!(!snap.has_errors);
        assert!(snap.symbols.iter().any(|s| s.name == "Props" && s.kind == "interface"));
        assert!(
            snap.symbols
                .iter()
                .any(|s| s.name == "Controller" && s.children.iter().any(|m| m.name == "handleClick"))
        );
        assert!(snap.symbols.iter().any(|s| s.name == "LoginForm" && s.kind == "function"));
        assert_eq!(snap.ui_candidates.len(), 1);
        assert_eq!(snap.ui_candidates[0].tag, "div");
        assert_eq!(snap.ui_candidates[0].id_attr.as_deref(), Some("login_card"));
        assert_eq!(snap.ui_candidates[0].children[0].tag, "button");
        assert_eq!(
            snap.ui_candidates[0].children[0].id_attr.as_deref(),
            Some("login_btn")
        );
    }
}
