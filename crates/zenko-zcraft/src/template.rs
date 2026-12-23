//! Zero-regex stack-based template engine supporting:
//! - `{{var}}`, dotted paths `{{client.address.city}}`, loop self `{{this}}` / `{{.}}`
//! - `{{#if cond}}...{{else}}...{{/if}}` (nested conditionals)
//! - `{{#each items}}...{{/each}}` and `{{#section}}...{{/section}}` (arrays & truthy objects)
//! - `{{^section}}...{{/section}}` (inverted sections when falsy/empty)
//! Reports both exact substitution count and any unresolved placeholder keys.

use crate::constants::{
    MAX_TEMPLATE_DEPTH, MAX_TEMPLATE_ITERATIONS, MAX_TEMPLATE_OUTPUT_BYTES,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateRenderResult {
    pub rendered: String,
    pub substitutions: usize,
    pub unresolved_keys: Vec<String>,
}

struct RenderCtx<'a> {
    root: &'a Value,
    substitutions: usize,
    iterations: usize,
    unresolved: Vec<String>,
    unresolved_set: HashSet<String>,
}

impl<'a> RenderCtx<'a> {
    fn new(root: &'a Value) -> Self {
        Self {
            root,
            substitutions: 0,
            iterations: 0,
            unresolved: Vec::new(),
            unresolved_set: HashSet::new(),
        }
    }

    fn record_unresolved(&mut self, key: &str) {
        if self.unresolved_set.insert(key.to_string()) {
            self.unresolved.push(key.to_string());
        }
    }

    fn push_bounded(out: &mut String, text: &str) -> bool {
        if out.len().saturating_add(text.len()) > MAX_TEMPLATE_OUTPUT_BYTES {
            let remaining = MAX_TEMPLATE_OUTPUT_BYTES.saturating_sub(out.len());
            if remaining > 0 {
                let mut cut = remaining;
                while cut > 0 && !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                out.push_str(&text[..cut]);
            }
            return false;
        }
        out.push_str(text);
        true
    }
}

enum TemplateTag<'a> {
    If(&'a str),
    Each(&'a str),
    Section(&'a str),
    Inverted(&'a str),
    Variable(&'a str),
    Verbatim,
}

fn classify_template_tag(tag: &str) -> TemplateTag<'_> {
    if let Some(rest) = tag.strip_prefix("#if")
        && rest.starts_with(char::is_whitespace)
    {
        return TemplateTag::If(rest.trim());
    }
    if let Some(rest) = tag.strip_prefix("#each")
        && rest.starts_with(char::is_whitespace)
    {
        return TemplateTag::Each(rest.trim());
    }
    if let Some(rest) = tag.strip_prefix('#') {
        let key = rest.trim();
        if !key.is_empty() {
            return TemplateTag::Section(key);
        }
    }
    if let Some(rest) = tag.strip_prefix('^') {
        let key = rest.trim();
        if !key.is_empty() {
            return TemplateTag::Inverted(key);
        }
    }
    if !tag.is_empty() && !tag.starts_with('/') {
        return TemplateTag::Variable(tag);
    }
    TemplateTag::Verbatim
}

pub fn render_template(template: &str, vars: &Value) -> TemplateRenderResult {
    let mut ctx = RenderCtx::new(vars);
    let mut out = String::with_capacity(template.len().min(65_536));
    render_slice(template, vars, &mut ctx, &mut out, 0);
    TemplateRenderResult {
        rendered: out,
        substitutions: ctx.substitutions,
        unresolved_keys: ctx.unresolved,
    }
}

fn render_slice(
    input: &str,
    scope: &Value,
    ctx: &mut RenderCtx<'_>,
    out: &mut String,
    depth: usize,
) {
    if depth > MAX_TEMPLATE_DEPTH
        || ctx.iterations >= MAX_TEMPLATE_ITERATIONS
        || out.len() >= MAX_TEMPLATE_OUTPUT_BYTES
        || !input.contains("{{")
    {
        let _ = RenderCtx::push_bounded(out, input);
        return;
    }

    let mut pos = 0usize;
    while pos < input.len() {
        if ctx.iterations >= MAX_TEMPLATE_ITERATIONS || out.len() >= MAX_TEMPLATE_OUTPUT_BYTES {
            break;
        }
        let Some(open_rel) = input[pos..].find("{{") else {
            let _ = RenderCtx::push_bounded(out, &input[pos..]);
            break;
        };
        let open = pos + open_rel;
        if !RenderCtx::push_bounded(out, &input[pos..open]) {
            break;
        }

        let Some(close_rel) = input[open + 2..].find("}}") else {
            let _ = RenderCtx::push_bounded(out, &input[open..]);
            break;
        };
        let close = open + 2 + close_rel;
        let tag = input[open + 2..close].trim();
        let after_tag = close + 2;

        match classify_template_tag(tag) {
            TemplateTag::If(key) => {
                if let Some((body, else_body, end_pos)) =
                    find_block_split(input, after_tag, "if", true)
                {
                    let truthy = resolve_in_scope(scope, ctx.root, key).is_some_and(is_truthy);
                    let chosen = match truthy {
                        true => body,
                        false => else_body.unwrap_or(""),
                    };
                    ctx.substitutions += 1;
                    ctx.iterations += 1;
                    render_slice(chosen, scope, ctx, out, depth + 1);
                    pos = end_pos;
                    continue;
                }
            }
            TemplateTag::Each(key) => {
                if let Some((body, _, end_pos)) = find_block_split(input, after_tag, "each", false)
                {
                    ctx.substitutions += 1;
                    if let Some(Value::Array(items)) = resolve_in_scope(scope, ctx.root, key) {
                        for item in items {
                            if ctx.iterations >= MAX_TEMPLATE_ITERATIONS
                                || out.len() >= MAX_TEMPLATE_OUTPUT_BYTES
                            {
                                break;
                            }
                            ctx.iterations += 1;
                            render_slice(body, item, ctx, out, depth + 1);
                        }
                    }
                    pos = end_pos;
                    continue;
                }
            }
            TemplateTag::Section(key) => {
                if let Some((body, _, end_pos)) = find_block_split(input, after_tag, key, false) {
                    ctx.substitutions += 1;
                    match resolve_in_scope(scope, ctx.root, key) {
                        Some(Value::Array(items)) => {
                            for item in items {
                                if ctx.iterations >= MAX_TEMPLATE_ITERATIONS
                                    || out.len() >= MAX_TEMPLATE_OUTPUT_BYTES
                                {
                                    break;
                                }
                                ctx.iterations += 1;
                                render_slice(body, item, ctx, out, depth + 1);
                            }
                        }
                        Some(val) if is_truthy(val) => {
                            ctx.iterations += 1;
                            let next_scope = if val.is_object() { val } else { scope };
                            render_slice(body, next_scope, ctx, out, depth + 1);
                        }
                        _ => {}
                    }
                    pos = end_pos;
                    continue;
                }
            }
            TemplateTag::Inverted(key) => {
                if let Some((body, _, end_pos)) = find_block_split(input, after_tag, key, false) {
                    ctx.substitutions += 1;
                    let truthy = resolve_in_scope(scope, ctx.root, key).is_some_and(is_truthy);
                    if !truthy {
                        ctx.iterations += 1;
                        render_slice(body, scope, ctx, out, depth + 1);
                    }
                    pos = end_pos;
                    continue;
                }
            }
            TemplateTag::Variable(var_key) => {
                if let Some(val) = resolve_in_scope(scope, ctx.root, var_key) {
                    let formatted = format_json_value(val);
                    let _ = RenderCtx::push_bounded(out, &formatted);
                    ctx.substitutions += 1;
                } else {
                    let _ = RenderCtx::push_bounded(out, &input[open..after_tag]);
                    ctx.record_unresolved(var_key);
                }
                pos = after_tag;
                continue;
            }
            TemplateTag::Verbatim => {}
        }

        // Unmatched or malformed tag: copy verbatim
        let _ = RenderCtx::push_bounded(out, &input[open..after_tag]);
        pos = after_tag;
    }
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
