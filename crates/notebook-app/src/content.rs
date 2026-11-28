//! Page content: sanitising + analysis of ProseMirror (TipTap) JSON.
//!
//! **Security boundary.** Content arrives from the UI (pasted HTML already
//! went through DOMPurify + the editor schema) and from `.note` files (which
//! may be hostile). Every save *and* every load passes through [`sanitize`]:
//! only allow-listed node types, marks and attributes survive, each attribute
//! is type- and range-checked, and link targets are limited to safe schemes.
//! The UI therefore never receives anything it could execute.
//!
//! The same pass derives the search text, tag items and image references.

use crate::ports::{BlobHash, ContentIndex, TagItem};
use serde_json::{json, Map, Value};

/// Hard cap on stored search text per container (DoS guard for huge pastes).
pub const MAX_PLAIN_TEXT_BYTES: usize = 1024 * 1024;
/// Hard cap on a container's JSON (40 MiB) — far beyond any real page.
pub const MAX_CONTENT_BYTES: usize = 40 * 1024 * 1024;
const MAX_DEPTH: usize = 40;

/// Built-in tags; custom tags use any id matching `[a-z0-9-]{1,40}`.
pub const BUILTIN_TAGS: &[(&str, &str, &str, &str)] = &[
    ("todo", "To Do", "☐", "#3B3FB6"),
    ("important", "Important", "★", "#D97706"),
    ("question", "Question", "?", "#7C3AED"),
    ("idea", "Idea", "💡", "#CA8A04"),
    ("remember", "Remember for later", "🔖", "#059669"),
    ("critical", "Critical", "!", "#DC2626"),
];

pub const FONT_FAMILIES: &[&str] = &[
    "Calibri",
    "Segoe UI",
    "Arial",
    "Georgia",
    "Times New Roman",
    "Verdana",
    "Consolas",
    "Courier New",
    "Cambria",
    "Comic Sans MS",
];

const BLOCK_NODES: &[&str] =
    &["paragraph", "heading", "blockquote", "codeBlock", "listItem", "taskItem", "tableCell", "tableHeader"];

/// Node types and whether they may have children.
const NODES: &[(&str, bool)] = &[
    ("doc", true),
    ("paragraph", true),
    ("heading", true),
    ("blockquote", true),
    ("codeBlock", true),
    ("bulletList", true),
    ("orderedList", true),
    ("listItem", true),
    ("taskList", true),
    ("taskItem", true),
    ("table", true),
    ("tableRow", true),
    ("tableCell", true),
    ("tableHeader", true),
    ("horizontalRule", false),
    ("hardBreak", false),
    ("image", false),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    /// Sanitised JSON to store / send to the UI.
    pub json: String,
    pub index: ContentIndex,
    /// How many disallowed nodes/marks/attributes were removed (logged by callers).
    pub removed: usize,
}

/// Sanitise and analyse a ProseMirror document.
pub fn analyze(raw: &str) -> Result<Analysis, String> {
    if raw.len() > MAX_CONTENT_BYTES {
        return Err("content is too large".into());
    }
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("content is not valid JSON: {e}"))?;
    if v.get("type").and_then(Value::as_str) != Some("doc") {
        return Err("content root must be a ProseMirror `doc`".into());
    }
    let mut removed = 0;
    let clean = clean_node(&v, 0, &mut removed).unwrap_or_else(empty_doc);
    let mut index = ContentIndex::default();
    collect_text(&clean, &mut index.text);
    index.text = truncate(index.text.trim(), MAX_PLAIN_TEXT_BYTES);
    collect_meta(&clean, &mut index);
    index.images.sort();
    index.images.dedup();
    let json = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
    Ok(Analysis { json, index, removed })
}

#[must_use]
pub fn empty_doc() -> Value {
    json!({"type": "doc", "content": [{"type": "paragraph"}]})
}

fn truncate(s: &str, max: usize) -> String {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.get(..end).unwrap_or_default().to_owned()
}

// ── sanitising ─────────────────────────────────────────────

fn clean_node(node: &Value, depth: usize, removed: &mut usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        *removed += 1;
        return None;
    }
    let obj = node.as_object()?;
    let ty = obj.get("type").and_then(Value::as_str)?;

    if ty == "text" {
        let text = obj.get("text").and_then(Value::as_str).filter(|t| !t.is_empty())?;
        let mut out = Map::new();
        out.insert("type".into(), json!("text"));
        out.insert("text".into(), json!(text));
        if let Some(marks) = obj.get("marks").and_then(Value::as_array) {
            let clean: Vec<Value> = marks.iter().filter_map(|m| clean_mark(m, removed)).collect();
            if !clean.is_empty() {
                out.insert("marks".into(), Value::Array(clean));
            }
        }
        return Some(Value::Object(out));
    }

    let Some(&(_, has_content)) = NODES.iter().find(|(n, _)| *n == ty) else {
        *removed += 1;
        return None;
    };
    let mut out = Map::new();
    out.insert("type".into(), json!(ty));
    let attrs = clean_attrs(ty, obj.get("attrs").and_then(Value::as_object), removed);
    if ty == "image" && attrs.as_ref().is_none_or(|a| !a.contains_key("hash")) {
        *removed += 1;
        return None; // an image without a valid local blob is meaningless
    }
    if let Some(a) = attrs {
        out.insert("attrs".into(), Value::Object(a));
    }
    if has_content {
        if let Some(children) = obj.get("content").and_then(Value::as_array) {
            let clean: Vec<Value> = children.iter().filter_map(|c| clean_node(c, depth + 1, removed)).collect();
            if !clean.is_empty() {
                out.insert("content".into(), Value::Array(clean));
            }
        }
    }
    Some(Value::Object(out))
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

fn is_slug(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn int_in(v: &Value, lo: i64, hi: i64) -> Option<i64> {
    v.as_i64().filter(|n| (lo..=hi).contains(n))
}

/// Only these link targets may be stored: web, e-mail and internal page links.
#[must_use]
pub fn is_safe_href(href: &str) -> bool {
    let h = href.trim();
    if h.len() > 4096 || h.chars().any(char::is_control) {
        return false;
    }
    let lower = h.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("note://page/") {
        return rest.len() == 36 && rest.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    }
    (lower.starts_with("https://") || lower.starts_with("http://")) && h.len() > 8 || lower.starts_with("mailto:")
}

fn clean_attrs(ty: &str, attrs: Option<&Map<String, Value>>, removed: &mut usize) -> Option<Map<String, Value>> {
    let a = attrs?;
    let mut out = Map::new();
    for (k, v) in a {
        let keep: Option<Value> = match (ty, k.as_str()) {
            ("heading", "level") => int_in(v, 1, 6).map(Value::from),
            ("paragraph" | "heading", "textAlign") => {
                v.as_str().filter(|s| matches!(*s, "left" | "center" | "right" | "justify")).map(Value::from)
            }
            ("paragraph" | "heading", "tag") => v.as_str().filter(|s| is_slug(s, 40)).map(Value::from),
            ("paragraph" | "heading", "indent") => int_in(v, 0, 8).map(Value::from),
            ("orderedList", "start") => int_in(v, 0, 1_000_000).map(Value::from),
            ("orderedList", "type") => {
                v.as_str().filter(|s| matches!(*s, "1" | "a" | "A" | "i" | "I")).map(Value::from)
            }
            ("taskItem", "checked") => v.as_bool().map(Value::from),
            ("codeBlock", "language") => v.as_str().filter(|s| is_slug(s, 32)).map(Value::from),
            ("tableCell" | "tableHeader", "colspan" | "rowspan") => int_in(v, 1, 100).map(Value::from),
            ("tableCell" | "tableHeader", "colwidth") => v.as_array().and_then(|arr| {
                (arr.len() <= 100 && arr.iter().all(|w| int_in(w, 1, 5_000).is_some()))
                    .then(|| Value::from(arr.clone()))
            }),
            ("tableCell" | "tableHeader", "backgroundColor") => v.as_str().filter(|s| is_hex_color(s)).map(Value::from),
            ("image", "hash") => v.as_str().and_then(|s| BlobHash::parse(s).ok()).map(|h| Value::from(h.as_str())),
            ("image", "width") => v.as_f64().filter(|w| (16.0..=20_000.0).contains(w)).map(|w| json!(w.round())),
            ("image", "alt") => v.as_str().map(|s| Value::from(truncate(s, 1_000))),
            ("image", "rotate") => v.as_i64().filter(|r| matches!(r, 0 | 90 | 180 | 270)).map(Value::from),
            _ => None,
        };
        match keep {
            Some(val) => {
                out.insert(k.clone(), val);
            }
            // `null` is how TipTap writes "default"; don't count it as removed.
            None if v.is_null() => {}
            None => *removed += 1,
        }
    }
    (!out.is_empty()).then_some(out)
}

fn clean_mark(m: &Value, removed: &mut usize) -> Option<Value> {
    let obj = m.as_object()?;
    let ty = obj.get("type").and_then(Value::as_str)?;
    let attrs = obj.get("attrs").and_then(Value::as_object);
    let get = |k: &str| attrs.and_then(|a| a.get(k)).and_then(Value::as_str);
    let out = match ty {
        "bold" | "italic" | "underline" | "strike" | "code" | "subscript" | "superscript" => json!({"type": ty}),
        "highlight" => match get("color").filter(|c| is_hex_color(c)) {
            Some(c) => json!({"type": "highlight", "attrs": {"color": c}}),
            None => json!({"type": "highlight"}),
        },
        "textStyle" => {
            let mut a = Map::new();
            if let Some(c) = get("color").filter(|c| is_hex_color(c)) {
                a.insert("color".into(), json!(c));
            }
            if let Some(f) = get("fontFamily").filter(|f| FONT_FAMILIES.contains(f)) {
                a.insert("fontFamily".into(), json!(f));
            }
            if let Some(s) = get("fontSize").filter(|s| is_font_size(s)) {
                a.insert("fontSize".into(), json!(s));
            }
            if a.is_empty() {
                return None;
            }
            json!({"type": "textStyle", "attrs": a})
        }
        "link" => match get("href").filter(|h| is_safe_href(h)) {
            Some(h) => json!({"type": "link", "attrs": {"href": h.trim()}}),
            None => {
                *removed += 1;
                return None;
            }
        },
        _ => {
            *removed += 1;
            return None;
        }
    };
    Some(out)
}

/// `"11pt"`, `"10.5pt"` — 6pt..=96pt.
fn is_font_size(s: &str) -> bool {
    s.strip_suffix("pt").and_then(|n| n.parse::<f32>().ok()).is_some_and(|n| (6.0..=96.0).contains(&n))
}

// ── analysis ───────────────────────────────────────────────

fn ty(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or_default()
}

fn collect_text(node: &Value, out: &mut String) {
    if out.len() > MAX_PLAIN_TEXT_BYTES {
        return;
    }
    if let Some(t) = node.get("text").and_then(Value::as_str) {
        out.push_str(t);
    }
    if ty(node) == "image" {
        if let Some(alt) = node.get("attrs").and_then(|a| a.get("alt")).and_then(Value::as_str) {
            out.push_str(alt);
            out.push('\n');
        }
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for c in children {
            collect_text(c, out);
        }
    }
    if BLOCK_NODES.contains(&ty(node)) && !out.ends_with('\n') {
        out.push('\n');
    }
}

fn text_of(node: &Value) -> String {
    let mut s = String::new();
    collect_text(node, &mut s);
    truncate(s.trim(), 500)
}

fn collect_meta(node: &Value, index: &mut ContentIndex) {
    let attrs = node.get("attrs");
    match ty(node) {
        "image" => {
            if let Some(h) = attrs.and_then(|a| a.get("hash")).and_then(Value::as_str) {
                if let Ok(h) = BlobHash::parse(h) {
                    index.images.push(h);
                }
            }
        }
        "taskItem" => {
            let done = attrs.and_then(|a| a.get("checked")).and_then(Value::as_bool).unwrap_or(false);
            index.tags.push(TagItem { tag: "todo".into(), text: text_of(node), done });
        }
        "paragraph" | "heading" => {
            if let Some(tag) = attrs.and_then(|a| a.get("tag")).and_then(Value::as_str) {
                index.tags.push(TagItem { tag: tag.to_owned(), text: text_of(node), done: false });
            }
        }
        _ => {}
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for c in children {
            collect_meta(c, index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(json: &str) -> Analysis {
        analyze(json).unwrap()
    }

    #[test]
    fn dom_plain_text_from_doc() {
        let r = a(r#"{"type":"doc","content":[
            {"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Title"}]},
            {"type":"paragraph","content":[{"type":"text","text":"Hello "},{"type":"text","marks":[{"type":"bold"}],"text":"world"}]}
        ]}"#);
        assert_eq!(r.index.text, "Title\nHello world");
        assert_eq!(r.removed, 0);
    }

    #[test]
    fn sec_rejects_non_doc_roots() {
        assert!(analyze("<script>alert(1)</script>").is_err());
        assert!(analyze(r#"{"type":"script"}"#).is_err());
    }

    #[test]
    fn sec_deeply_nested_json_does_not_overflow_stack() {
        let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
        assert!(analyze(&deep).is_err());
        // Valid JSON but absurd ProseMirror nesting: truncated, not crashed.
        let mut s = String::from(r#"{"type":"doc","content":["#);
        for _ in 0..50 {
            s.push_str(r#"{"type":"blockquote","content":["#);
        }
        s.push_str(r#"{"type":"paragraph"}"#);
        for _ in 0..50 {
            s.push_str("]}");
        }
        s.push_str("]}");
        let r = a(&s);
        assert!(r.removed > 0);
    }

    #[test]
    fn sec_unknown_nodes_marks_and_attrs_are_stripped() {
        let r = a(r#"{"type":"doc","content":[
            {"type":"iframe","attrs":{"src":"https://evil"}},
            {"type":"paragraph","attrs":{"onclick":"alert(1)","style":"x","textAlign":"center"},
             "content":[{"type":"text","text":"hi","marks":[{"type":"script"},{"type":"italic"}]}]}
        ]}"#);
        assert!(!r.json.contains("iframe") && !r.json.contains("onclick") && !r.json.contains("script"));
        assert!(r.json.contains(r#""textAlign":"center""#) && r.json.contains("italic"));
        assert_eq!(r.removed, 4);
    }

    #[test]
    fn sec_link_schemes_are_allow_listed() {
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:x",
            "data:text/html,<b>",
            "file:///C:/x",
            "\\\\server\\share",
            "vbscript:x",
            "http://",
        ] {
            let doc = format!(
                r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"text","text":"x","marks":[{{"type":"link","attrs":{{"href":{}}}}}]}}]}}]}}"#,
                serde_json::to_string(bad).unwrap()
            );
            assert!(!a(&doc).json.contains("link"), "{bad} must be stripped");
        }
        for good in [
            "https://example.com",
            "http://a.b/c?d",
            "mailto:a@b.c",
            "note://page/01a220de-3b45-7564-bbe5-1d2206cbfe0d",
        ] {
            assert!(is_safe_href(good), "{good}");
        }
        assert!(!is_safe_href("note://page/../../etc"));
    }

    #[test]
    fn sec_css_values_are_validated() {
        let r = a(r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"x","marks":[
            {"type":"textStyle","attrs":{"color":"red;background:url(x)","fontFamily":"Arial","fontSize":"999pt"}},
            {"type":"highlight","attrs":{"color":"#FFEE00"}}]}]}]}"##);
        assert!(r.json.contains(r#""fontFamily":"Arial""#));
        assert!(!r.json.contains("url(") && !r.json.contains("999pt"));
        assert!(r.json.contains("#FFEE00"));
    }

    #[test]
    fn dom_images_and_tags_are_indexed() {
        let h = "a".repeat(64);
        let r = a(&format!(
            r#"{{"type":"doc","content":[
            {{"type":"paragraph","attrs":{{"tag":"important"}},"content":[{{"type":"text","text":"Pay rent"}}]}},
            {{"type":"taskList","content":[{{"type":"taskItem","attrs":{{"checked":true}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"Buy milk"}}]}}]}}]}},
            {{"type":"image","attrs":{{"hash":"{h}","width":300,"alt":"diagram"}}}},
            {{"type":"image","attrs":{{"hash":"../../x"}}}}
        ]}}"#
        ));
        assert_eq!(r.index.images.len(), 1);
        assert_eq!(
            r.index.tags,
            vec![
                TagItem { tag: "important".into(), text: "Pay rent".into(), done: false },
                TagItem { tag: "todo".into(), text: "Buy milk".into(), done: true },
            ]
        );
        assert!(r.index.text.contains("diagram"), "alt text is searchable");
        assert_eq!(r.removed, 2, "bad hash attr + the image itself");
    }

    #[test]
    fn dom_sanitize_is_idempotent() {
        let src = r#"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[
            {"type":"tableHeader","attrs":{"colspan":1,"rowspan":1,"colwidth":[120]},"content":[{"type":"paragraph","content":[{"type":"text","text":"H"}]}]}]}]}]}"#;
        let once = a(src).json;
        let twice = a(&once).json;
        assert_eq!(once, twice);
    }
}

/// FUZZ-*: property-based fuzzing of the sanitiser (runs on every `cargo test`).
#[cfg(test)]
mod fuzz {
    use super::*;
    use proptest::prelude::*;

    fn arb_json() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            any::<i64>().prop_map(Value::from),
            any::<f64>().prop_filter("finite", |f| f.is_finite()).prop_map(Value::from),
            prop_oneof![
                "[a-zA-Z]{0,12}".prop_map(Value::from),
                prop::sample::select(vec![
                    "doc",
                    "paragraph",
                    "text",
                    "image",
                    "link",
                    "javascript:alert(1)",
                    "heading",
                    "table",
                    "tableCell",
                    "taskItem",
                    "#ff0000",
                    "11pt"
                ])
                .prop_map(Value::from),
            ],
        ];
        leaf.prop_recursive(6, 64, 6, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array),
                prop::collection::btree_map(
                    prop::sample::select(vec![
                        "type", "content", "attrs", "marks", "text", "href", "hash", "level", "tag", "color", "x"
                    ])
                    .prop_map(String::from),
                    inner,
                    0..6
                )
                .prop_map(|m| Value::Object(m.into_iter().collect())),
            ]
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        #[test]
        fn fuzz_analyze_never_panics_on_arbitrary_text(s in ".{0,400}") {
            let _ = analyze(&s);
        }

        #[test]
        fn fuzz_analyze_random_trees_is_safe_and_idempotent(body in arb_json()) {
            let doc = serde_json::json!({"type": "doc", "content": [body]});
            if let Ok(a) = analyze(&doc.to_string()) {
                prop_assert!(!a.json.to_lowercase().contains("javascript:"));
                let again = analyze(&a.json).unwrap();
                prop_assert_eq!(&again.json, &a.json);
                prop_assert_eq!(again.removed, 0);
            }
        }
    }
}
