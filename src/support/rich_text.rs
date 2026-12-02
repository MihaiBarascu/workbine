use regex::Regex;
use serde_json::{Map, Value, json};

use crate::support::field_error;

const MAX_RAW_LEN: usize = 150_000;
const MAX_NODES: usize = 1_500;
const MAX_DEPTH: usize = 10;

pub fn prepare(raw: Option<&str>, field: &str) -> laravel::Result<Option<(Value, String)>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if raw.len() > MAX_RAW_LEN {
        return Err(field_error(
            field,
            "This text contains too much formatting. Paste it as plain text or split it into shorter contributions.",
        ));
    }

    let parsed: Value = serde_json::from_str(raw).map_err(|_| invalid_default(field))?;
    let mut count = 0usize;
    let cleaned = sanitize_node(&parsed, &["doc"], 0, &mut count, field)?;
    let plain = extract_text(&cleaned).trim().to_string();

    Ok(Some((cleaned, plain)))
}

fn sanitize_node(
    node: &Value,
    allowed: &[&str],
    depth: usize,
    count: &mut usize,
    field: &str,
) -> laravel::Result<Value> {
    *count += 1;
    if *count > MAX_NODES || depth > MAX_DEPTH {
        return Err(field_error(
            field,
            "This text contains too much formatting or deeply nested lists. Simplify the lists or paste it as plain text.",
        ));
    }

    let Some(obj) = node.as_object() else {
        return Err(invalid_default(field));
    };
    let node_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if node_type == "image" {
        return Err(field_error(
            field,
            "Photos now go in the gallery below the text. Reload the page, then add them there.",
        ));
    }
    if !allowed.contains(&node_type) {
        return Err(invalid_default(field));
    }

    let mut out = Map::new();
    out.insert("type".to_string(), Value::String(node_type.to_string()));

    if node_type == "text" {
        let Some(text) = obj.get("text").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            return Err(invalid_default(field));
        };
        out.insert("text".to_string(), Value::String(text.to_string()));

        if let Some(marks_val) = obj.get("marks") {
            let Some(marks) = marks_val.as_array() else {
                return Err(invalid_default(field));
            };
            if marks.len() > 3 {
                return Err(invalid_default(field));
            }
            let mut clean_marks = Vec::new();
            for mark in marks {
                let Some(mark_obj) = mark.as_object() else {
                    return Err(invalid_default(field));
                };
                let mark_type = mark_obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if !matches!(mark_type, "bold" | "italic" | "link") {
                    return Err(invalid_default(field));
                }
                let mut clean_mark = Map::new();
                clean_mark.insert("type".to_string(), Value::String(mark_type.to_string()));
                if mark_type == "link" {
                    let href = mark_obj
                        .get("attrs")
                        .and_then(|a| a.get("href"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if !valid_link(href) {
                        let snippet: String = text.chars().take(80).collect();
                        return Err(field_error(
                            field,
                            format!(
                                "The link on “{snippet}” is not supported. Use a complete http:// or https:// address, or mailto: followed by one email address, without extra parameters. Links must be at most 2048 characters."
                            ),
                        ));
                    }
                    clean_mark.insert("attrs".to_string(), json!({ "href": href }));
                }
                clean_marks.push(Value::Object(clean_mark));
            }
            if !clean_marks.is_empty() {
                out.insert("marks".to_string(), Value::Array(clean_marks));
            }
        }
    } else if node_type != "hardBreak" {
        let children = match obj.get("content") {
            Some(Value::Array(arr)) => arr.as_slice(),
            None => &[],
            _ => return Err(invalid_default(field)),
        };

        let child_types: &[&str] = match node_type {
            "doc" | "listItem" => &["paragraph", "bulletList", "orderedList"],
            "paragraph" => &["text", "hardBreak"],
            _ => &["listItem"],
        };

        if node_type == "orderedList" {
            let start = obj
                .get("attrs")
                .and_then(|a| a.get("start"))
                .and_then(|v| v.as_i64())
                .filter(|&n| n > 0 && n <= 9999)
                .unwrap_or(1);
            out.insert("attrs".to_string(), json!({ "start": start }));
        }

        let mut clean_children = Vec::with_capacity(children.len());
        for child in children {
            clean_children.push(sanitize_node(child, child_types, depth + 1, count, field)?);
        }
        out.insert("content".to_string(), Value::Array(clean_children));
    }

    Ok(Value::Object(out))
}

pub fn extract_text(node: &Value) -> String {
    let node_type = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if node_type == "text" {
        let text = node.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let mut out = text.to_string();
        if let Some(marks) = node.get("marks").and_then(|v| v.as_array()) {
            for mark in marks {
                if mark.get("type").and_then(|v| v.as_str()) == Some("link") {
                    let href = mark
                        .get("attrs")
                        .and_then(|a| a.get("href"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    out.push_str(&format!(" ({href})"));
                }
            }
        }
        return out;
    }
    if node_type == "hardBreak" {
        return "\n".to_string();
    }

    let mut out = String::new();
    if let Some(children) = node.get("content").and_then(|v| v.as_array()) {
        for child in children {
            out.push_str(&extract_text(child));
        }
    }
    if node_type == "paragraph" {
        out.push('\n');
    }
    out
}

pub fn valid_link(href: &str) -> bool {
    if href.len() > 2048 || href.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    if href.len() >= 7 && href[..7].eq_ignore_ascii_case("mailto:") {
        let email = &href[7..];
        let re = Regex::new(
            r"(?i)^[a-z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)+$",
        )
        .expect("valid email regex");
        return re.is_match(email);
    }
    let Ok(parsed) = url::Url::parse(href) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https")
}

fn invalid_default(field: &str) -> laravel::Error {
    field_error(
        field,
        "This text contains unsupported formatting. Paste it as plain text using Ctrl+Shift+V (Command+Shift+V on Mac), then apply formatting in the editor.",
    )
}
