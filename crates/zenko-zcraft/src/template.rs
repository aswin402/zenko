//! Zero-regex stack-based template engine supporting:
//! - `{{var}}`, dotted paths `{{client.address.city}}`, loop self `{{this}}` / `{{.}}`
//! - `{{#if cond}}...{{else}}...{{/if}}` (nested conditionals)
//! - `{{#each items}}...{{/each}}` and `{{#section}}...{{/section}}` (arrays & truthy objects)
//! - `{{^section}}...{{/section}}` (inverted sections when falsy/empty)
//! Reports both exact substitution count and any unresolved placeholder keys.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateRenderResult {
    pub rendered: String,
    pub substitutions: usize,
    pub unresolved_keys: Vec<String>,
}

pub fn render_template(template: &str, vars: &Value) -> TemplateRenderResult {
    let mut substitutions = 0usize;
    let mut unresolved = Vec::new();
    let rendered = render_slice(template, vars, vars, &mut substitutions, &mut unresolved, 0);
    TemplateRenderResult {
        rendered,
        substitutions,
        unresolved_keys: unresolved,
    }
}

fn render_slice(
    input: &str,
    root: &Value,
    scope: &Value,
    substitutions: &mut usize,
    unresolved: &mut Vec<String>,
    depth: usize,
) -> String {
    if depth > 24 || !input.contains("{{") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;

    while pos < input.len() {
        let Some(open_rel) = input[pos..].find("{{") else {
            out.push_str(&input[pos..]);
            break;
        };
        let open = pos + open_rel;
        out.push_str(&input[pos..open]);

        let Some(close_rel) = input[open + 2..].find("}}") else {
            out.push_str(&input[open..]);
            break;
        };
        let close = open + 2 + close_rel;
        let tag = input[open + 2..close].trim();
        let after_tag = close + 2;

        if let Some(cond_expr) = tag.strip_prefix("#if ") {
            let key = cond_expr.trim();
            if let Some((body, else_body, end_pos)) = find_block_split(input, after_tag, "if", true)
            {
                let truthy = resolve_in_scope(scope, root, key).is_some_and(is_truthy);
                let chosen = match truthy {
                    true => body,
                    false => else_body.unwrap_or(""),
                };
                *substitutions += 1;
                out.push_str(&render_slice(
                    chosen,
                    root,
                    scope,
                    substitutions,
                    unresolved,
                    depth + 1,
                ));
                pos = end_pos;
                continue;
            }
        } else if let Some(each_expr) = tag.strip_prefix("#each ") {
            let key = each_expr.trim();
            if let Some((body, _, end_pos)) = find_block_split(input, after_tag, "each", false) {
                if let Some(Value::Array(items)) = resolve_in_scope(scope, root, key) {
                    *substitutions += 1;
                    for item in items {
                        out.push_str(&render_slice(
                            body,
                            root,
                            item,
                            substitutions,
                            unresolved,
                            depth + 1,
                        ));
                    }
                } else {
                    *substitutions += 1;
                }
                pos = end_pos;
                continue;
            }
        } else if let Some(sec_name) = tag.strip_prefix('#') {
            let key = sec_name.trim();
            if !key.is_empty()
                && let Some((body, _, end_pos)) = find_block_split(input, after_tag, key, false)
            {
                *substitutions += 1;
                match resolve_in_scope(scope, root, key) {
                    Some(Value::Array(items)) => {
                        for item in items {
                            out.push_str(&render_slice(
                                body,
                                root,
                                item,
                                substitutions,
                                unresolved,
                                depth + 1,
                            ));
                        }
                    }
                    Some(val) if is_truthy(val) => {
                        let next_scope = match val.is_object() {
                            true => val,
                            false => scope,
                        };
                        out.push_str(&render_slice(
                            body,
                            root,
                            next_scope,
                            substitutions,
                            unresolved,
                            depth + 1,
                        ));
                    }
                    _ => {}
                }
                pos = end_pos;
                continue;
            }
        } else if let Some(inv_name) = tag.strip_prefix('^') {
            let key = inv_name.trim();
            if !key.is_empty()
                && let Some((body, _, end_pos)) = find_block_split(input, after_tag, key, false)
            {
                *substitutions += 1;
                let truthy = resolve_in_scope(scope, root, key).is_some_and(is_truthy);
                if !truthy {
                    out.push_str(&render_slice(
                        body,
                        root,
                        scope,
                        substitutions,
                        unresolved,
                        depth + 1,
                    ));
                }
                pos = end_pos;
                continue;
            }
        } else if !tag.is_empty() && !tag.starts_with('/') {
            if let Some(val) = resolve_in_scope(scope, root, tag) {
                out.push_str(&format_json_value(val));
                *substitutions += 1;
            } else {
                // Keep untouched placeholder and record it for agent QA visibility
                out.push_str(&input[open..after_tag]);
                let key_s = tag.to_string();
                if !unresolved.contains(&key_s) {
                    unresolved.push(key_s);
                }
            }
            pos = after_tag;
            continue;
        }

        // Unmatched or malformed tag: copy verbatim
        out.push_str(&input[open..after_tag]);
        pos = after_tag;
    }

    out
}

/// Locates matching `{{/<block_name>}}` (and optional top-level `{{else}}` when `allow_else`)
/// using deterministic nesting-depth tracking.
fn find_block_split<'a>(
    input: &'a str,
    start: usize,
    block_name: &str,
    allow_else: bool,
) -> Option<(&'a str, Option<&'a str>, usize)> {
    let mut depth = 1usize;
    let mut pos = start;
    let mut else_split: Option<(usize, usize)> = None;

    while pos < input.len() {
        let open_rel = input[pos..].find("{{")?;
        let open = pos + open_rel;
        let close_rel = input[open + 2..].find("}}")?;
        let close = open + 2 + close_rel;
        let tag = input[open + 2..close].trim();
        let after = close + 2;

        let opens_same = match block_name {
            "if" => tag.starts_with("#if "),
            "each" => tag.starts_with("#each "),
            other => {
                tag.strip_prefix('#').is_some_and(|n| n.trim() == other)
                    || tag.strip_prefix('^').is_some_and(|n| n.trim() == other)
            }
        };
        let closes_same = tag.strip_prefix('/').is_some_and(|n| n.trim() == block_name);

        if opens_same {
            depth += 1;
        } else if allow_else && depth == 1 && tag == "else" && else_split.is_none() {
            else_split = Some((open, after));
        } else if closes_same {
            depth -= 1;
            if depth == 0 {
                return match else_split {
                    Some((else_open, else_after)) => Some((
                        &input[start..else_open],
                        Some(&input[else_after..open]),
                        after,
                    )),
                    None => Some((&input[start..open], None, after)),
                };
            }
        }
        pos = after;
    }
    None
}

fn resolve_in_scope<'a>(scope: &'a Value, root: &'a Value, path: &str) -> Option<&'a Value> {
    if path == "this" || path == "." {
        return Some(scope);
    }
    resolve_dotted(scope, path).or_else(|| resolve_dotted(root, path))
}

fn resolve_dotted<'a>(base: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = base;
    for seg in path.split('.') {
        match cur {
            Value::Object(map) => cur = map.get(seg)?,
            Value::Array(arr) => {
                let idx = seg.parse::<usize>().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

fn is_truthy(val: &Value) -> bool {
    match val {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(arr) => !arr.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn format_json_value(val: &Value) -> String {
    match val {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(format_json_value)
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(obj) => obj
            .iter()
            .map(|(k, v)| format!("{k}: {}", format_json_value(v)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}
