//! Native C++ WebKit2GTK `WebKitUserContentFilterStore` ad/tracker rule compiler.
//! Compiles `ZBROWSER_TRACKER_DOMAINS` into WebKit bytecode so ad/tracker requests are
//! dropped inside WebKit's native network layer before JS/video/ads ever allocate memory.

#![cfg(target_os = "linux")]

use crate::ffi::{GAsyncReadyCallback, WebKitApi};
use libc::c_void;
use serde_json::json;
use std::path::PathBuf;
use std::ptr;
use zenko_core::{
    ZBROWSER_TRACKER_DOMAINS, ZBROWSER_WEBKIT_CONTENT_FILTER_ID,
    ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX,
};

/// Builds a WebKit Content Blocker JSON rule array from declarative `ZBROWSER_TRACKER_DOMAINS`.
/// WebKit's native content-blocker compiler intentionally forbids `|` disjunctions in `url-filter`,
/// so each host rule uses a strict character-class terminator (`[:/]`) matching normalized HTTP(S) URIs.
pub fn build_tracker_filter_rules_json() -> String {
    let rules: Vec<serde_json::Value> = ZBROWSER_TRACKER_DOMAINS
        .iter()
        .map(|domain| {
            let escaped = domain.replace('.', "\\.");
            json!({
                "trigger": {
                    "url-filter": format!("^https?://([^/]+\\.)?{escaped}[:/]"),
                    "load-type": ["third-party"],
                },
                "action": {
                    "type": "block",
                }
            })
        })
        .collect();
    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".into())
}

/// Removes orphaned `zenko-webkit-ucf-<pid>` directories whose owning process has exited.
pub fn cleanup_stale_filter_dirs() {
    let tmp = std::env::temp_dir();
    let Ok(entries) = std::fs::read_dir(&tmp) else {
        return;
    };
    let my_pid = std::process::id();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(pid_str) = name_str.strip_prefix(ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX) else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let alive = std::path::Path::new(&format!("/proc/{pid}")).exists();
        if !alive {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Creates a per-process `WebKitUserContentFilterStore` in the system temp dir.
pub fn create_filter_store(api: &WebKitApi) -> (*mut c_void, Option<PathBuf>) {
    let Some(new_store) = api.webkit_user_content_filter_store_new else {
        return (ptr::null_mut(), None);
    };
    cleanup_stale_filter_dirs();
    let dir = std::env::temp_dir().join(format!(
        "{}{}",
        ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX,
        std::process::id()
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        return (ptr::null_mut(), None);
    }
    let c_dir = WebKitApi::cstring(&dir.to_string_lossy());
    let store = unsafe { new_store(c_dir.as_ptr()) };
    match store.is_null() {
        true => {
            let _ = std::fs::remove_dir_all(&dir);
            (ptr::null_mut(), None)
        }
        false => (store, Some(dir)),
    }
}

/// Starts asynchronous compilation of the tracker content filter bytecode into `store`.
pub fn compile_tracker_filter_async(
    api: &WebKitApi,
    store: *mut c_void,
    on_compiled: GAsyncReadyCallback,
    user_data: *mut c_void,
) {
    if store.is_null() {
        return;
    }
    let (Some(g_bytes_new), Some(g_bytes_unref), Some(store_save)) = (
        api.g_bytes_new,
        api.g_bytes_unref,
        api.webkit_user_content_filter_store_save,
    ) else {
        return;
    };
    let rules_json = build_tracker_filter_rules_json();
    let c_id = WebKitApi::cstring(ZBROWSER_WEBKIT_CONTENT_FILTER_ID);
    unsafe {
        let bytes = g_bytes_new(rules_json.as_ptr().cast::<c_void>(), rules_json.len());
        if bytes.is_null() {
            return;
        }
        store_save(
            store,
            c_id.as_ptr(),
            bytes,
            ptr::null_mut(),
            on_compiled,
            user_data,
        );
        g_bytes_unref(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_filter_rules_compile_to_valid_webkit_blocker_json() {
        let raw = build_tracker_filter_rules_json();
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let arr = parsed.as_array().expect("rule array");
        assert_eq!(arr.len(), ZBROWSER_TRACKER_DOMAINS.len());
        assert_eq!(arr[0]["action"]["type"], "block");
        assert_eq!(arr[0]["trigger"]["load-type"][0], "third-party");
    }
}
