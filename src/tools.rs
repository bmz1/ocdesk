use crate::permissions::sanitize_inline;
use serde_json::Value;

pub const MAX_OUTPUT_CHARS: usize = 4096;
const MAX_SUMMARY_CHARS: usize = 200;
const MAX_UNSUPPORTED_CHARS: usize = 320;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolRow {
    pub id: String,
    pub name: String,
    pub nested_calls: Vec<String>,
    pub status: String,
    pub elapsed_ms: Option<i64>,
    pub summary: String,
    pub output: String,
    pub output_bytes: usize,
    pub truncated: bool,
    pub unsupported: Vec<String>,
}

impl ToolRow {
    pub fn elapsed_label(&self) -> String {
        match self.elapsed_ms {
            Some(ms) if ms < 0 => "—".into(),
            Some(ms) if ms < 1000 => format!("{ms} ms"),
            Some(ms) => format!("{:.1} s", ms as f64 / 1000.0),
            None => "—".into(),
        }
    }

    pub fn display_name(&self) -> String {
        if self.nested_calls.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.nested_calls.join(", "))
        }
    }
}

pub fn extract_from_page(page: &Value, out: &mut Vec<ToolRow>) {
    let Some(messages) = page["data"].as_array() else {
        return;
    };
    for msg in messages {
        if msg["type"] != "assistant" {
            continue;
        }
        let Some(content) = msg["content"].as_array() else {
            continue;
        };
        for part in content {
            if part["type"] != "tool" {
                continue;
            }
            let Some(id) = part["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            let name = part["name"].as_str().unwrap_or("tool");
            let state = &part["state"];
            let status = state["status"].as_str().unwrap_or("pending");
            let time = &part["time"];
            let start = time["ran"].as_i64().or_else(|| time["created"].as_i64());
            let end = time["completed"].as_i64();
            let elapsed_ms = start.zip(end).map(|(s, e)| e.saturating_sub(s));
            let nested_calls = state["metadata"]["toolCalls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["tool"].as_str().map(|t| sanitize_inline(t, 120)))
                .collect();
            let summary = summarize_input(&state["input"]);
            let (output, output_bytes, truncated, unsupported) =
                extract_content(&state["content"], state["output"].as_str());
            out.push(ToolRow {
                id: id.into(),
                name: sanitize_inline(name, 120),
                nested_calls,
                status: sanitize_inline(status, 32),
                elapsed_ms,
                summary,
                output,
                output_bytes,
                truncated,
                unsupported,
            });
        }
    }
}

fn summarize_input(input: &Value) -> String {
    if let Some(obj) = input.as_object() {
        for key in ["description", "command", "code", "path", "query", "url"] {
            if let Some(text) = obj.get(key).and_then(Value::as_str) {
                return sanitize_inline(text, MAX_SUMMARY_CHARS);
            }
        }
        if !obj.is_empty() {
            return sanitize_inline(&input.to_string(), MAX_SUMMARY_CHARS);
        }
    } else if !input.is_null() {
        return sanitize_inline(&input.to_string(), MAX_SUMMARY_CHARS);
    }
    String::new()
}

fn extract_content(
    content: &Value,
    fallback_output: Option<&str>,
) -> (String, usize, bool, Vec<String>) {
    let mut joined = String::new();
    let mut unsupported = Vec::new();
    if let Some(items) = content.as_array() {
        for item in items {
            let kind = item["type"].as_str().unwrap_or("unknown");
            if kind == "text"
                && let Some(text) = item["text"].as_str()
            {
                if !joined.is_empty() {
                    joined.push('\n');
                }
                joined.push_str(text);
            } else {
                let raw = match kind {
                    "resource_link" => item["uri"]
                        .as_str()
                        .or_else(|| item["name"].as_str())
                        .unwrap_or(""),
                    _ => "",
                };
                let body = if raw.is_empty() {
                    sanitize_inline(&item.to_string(), MAX_UNSUPPORTED_CHARS)
                } else {
                    sanitize_inline(raw, MAX_UNSUPPORTED_CHARS)
                };
                unsupported.push(format!(
                    "[unsupported content: {}] {}",
                    sanitize_inline(kind, 40),
                    body
                ));
            }
        }
    } else if let Some(text) = fallback_output {
        joined.push_str(text);
    }
    let output_bytes = joined.len();
    let (output, truncated) = bound_plain_text(&joined, MAX_OUTPUT_CHARS);
    (output, output_bytes, truncated, unsupported)
}

pub fn bound_plain_text(raw: &str, max_chars: usize) -> (String, bool) {
    let stripped = session_view::tools::strip_ansi(raw);
    let mut out = String::with_capacity(stripped.len().min(max_chars));
    let mut count = 0usize;
    let mut truncated = false;
    for ch in stripped.chars() {
        if ch.is_control() && ch != '\n' && ch != '\t' {
            continue;
        }
        if count == max_chars {
            truncated = true;
            break;
        }
        out.push(ch);
        count += 1;
    }
    (out, truncated)
}
