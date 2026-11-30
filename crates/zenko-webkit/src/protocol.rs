//! Strictly framed 1-line NDJSON RPC protocol between `zenko-browser::WebKitBackend`
//! and the native `zenko-webkit` sidecar process (zero open ports, stdin/stdout pipe only).

use serde::{Deserialize, Serialize};
use serde_json::Value;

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
}

/// Maps common logical key names to `(key, code, keyCode)` descriptors for DOM `KeyboardEvent`.
pub fn map_key_descriptor(raw: &str) -> (&str, &str, u32) {
    match raw.trim() {
        "Enter" | "enter" | "Return" => ("Enter", "Enter", 13),
        "Escape" | "escape" | "Esc" => ("Escape", "Escape", 27),
        "Tab" | "tab" => ("Tab", "Tab", 9),
        "Backspace" | "backspace" => ("Backspace", "Backspace", 8),
        "Delete" | "delete" => ("Delete", "Delete", 46),
        "ArrowDown" | "Down" => ("ArrowDown", "ArrowDown", 40),
        "ArrowUp" | "Up" => ("ArrowUp", "ArrowUp", 38),
        "ArrowLeft" | "Left" => ("ArrowLeft", "ArrowLeft", 37),
        "ArrowRight" | "Right" => ("ArrowRight", "ArrowRight", 39),
        "PageDown" => ("PageDown", "PageDown", 34),
        "PageUp" => ("PageUp", "PageUp", 33),
        "Home" => ("Home", "Home", 36),
        "End" => ("End", "End", 35),
        "Space" | " " => (" ", "Space", 32),
        other => (other, other, 0),
    }
}

/// Builds a safe JS snippet that dispatches realistic keyboard events on the active element.
pub fn build_key_dispatch_js(key: &str, modifiers: u8) -> String {
    let (k, code, key_code) = map_key_descriptor(key);
    let k_json = serde_json::to_string(k).unwrap_or_else(|_| "\"\"".into());
    let code_json = serde_json::to_string(code).unwrap_or_else(|_| "\"\"".into());
    let alt = (modifiers & 1) != 0;
    let ctrl = (modifiers & 2) != 0;
    let meta = (modifiers & 4) != 0;
    let shift = (modifiers & 8) != 0;
    format!(
        "(() => {{\
            const el = document.activeElement || document.body || document.documentElement;\
            const opts = {{ key: {k_json}, code: {code_json}, keyCode: {key_code}, which: {key_code}, \
                altKey: {alt}, ctrlKey: {ctrl}, metaKey: {meta}, shiftKey: {shift}, bubbles: true, cancelable: true }};\
            el.dispatchEvent(new KeyboardEvent('keydown', opts));\
            el.dispatchEvent(new KeyboardEvent('keypress', opts));\
            if ({key_code} === 13) {{\
                if (el && el.form && typeof el.form.requestSubmit === 'function') {{\
                    try {{ el.form.requestSubmit(); }} catch (_) {{}}\
                }} else if (el && (el.tagName === 'A' || el.tagName === 'BUTTON')) {{\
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
        let req: RpcRequest =
            serde_json::from_str(r#"{"id":7,"method":"navigate","params":{"url":"https://example.com"}}"#)
                .expect("valid rpc request");
        assert_eq!(req.id, 7);
        assert_eq!(req.method, "navigate");

        let resp = RpcResponse::ok(7, serde_json::json!({"url": "https://example.com"}));
        let line = serde_json::to_string(&resp).expect("serialize");
        assert!(!line.contains('\n'));
        assert!(line.contains("\"ok\":true"));

        let js = build_key_dispatch_js("Enter", 0);
        assert!(js.contains("\"Enter\""));
        assert!(js.contains("requestSubmit"));
    }
}
