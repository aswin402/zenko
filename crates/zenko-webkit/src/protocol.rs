//! Strictly framed 1-line NDJSON RPC protocol between `zenko-browser::WebKitBackend`
//! and the native `zenko-webkit` sidecar process (zero open ports, stdin/stdout pipe only).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zenko_core::ZBROWSER_KEY_DESCRIPTORS;

#[derive(Debug, Clone, Deserialize)]
pub struct RpcRequest {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct RpcResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RpcResponse {
    pub fn ok(id: u64, result: Value) -> Self {
        Self {
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: u64, msg: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(msg.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarTab {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub url: String,
    pub active: bool,
    #[serde(default)]
    pub isolated: bool,
    #[serde(default)]
    pub playing_audio: bool,
}

/// Declarative Linux X11/evdev hardware keycodes (`evdev + 8`) for ASCII letters and digits.
const ASCII_HW_KEYCODES: &[(u8, u16)] = &[
    (b'0', 19), (b'1', 10), (b'2', 11), (b'3', 12), (b'4', 13),
    (b'5', 14), (b'6', 15), (b'7', 16), (b'8', 17), (b'9', 18),
    (b'a', 38), (b'b', 56), (b'c', 54), (b'd', 40), (b'e', 26),
    (b'f', 41), (b'g', 42), (b'h', 43), (b'i', 31), (b'j', 44),
    (b'k', 45), (b'l', 46), (b'm', 58), (b'n', 57), (b'o', 32),
    (b'p', 33), (b'q', 24), (b'r', 27), (b's', 39), (b't', 28),
    (b'u', 30), (b'v', 55), (b'w', 25), (b'x', 53), (b'y', 29),
    (b'z', 52),
];

fn lookup_ascii_hw_keycode(ch: char) -> u16 {
    if !ch.is_ascii() {
        return 0;
    }
    let lower = (ch as u8).to_ascii_lowercase();
    ASCII_HW_KEYCODES
        .binary_search_by_key(&lower, |&(b, _)| b)
        .ok()
        .map_or(0, |idx| ASCII_HW_KEYCODES[idx].1)
}

/// Maps logical W3C/CDP key names to `(key, code, dom_keyCode, gdk_keyval, x11_hw_keycode)`
/// using the centralized `ZBROWSER_KEY_DESCRIPTORS` table.
pub fn map_key_descriptor(raw: &str) -> (&str, &str, u32, u32, u16) {
    let trimmed = raw.trim();
    let needle = match trimmed.is_empty() && raw == " " {
        true => " ",
        false => trimmed,
    };
    if let Some(&(_, k, code, dom_kc, gdk_kv, hw_kc)) = ZBROWSER_KEY_DESCRIPTORS
        .iter()
        .find(|&&(alias, _, _, _, _, _)| alias == needle)
    {
        return (k, code, dom_kc, gdk_kv, hw_kc);
    }
    let mut chars = needle.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) if ch.is_ascii() && !ch.is_ascii_control() => {
            let dom_kc = ch.to_ascii_uppercase() as u32;
            let gdk_kv = ch as u32;
            let hw_kc = lookup_ascii_hw_keycode(ch);
            (needle, needle, dom_kc, gdk_kv, hw_kc)
        }
        _ => (needle, needle, 0, 0, 0),
    }
}

/// Builds a safe JS snippet that dispatches realistic keyboard events on the active element,
/// handles printable character insertion / Backspace / Tab / Enter form submission cleanly.
pub fn build_key_dispatch_js(key: &str, modifiers: u8) -> String {
    let (k, code, key_code, _, _) = map_key_descriptor(key);
    let k_json = serde_json::to_string(k).unwrap_or_else(|_| "\"\"".into());
    let code_json = serde_json::to_string(code).unwrap_or_else(|_| "\"\"".into());
    let alt = (modifiers & 1) != 0;
    let ctrl = (modifiers & 2) != 0;
    let meta = (modifiers & 4) != 0;
    let shift = (modifiers & 8) != 0;
    let no_cmd_mod = !alt && !ctrl && !meta;
    let is_printable = no_cmd_mod && k.chars().count() == 1;
    format!(
        "(() => {{\
            const el = document.activeElement || document.body || document.documentElement;\
            const opts = {{ key: {k_json}, code: {code_json}, keyCode: {key_code}, which: {key_code}, \
                altKey: {alt}, ctrlKey: {ctrl}, metaKey: {meta}, shiftKey: {shift}, bubbles: true, cancelable: true }};\
            const downOk = el.dispatchEvent(new KeyboardEvent('keydown', opts));\
            el.dispatchEvent(new KeyboardEvent('keypress', opts));\
            const tag = el && el.tagName ? el.tagName.toUpperCase() : '';\
            const editable = tag === 'INPUT' || tag === 'TEXTAREA';\
            if (downOk && {is_printable}) {{\
                if (editable) {{\
                    const start = typeof el.selectionStart === 'number' ? el.selectionStart : (el.value || '').length;\
                    const end = typeof el.selectionEnd === 'number' ? el.selectionEnd : start;\
                    if (typeof el.setRangeText === 'function') el.setRangeText({k_json}, start, end, 'end');\
                    else el.value = String(el.value || '') + {k_json};\
                    el.dispatchEvent(new InputEvent('input', {{ bubbles: true, data: {k_json}, inputType: 'insertText' }}));\
                }} else if (el && el.isContentEditable) {{\
                    try {{ document.execCommand('insertText', false, {k_json}); }} catch (_) {{}}\
                }}\
            }} else if (downOk && {key_code} === 8 && editable) {{\
                const val = String(el.value || '');\
                const start = typeof el.selectionStart === 'number' ? el.selectionStart : val.length;\
                const end = typeof el.selectionEnd === 'number' ? el.selectionEnd : start;\
                if (end > start) el.value = val.slice(0, start) + val.slice(end);\
                else if (start > 0) el.value = val.slice(0, start - 1) + val.slice(start);\
                el.dispatchEvent(new InputEvent('input', {{ bubbles: true, inputType: 'deleteContentBackward' }}));\
            }} else if ({key_code} === 13 && downOk) {{\
                const form = el && (el.form || (el.closest && el.closest('form')));\
                if (form) {{\
                    const submitBtn = form.querySelector('button[type=\"submit\"], input[type=\"submit\"], button[aria-label*=\"Search\" i]');\
                    if (typeof form.requestSubmit === 'function') {{\
                        try {{ form.requestSubmit(submitBtn || undefined); }} catch (_) {{ if (submitBtn) try {{ submitBtn.click(); }} catch (_) {{}} }}\
                    }} else if (submitBtn) {{\
                        try {{ submitBtn.click(); }} catch (_) {{}}\
                    }} else {{\
                        try {{ form.submit(); }} catch (_) {{}}\
                    }}\
                }} else if (el && (tag === 'A' || tag === 'BUTTON')) {{\
                    try {{ el.click(); }} catch (_) {{}}\
                }}\
            }}\
            el.dispatchEvent(new KeyboardEvent('keyup', opts));\
            return {{ ok: true }};\
        }})()"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_frames_roundtrip_and_key_dispatch_is_valid_js() {
        let req: RpcRequest = serde_json::from_str(
            r#"{"id":7,"method":"navigate","params":{"url":"https://example.com"}}"#,
        )
        .expect("valid rpc request");
        assert_eq!(req.id, 7);
        assert_eq!(req.method, "navigate");

        let resp = RpcResponse::ok(7, serde_json::json!({"url": "https://example.com"}));
        let line = serde_json::to_string(&resp).expect("serialize");
        assert!(!line.contains('\n'));
        assert!(line.contains("\"ok\":true"));

        let (_, _, kc, gdk, hw) = map_key_descriptor("Enter");
        assert_eq!(kc, 13);
        assert_eq!(gdk, 0xff0d);
        assert_eq!(hw, 36);

        let (_, _, a_kc, a_gdk, a_hw) = map_key_descriptor("a");
        assert_eq!(a_kc, b'A' as u32);
        assert_eq!(a_gdk, b'a' as u32);
        assert_eq!(a_hw, 38);

        let js = build_key_dispatch_js("Enter", 0);
        assert!(js.contains("\"Enter\""));
        assert!(js.contains("requestSubmit"));
    }
}
