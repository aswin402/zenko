//! Native C++ WebKit2GTK `WebKitUserContentFilterStore` ad/tracker, cosmetic, and headless
//! asset-diet filter compiler with persistent bytecode caching in `<profile_dir>/webkit_filters/`.
//! Pre-compiled filters load directly off disk in ~1ms on startup so ads, trackers, and
//! headless fonts/media are blocked at WebKit's native network boundary before request #1.

#![cfg(target_os = "linux")]

use crate::ffi::{GError, WebKitApi};
use libc::c_void;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::ptr;
use zenko_core::{
    ZBROWSER_CONTENT_FILTER_YOUTUBE_EXEMPT_DOMAINS, ZBROWSER_COSMETIC_AD_SELECTORS,
    ZBROWSER_TRACKER_DOMAINS, ZBROWSER_WEBKIT_CONTENT_FILTER_DIR_NAME,
    ZBROWSER_WEBKIT_CONTENT_FILTER_ID, ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX,
    ZBROWSER_WEBKIT_HEADLESS_ASSET_FILTER_ID, ZBROWSER_WEBKIT_HEADLESS_BLOCKED_RESOURCE_TYPES,
    ZBROWSER_YOUTUBE_ANTI_ADBLOCK_SENSITIVE_DOMAINS,
};

/// Deterministic 64-bit FNV-1a hex digest used to version cached WebKit filter bytecode.
pub fn fnv1a64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Builds a WebKit Content Blocker JSON rule array from centralized `ZBROWSER_TRACKER_DOMAINS`
/// (network-level `block`) plus `ZBROWSER_COSMETIC_AD_SELECTORS` (native C++ `css-display-none`).
/// WebKit's compiler forbids `|` disjunctions in `url-filter`, so each host rule uses a strict
/// character-class terminator (`[:/]`) matching normalized HTTP(S) URIs.
pub fn build_tracker_filter_rules_json() -> String {
    let mut rules: Vec<serde_json::Value> = ZBROWSER_TRACKER_DOMAINS
        .iter()
        .map(|domain| {
            let escaped = domain.replace('.', "\\.");
            let mut trigger = json!({
                "url-filter": format!("^https?://([^/]+\\.)?{escaped}[:/]"),
                "load-type": ["third-party"],
            });
            if ZBROWSER_YOUTUBE_ANTI_ADBLOCK_SENSITIVE_DOMAINS.contains(domain)
                && let Some(obj) = trigger.as_object_mut()
            {
                obj.insert(
                    "unless-domain".into(),
                    json!(ZBROWSER_CONTENT_FILTER_YOUTUBE_EXEMPT_DOMAINS),
                );
            }
            json!({
                "trigger": trigger,
                "action": {
                    "type": "block",
                }
            })
        })
        .collect();
    if !ZBROWSER_COSMETIC_AD_SELECTORS.is_empty() {
        rules.push(json!({
            "trigger": {
                "url-filter": ".*",
                "unless-domain": ZBROWSER_CONTENT_FILTER_YOUTUBE_EXEMPT_DOMAINS,
            },
            "action": {
                "type": "css-display-none",
                "selector": ZBROWSER_COSMETIC_AD_SELECTORS.join(", "),
            }
        }));
    }
    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".into())
}

/// Builds a native C++ WebKit network filter for headless mode (Obscura-inspired asset diet)
/// blocking web fonts and background media (plus images when `block_images` is true) before download.
pub fn build_headless_asset_filter_rules_json(block_images: bool) -> String {
    let mut types: Vec<&str> = ZBROWSER_WEBKIT_HEADLESS_BLOCKED_RESOURCE_TYPES.to_vec();
    if block_images && !types.contains(&"image") {
        types.push("image");
    }
    let rules = vec![json!({
        "trigger": {
            "url-filter": "^https?://",
            "resource-type": types,
        },
        "action": {
            "type": "block",
        }
    })];
    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".into())
}

pub fn tracker_filter_spec() -> (String, String) {
    let rules = build_tracker_filter_rules_json();
    let id = format!(
        "{ZBROWSER_WEBKIT_CONTENT_FILTER_ID}-{}",
        fnv1a64_hex(rules.as_bytes())
    );
    (id, rules)
}

pub fn headless_asset_filter_spec(block_images: bool) -> (String, String) {
    let rules = build_headless_asset_filter_rules_json(block_images);
    let id = format!(
        "{ZBROWSER_WEBKIT_HEADLESS_ASSET_FILTER_ID}-{}",
        fnv1a64_hex(rules.as_bytes())
    );
    (id, rules)
}

/// Removes orphaned legacy `zenko-webkit-ucf-<pid>` temp directories whose owning process has exited.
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
        let alive = Path::new(&format!("/proc/{pid}")).exists();
        if !alive {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Creates a persistent `WebKitUserContentFilterStore` inside `<profile_dir>/webkit_filters/`
/// so compiled DFA bytecode reloads in ~1ms on subsequent launches (falls back to temp dir if needed).
/// Returns `(store_ptr, dir_opt, remove_on_exit)`.
pub fn create_filter_store(api: &WebKitApi, profile_dir: &Path) -> (*mut c_void, Option<PathBuf>, bool) {
    let Some(new_store) = api.webkit_user_content_filter_store_new else {
        return (ptr::null_mut(), None, false);
    };
    cleanup_stale_filter_dirs();
    let persistent_dir = profile_dir.join(ZBROWSER_WEBKIT_CONTENT_FILTER_DIR_NAME);
    let (dir, ephemeral) = match std::fs::create_dir_all(&persistent_dir) {
        Ok(()) => (persistent_dir, false),
        Err(_) => {
            let fallback = std::env::temp_dir().join(format!(
                "{}{}",
                ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX,
                std::process::id()
            ));
            if std::fs::create_dir_all(&fallback).is_err() {
                return (ptr::null_mut(), None, false);
            }
            (fallback, true)
        }
    };
    let c_dir = WebKitApi::cstring(&dir.to_string_lossy());
    let store = unsafe { new_store(c_dir.as_ptr()) };
    match store.is_null() {
        true => {
            if ephemeral {
                let _ = std::fs::remove_dir_all(&dir);
            }
            (ptr::null_mut(), None, false)
        }
        false => (store, Some(dir), ephemeral),
    }
}

struct FilterLoadCtx {
    api: WebKitApi,
    store: *mut c_void,
    filter_id: String,
    rules_json: String,
    on_ready: fn(*mut c_void),
}

fn save_filter_from_ctx(ctx: Box<FilterLoadCtx>) {
    let (Some(g_bytes_new), Some(g_bytes_unref), Some(store_save)) = (
        ctx.api.g_bytes_new,
        ctx.api.g_bytes_unref,
        ctx.api.webkit_user_content_filter_store_save,
    ) else {
        return;
    };
    let c_id = WebKitApi::cstring(&ctx.filter_id);
    let store = ctx.store;
    let bytes = unsafe {
        g_bytes_new(
            ctx.rules_json.as_ptr().cast::<c_void>(),
            ctx.rules_json.len(),
        )
    };
    if bytes.is_null() {
        return;
    }
    let ptr = Box::into_raw(ctx) as *mut c_void;
    unsafe {
        store_save(
            store,
            c_id.as_ptr(),
            bytes,
            ptr::null_mut(),
            on_filter_saved,
            ptr,
        );
        g_bytes_unref(bytes);
    }
}

extern "C" fn on_filter_loaded(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut FilterLoadCtx) };
    if let Some(load_finish) = ctx.api.webkit_user_content_filter_store_load_finish {
        let mut err: *mut GError = ptr::null_mut();
        let filter = unsafe { load_finish(source_obj, res, &mut err) };
        if !err.is_null() {
            let _ = unsafe { ctx.api.take_gerror(err) };
        }
        if !filter.is_null() {
            (ctx.on_ready)(filter);
            return;
        }
    }
    // Cache miss or schema update: compile and persist into the store for future launches.
    save_filter_from_ctx(ctx);
}

extern "C" fn on_filter_saved(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut FilterLoadCtx) };
    let Some(save_finish) = ctx.api.webkit_user_content_filter_store_save_finish else {
        return;
    };
    let mut err: *mut GError = ptr::null_mut();
    let filter = unsafe { save_finish(source_obj, res, &mut err) };
    if !err.is_null() {
        let _ = unsafe { ctx.api.take_gerror(err) };
        return;
    }
    if !filter.is_null() {
        (ctx.on_ready)(filter);
    }
}

/// Loads a pre-compiled filter off disk if present (`~1ms`), compiling and persisting it only on cache miss.
pub fn load_or_compile_filter_async(
    api: &WebKitApi,
    store: *mut c_void,
    filter_id: String,
    rules_json: String,
    on_ready: fn(*mut c_void),
) {
    if store.is_null() {
        return;
    }
    let ctx = Box::new(FilterLoadCtx {
        api: *api,
        store,
        filter_id,
        rules_json,
        on_ready,
    });
    if let (Some(store_load), Some(_)) = (
        api.webkit_user_content_filter_store_load,
        api.webkit_user_content_filter_store_load_finish,
    ) {
        let c_id = WebKitApi::cstring(&ctx.filter_id);
        let ptr = Box::into_raw(ctx) as *mut c_void;
        unsafe {
            store_load(store, c_id.as_ptr(), ptr::null_mut(), on_filter_loaded, ptr);
        }
    } else {
        save_filter_from_ctx(ctx);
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
        assert_eq!(arr.len(), ZBROWSER_TRACKER_DOMAINS.len() + 1);
        assert_eq!(arr[0]["action"]["type"], "block");
        assert_eq!(arr[0]["trigger"]["load-type"][0], "third-party");
        let last = arr.last().expect("cosmetic rule");
        assert_eq!(last["action"]["type"], "css-display-none");
        assert!(last["action"]["selector"]
            .as_str()
            .is_some_and(|s| s.contains("ytd-ad-slot-renderer")));
        assert!(last["trigger"]["unless-domain"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == "*youtube.com")));
        let dbl = arr
            .iter()
            .find(|r| {
                r["trigger"]["url-filter"]
                    .as_str()
                    .is_some_and(|u| u.contains("doubleclick\\.net"))
            })
            .expect("doubleclick rule");
        assert!(dbl["trigger"]["unless-domain"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == "*youtube.com")));
    }

    #[test]
    fn headless_asset_filter_blocks_fonts_media_and_optional_images() {
        let raw = build_headless_asset_filter_rules_json(true);
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let types = parsed[0]["trigger"]["resource-type"]
            .as_array()
            .expect("resource-type array");
        assert!(types.iter().any(|v| v == "font"));
        assert!(types.iter().any(|v| v == "media"));
        assert!(types.iter().any(|v| v == "image"));
    }
}
