//! Event-driven GTK3 + WebKit2GTK-4.1 browser engine running on the GTK main thread.
//! Communicates with the parent `zenko-browser` via 1-line NDJSON over stdin/stdout.
//!
//! Architecture highlights:
//! - Offscreen-first headless (`GtkOffscreenWindow`) with zero-state-loss in-place
//!   `set_window_mode` reparenting into a themed GTK3 GUI window (no process restart).
//! - Deterministic zero-LLVM 2D Cairo pipeline + scoped EGL bypass + exact 96 DPI lock.
//! - Native C++ `WebKitUserContentFilterStore` ad/tracker blocking (`--block-trackers`).
//! - Ephemeral `WebKitWebsiteDataManager` + `WebKitWebContext` per `isolated` Space tab.
//! - Authentic `GDK_FOCUS_CHANGE` + `GdkEventKey` / `GdkEventButton` input synthesis.
//! - Zero-reparse lazy bridge eval (trusts `DOCUMENT_START` `WebKitUserScript` instead of
//!   re-sending 120 KB on every RPC) + cross-origin memory recycling.

#![cfg(target_os = "linux")]

use crate::chrome::{
    ChromeHandles, apply_theme_css, attach_minimal_chrome, focus_url_bar, hide_find_bar,
    hide_vault_prompt, is_find_bar_visible, is_vault_bar_visible, make_clean_tab_title,
    normalize_human_url_input_with_engine, refresh_url_autocomplete, set_widget_name,
    show_find_bar, show_vault_prompt, update_bookmark_star, update_download_pill,
    update_header_progress, update_header_title,
};
use crate::start_page::{collect_url_autocomplete_entries, render_start_page_html};
use crate::content_filter::{
    create_filter_store, headless_asset_filter_spec, load_or_compile_filter_async,
    tracker_filter_spec,
};
use crate::ffi::{
    CAIRO_FORMAT_ARGB32, CAIRO_STATUS_SUCCESS, G_PRIORITY_DEFAULT, G_SOURCE_CONTINUE,
    G_SOURCE_REMOVE, GBoolean, GDK_CONTROL_MASK, GDK_MOD1_MASK, GDK_SHIFT_MASK, GError,
    GTK_WINDOW_TOPLEVEL, GdkEventKey, GdkRGBA, WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
    WEBKIT_CACHE_MODEL_WEB_BROWSER, WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE,
    WEBKIT_COOKIE_POLICY_ACCEPT_ALWAYS, WEBKIT_FIND_OPTIONS_CASE_INSENSITIVE,
    WEBKIT_FIND_OPTIONS_WRAP_AROUND, WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS,
    WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER, WEBKIT_HARDWARE_ACCELERATION_POLICY_ON_DEMAND,
    WEBKIT_LOAD_FINISHED,
    WEBKIT_SCRIPT_DIALOG_ALERT, WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM,
    WEBKIT_SCRIPT_DIALOG_CONFIRM, WEBKIT_SCRIPT_DIALOG_PROMPT, WEBKIT_SNAPSHOT_OPTIONS_NONE,
    WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT, WEBKIT_SNAPSHOT_REGION_VISIBLE,
    WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES, WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START,
    WEBKIT_WEBSITE_DATA_MEMORY_CACHE, WebKitApi,
};
use crate::input::{
    apply_webkit_focus_state, synthesize_gdk_click, synthesize_gdk_drag, synthesize_gdk_key,
    synthesize_gdk_motion,
};
use crate::protocol::{RpcRequest, RpcResponse, SidecarTab, build_key_dispatch_js};
use base64::Engine;
use libc::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;
use zenko_core::{
    BrowserBookmark, BrowserThemeColors, SavedLoginMeta, SecretVault, ZBROWSER_BOOKMARKS_FILENAME,
    ZBROWSER_BRIDGE_VERSION, ZBROWSER_CLOSED_TABS_MAX, ZBROWSER_LAST_SESSION_FILENAME,
    ZBROWSER_LOGIN_NEVER_FILENAME, ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_START_PAGE_URI,
    ZBROWSER_VAULT_ENC_FILENAME, ZBROWSER_VAULT_KEY_FILENAME, ZBROWSER_VAULT_LOGIN_KEY_PREFIX,
    ZBROWSER_VAULT_MSG_HANDLER, ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB,
    ZBROWSER_WEBKIT_DEFAULT_DPI, ZBROWSER_WEBKIT_DEFAULT_USER_AGENT,
    ZBROWSER_WEBKIT_DISABLE_GPU_ENV, ZBROWSER_WEBKIT_DPI_PANGO_SCALE,
    ZBROWSER_WEBKIT_ENABLE_WEBGL_ENV, ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB,
    ZBROWSER_WEBKIT_MAX_AUTO_RELOAD_ON_CRASH, ZBROWSER_WEBKIT_NAV_COMMIT_SETTLE_MS,
    ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES, ZBROWSER_WEBKIT_NAV_SETTLE_MS,
    ZBROWSER_WEBKIT_RAM_CONSERVATIVE_GUI,
    ZBROWSER_WEBKIT_RAM_CONSERVATIVE_HEADLESS, ZBROWSER_WEBKIT_RAM_LIMIT_MB,
    ZBROWSER_WEBKIT_RAM_POLL_SECS_GUI, ZBROWSER_WEBKIT_RAM_POLL_SECS_HEADLESS,
    ZBROWSER_WEBKIT_RAM_STRICT_GUI, ZBROWSER_WEBKIT_RAM_STRICT_HEADLESS,
    ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV, parse_hex_rgb, write_owner_only_atomic,
};

const ZBROWSER_BRIDGE_JS: &str = include_str!("../../zenko-browser/src/bridge.js");

pub struct SidecarLaunchConfig {
    pub gui: bool,
    pub standalone: bool,
    pub profile_dir: PathBuf,
    pub data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub ipc_socket_path: Option<PathBuf>,
    pub initial_urls: Vec<String>,
    pub width: i32,
    pub height: i32,
    pub block_images: bool,
    pub block_trackers: bool,
    pub mute_audio: bool,
    pub no_focus_steal: bool,
    pub search_engine: String,
    pub remember_sessions: bool,
    pub restore_session: bool,
    pub debug_logging: bool,
    pub theme: BrowserThemeColors,
}

struct TabEntry {
    id: String,
    view: *mut c_void,
    isolated: bool,
    ephemeral_context: *mut c_void,
    ephemeral_ucm: *mut c_void,
    ephemeral_cookie_manager: *mut c_void,
    last_origin: String,
    last_tab_label: String,
}

struct PendingScriptDialog {
    ptr: *mut c_void,
    dialog_type: String,
    message: String,
    url: String,
}

#[derive(Clone)]
struct TrackedDownload {
    id: String,
    url: String,
    filename: String,
    saved_path: String,
    received_bytes: u64,
    state: String,
}

struct PendingVaultLogin {
    url: String,
    domain: String,
    username: String,
    password: String,
}

struct EngineState {
    api: WebKitApi,
    gui: bool,
    standalone: bool,
    full_render_override: bool,
    webgl: bool,
    disable_gpu: bool,
    block_images: bool,
    block_trackers: bool,
    mute_audio: bool,
    no_focus_steal: bool,
    viewport_width: i32,
    viewport_height: i32,
    web_process_crash_count: u8,
    data_dir: PathBuf,
    downloads_dir: PathBuf,
    search_engine: String,
    remember_sessions: bool,
    restore_session: bool,
    debug_logging: bool,
    window: *mut c_void,
    window_destroy_hid: c_ulong,
    notebook: *mut c_void,
    website_data_manager: *mut c_void,
    web_context: *mut c_void,
    cookie_manager: *mut c_void,
    user_content: *mut c_void,
    settings: *mut c_void,
    filter_store: *mut c_void,
    filter_store_dir: Option<PathBuf>,
    filter_store_ephemeral: bool,
    compiled_filter: *mut c_void,
    headless_asset_filter: *mut c_void,
    headless_asset_filter_id: String,
    chrome: ChromeHandles,
    last_header_key: String,
    theme: BrowserThemeColors,
    overlay_config_json: Option<String>,
    devtools_open: bool,
    tabs: Vec<TabEntry>,
    active_idx: usize,
    next_tab_seq: u64,
    next_dl_seq: u64,
    pending_dialog: Option<PendingScriptDialog>,
    pending_vault_login: Option<PendingVaultLogin>,
    downloads: Vec<TrackedDownload>,
    closed_tabs: Vec<String>,
}

fn send_json_line(val: &Value) {
    crate::ipc::send_stdout_line(val);
}

fn send_json_event(val: Value) {
    crate::ipc::broadcast_event(val);
}

fn send_response(resp: RpcResponse) {
    crate::ipc::send_rpc_response(resp);
}

thread_local! {
    static ENGINE: RefCell<Option<EngineState>> = const { RefCell::new(None) };
}

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Returns `true` when GTK is initialized against an X11 / XWayland display where
/// `GtkOffscreenWindow` supports WebKit2GTK 2.52+ compositing without GL context aborts.
fn is_x11_gdk_backend() -> bool {
    std::env::var("GDK_BACKEND")
        .map(|v| v.trim().eq_ignore_ascii_case("x11"))
        .unwrap_or_else(|_| {
            std::env::var_os("WAYLAND_DISPLAY").is_none()
                && std::env::var_os("DISPLAY").is_some()
        })
}

/// Extracts `scheme://authority` origin from an HTTP(S) URL without regex.
fn extract_http_origin(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    (!authority.is_empty()).then(|| format!("{scheme}{}", authority.to_ascii_lowercase()))
}

/// Measures aggregate PSS (MiB) across `zenko-webkit` and its direct WebKit child processes
/// using `/proc/<pid>/task/*/children` (reads ~3–6 files in <0.2ms instead of scanning every OS PID).
fn measure_self_tree_pss_mb() -> u64 {
    let root_pid = std::process::id();
    let mut queue = std::collections::VecDeque::from([root_pid]);
    let mut visited = std::collections::HashSet::new();
    let mut total_kb: u64 = 0;
    while let Some(pid) = queue.pop_front() {
        if !visited.insert(pid) {
            continue;
        }
        if let Ok(rollup) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
            for line in rollup.lines() {
                if let Some(rest) = line.strip_prefix("Pss:") {
                    if let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                    {
                        total_kb = total_kb.saturating_add(kb);
                    }
                    break;
                }
            }
        }
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for task_ent in tasks.flatten() {
                let children_path = task_ent.path().join("children");
                if let Ok(raw) = std::fs::read_to_string(&children_path) {
                    for tok in raw.split_whitespace() {
                        if let Ok(child_pid) = tok.parse::<u32>()
                            && !visited.contains(&child_pid)
                        {
                            queue.push_back(child_pid);
                        }
                    }
                }
            }
        }
    }
    total_kb / 1024
}

fn is_url_bookmarked(data_dir: &std::path::Path, url: &str) -> bool {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return false;
    }
    let path = data_dir.join(ZBROWSER_BOOKMARKS_FILENAME);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    serde_json::from_str::<Vec<BrowserBookmark>>(&raw)
        .map(|list| list.iter().any(|b| b.url.eq_ignore_ascii_case(trimmed)))
        .unwrap_or(false)
}

fn toggle_active_tab_bookmark(state: &mut EngineState) {
    let Some(view) = state.active_view() else {
        return;
    };
    let (url, title) = state.tab_url_and_title(view);
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }
    let path = state.data_dir.join(ZBROWSER_BOOKMARKS_FILENAME);
    let mut list: Vec<BrowserBookmark> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let now_bookmarked = if let Some(pos) = list.iter().position(|b| b.url.eq_ignore_ascii_case(trimmed)) {
        list.remove(pos);
        false
    } else {
        let clean_title = match title.trim().is_empty() {
            true => make_clean_tab_title("", trimmed),
            false => title.trim().to_string(),
        };
        list.insert(
            0,
            BrowserBookmark {
                id: format!("bm_{}", zenko_core::new_id()),
                title: clean_title,
                url: trimmed.to_string(),
                folder: String::new(),
                tags: Vec::new(),
                created_at: format!("{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)),
            },
        );
        true
    };
    if std::fs::create_dir_all(&state.data_dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
    {
        let _ = write_owner_only_atomic(&path, &bytes);
    }
    update_bookmark_star(&state.api, &state.chrome, now_bookmarked);
    state.refresh_autocomplete();
    send_json_event(json!({
        "event": "bookmark_toggled",
        "bookmarked": now_bookmarked,
        "url": trimmed,
        "title": title,
    }));
}

fn on_chrome_find_change(query: &str) {
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        state.run_find_query(query);
    });
}

fn format_download_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", (bytes as f64) / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}

fn on_chrome_nav_action(action: &'static str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match action {
            "new_tab" => {
                state.create_tab(None, false);
                if state.gui {
                    state.load_start_page_on_active();
                }
                focus_url_bar(&state.api, &state.chrome);
                return;
            }
            "bookmark" => {
                toggle_active_tab_bookmark(state);
                return;
            }
            "find_next" => {
                state.find_step(true);
                return;
            }
            "find_prev" => {
                state.find_step(false);
                return;
            }
            "find_close" => {
                state.close_find_bar();
                return;
            }
            "download_dismiss" => {
                update_download_pill(&state.api, &state.chrome, None);
                return;
            }
            "vault_save" => {
                state.commit_pending_vault_login();
                return;
            }
            "vault_never" => {
                state.never_save_pending_vault_domain();
                return;
            }
            "vault_dismiss" => {
                state.pending_vault_login = None;
                hide_vault_prompt(&state.api, &state.chrome);
                return;
            }
            _ => {}
        }
        let Some(view) = state.active_view() else {
            return;
        };
        unsafe {
            match action {
                "back" => {
                    if (state.api.webkit_web_view_can_go_back)(view) != 0 {
                        (state.api.webkit_web_view_go_back)(view);
                    }
                }
                "forward" => {
                    if (state.api.webkit_web_view_can_go_forward)(view) != 0 {
                        (state.api.webkit_web_view_go_forward)(view);
                    }
                }
                "reload" => (state.api.webkit_web_view_reload)(view),
                "devtools" => {
                    state.toggle_devtools(None);
                }
                _ => {}
            }
        }
    });
}

fn on_chrome_url_submit(raw: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let Some(target_url) = normalize_human_url_input_with_engine(raw, &state.search_engine) else {
            return;
        };
        if target_url == ZBROWSER_START_PAGE_URI {
            state.load_start_page_on_active();
            return;
        }
        let Some(view) = state.active_view() else {
            return;
        };
        let c_url = WebKitApi::cstring(&target_url);
        unsafe {
            (state.api.webkit_web_view_load_uri)(view, c_url.as_ptr());
            if let Some(grab) = state.api.gtk_widget_grab_focus {
                grab(view);
            }
        }
    });
}

extern "C" fn on_view_progress_changed(view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui || state.active_view() != Some(view) {
            return;
        }
        if let Some(get_prog) = state.api.webkit_web_view_get_estimated_load_progress {
            let p = unsafe { get_prog(view) };
            update_header_progress(&state.api, &state.chrome, p);
        }
    });
}

extern "C" fn on_notebook_switch_page(
    _notebook: *mut c_void,
    _page: *mut c_void,
    page_num: c_uint,
    _user: *mut c_void,
) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let idx = page_num as usize;
        if idx < state.tabs.len() && state.active_idx != idx {
            state.active_idx = idx;
            state.last_header_key.clear();
            state.sync_active_header();
            if let Some(view) = state.active_view()
                && let Some(get_prog) = state.api.webkit_web_view_get_estimated_load_progress
            {
                let p = unsafe { get_prog(view) };
                update_header_progress(&state.api, &state.chrome, p);
            }
        }
    });
}

extern "C" fn on_window_key_press(
    _window: *mut c_void,
    event_ptr: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = unsafe { &*(event_ptr as *const GdkEventKey) };
    let ctrl = (ev.state & GDK_CONTROL_MASK) != 0;
    let alt = (ev.state & GDK_MOD1_MASK) != 0;
    let shift = (ev.state & GDK_SHIFT_MASK) != 0;
    let keyval = ev.keyval;

    // GDK keysyms: l/L, t/T, Shift+T, w/W, r/R, d/D, f/F, +, =, -, 0, F5, F6, F12, Left, Right, Escape
    let action: Option<&'static str> = match (ctrl, alt, shift, keyval) {
        (true, false, false, 0x006c | 0x004c) | (false, false, false, 0xffc3) => Some("focus_url"),
        (true, false, true, 0x0074 | 0x0054) => Some("reopen_closed_tab"),
        (true, false, false, 0x0074 | 0x0054) => Some("new_tab"),
        (true, false, false, 0x0077 | 0x0057) => Some("close_tab"),
        (true, false, false, 0x0072 | 0x0052) | (false, false, false, 0xffc2) => Some("reload"),
        (true, false, false, 0x0064 | 0x0044) => Some("bookmark"),
        (true, false, false, 0x0066 | 0x0046) => Some("find_open"),
        (false, true, false, 0xff51) => Some("back"),
        (false, true, false, 0xff53) => Some("forward"),
        (true, false, _, 0x002b | 0x003d | 0xffab) => Some("zoom_in"),
        (true, false, _, 0x002d | 0xffad) => Some("zoom_out"),
        (true, false, false, 0x0030 | 0xffb0) => Some("zoom_reset"),
        (false, false, false, 0xffc9) => Some("devtools"),
        (false, false, false, 0xff1b) => Some("escape"),
        _ => None,
    };
    let Some(act) = action else {
        return 0;
    };

    let mut handled = false;
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        match act {
            "focus_url" => {
                focus_url_bar(&state.api, &state.chrome);
                handled = true;
            }
            "new_tab" => {
                state.create_tab(None, false);
                state.load_start_page_on_active();
                focus_url_bar(&state.api, &state.chrome);
                handled = true;
            }
            "reopen_closed_tab" => {
                if let Some(url) = state.closed_tabs.pop() {
                    state.create_tab(Some(&url), false);
                }
                handled = true;
            }
            "close_tab" => {
                if let Some(view) = state.active_view() {
                    let (cur_u, _) = state.tab_url_and_title(view);
                    state.push_closed_tab(&cur_u);
                }
                if state.tabs.len() > 1 {
                    let idx = state.active_idx.min(state.tabs.len().saturating_sub(1));
                    let removed = state.tabs.remove(idx);
                    unsafe {
                        (state.api.gtk_notebook_remove_page)(state.notebook, idx as c_int);
                        if !removed.ephemeral_context.is_null() {
                            (state.api.g_object_unref)(removed.ephemeral_context);
                        }
                        if !removed.ephemeral_ucm.is_null() {
                            (state.api.g_object_unref)(removed.ephemeral_ucm);
                        }
                        if !removed.ephemeral_cookie_manager.is_null() {
                            (state.api.g_object_unref)(removed.ephemeral_cookie_manager);
                        }
                    }
                    state.active_idx = idx.min(state.tabs.len().saturating_sub(1));
                    unsafe {
                        (state.api.gtk_notebook_set_current_page)(
                            state.notebook,
                            state.active_idx as c_int,
                        );
                    }
                    state.last_header_key.clear();
                    state.sync_tab_bar_visibility();
                    state.sync_active_header();
                } else {
                    state.load_start_page_on_active();
                }
                handled = true;
            }
            "reload" => {
                if let Some(view) = state.active_view() {
                    unsafe { (state.api.webkit_web_view_reload)(view) };
                    handled = true;
                }
            }
            "back" => {
                if let Some(view) = state.active_view() {
                    unsafe {
                        if (state.api.webkit_web_view_can_go_back)(view) != 0 {
                            (state.api.webkit_web_view_go_back)(view);
                        }
                    }
                    handled = true;
                }
            }
            "forward" => {
                if let Some(view) = state.active_view() {
                    unsafe {
                        if (state.api.webkit_web_view_can_go_forward)(view) != 0 {
                            (state.api.webkit_web_view_go_forward)(view);
                        }
                    }
                    handled = true;
                }
            }
            "zoom_in" | "zoom_out" | "zoom_reset" => {
                if let (Some(view), Some(set_z)) =
                    (state.active_view(), state.api.webkit_web_view_set_zoom_level)
                {
                    let cur = state
                        .api
                        .webkit_web_view_get_zoom_level
                        .map(|f| unsafe { f(view) })
                        .unwrap_or(1.0);
                    let next = match act {
                        "zoom_in" => (cur + 0.1).min(2.5),
                        "zoom_out" => (cur - 0.1).max(0.5),
                        _ => 1.0,
                    };
                    unsafe { set_z(view, next) };
                    handled = true;
                }
            }
            "devtools" => {
                state.toggle_devtools(None);
                handled = true;
            }
            "bookmark" => {
                toggle_active_tab_bookmark(state);
                handled = true;
            }
            "find_open" => {
                show_find_bar(&state.api, &state.chrome);
                handled = true;
            }
            "escape" => {
                if is_find_bar_visible(&state.api, &state.chrome) {
                    state.close_find_bar();
                    handled = true;
                } else if is_vault_bar_visible(&state.api, &state.chrome) {
                    state.pending_vault_login = None;
                    hide_vault_prompt(&state.api, &state.chrome);
                    handled = true;
                } else if let (Some(view), Some(stop_fn)) =
                    (state.active_view(), state.api.webkit_web_view_stop_loading)
                    && unsafe { (state.api.webkit_web_view_is_loading)(view) != 0 }
                {
                    unsafe { stop_fn(view) };
                    update_header_progress(&state.api, &state.chrome, 0.0);
                    handled = true;
                }
            }
            _ => {}
        }
    });
    i32::from(handled)
}

extern "C" fn on_view_title_changed(view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let (url, title) = state.tab_url_and_title(view);
        let label = make_clean_tab_title(&title, &url);
        let label_changed = state
            .tabs
            .iter_mut()
            .find(|t| t.view == view)
            .is_none_or(|t| {
                if t.last_tab_label == label {
                    false
                } else {
                    t.last_tab_label = label.clone();
                    true
                }
            });
        if label_changed
            && let Some(set_tab) = state.api.gtk_notebook_set_tab_label_text
        {
            let c = WebKitApi::cstring(&label);
            unsafe { set_tab(state.notebook, view, c.as_ptr()) };
        }
        if state.active_view() == Some(view) {
            let header_key = format!("{title}\0{url}");
            if state.last_header_key != header_key {
                state.last_header_key = header_key;
                update_header_title(&state.api, &state.chrome, &title, &url);
                update_bookmark_star(
                    &state.api,
                    &state.chrome,
                    is_url_bookmarked(&state.data_dir, &url),
                );
            }
        }
    });
}

extern "C" fn on_overlay_reinject_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let api = unsafe { *Box::from_raw(user_data as *mut WebKitApi) };
    let mut err: *mut GError = ptr::null_mut();
    let val = unsafe {
        (api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { api.take_gerror(err) };
    }
    if !val.is_null() {
        unsafe { (api.g_object_unref)(val) };
    }
}

/// Lightweight fire-and-forget bridge call: trusts the `DOCUMENT_START` `WebKitUserScript`
/// instead of re-embedding 120 KB of `bridge.js` on every overlay sync.
fn fire_and_forget_js(api: WebKitApi, view: *mut c_void, expr: &str) {
    let wrapped = format!(
        "if (window.__zbrowser && window.__zbrowser.__v === {ZBROWSER_BRIDGE_VERSION}) {{ return await (\n{expr}\n); }} return null;"
    );
    let c_body = WebKitApi::cstring(&wrapped);
    let ctx = Box::new(api);
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_overlay_reinject_done,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

/// Emits a structured NDJSON event when a WebKit renderer subprocess crashes or OOMs,
/// and triggers a bounded automatic reload when an HTTP(S) tab was active.
extern "C" fn on_web_process_terminated(
    view: *mut c_void,
    reason: c_int,
    _user: *mut c_void,
) {
    let reason_str = match reason {
        0 => "crashed",
        1 => "exceeded_memory_limit",
        2 => "terminated_by_api",
        _ => "unknown",
    };
    let mut reloaded = false;
    let mut url = String::new();
    // `reason == 2` (`terminated_by_api`) fires synchronously inside `webkit_web_view_terminate_web_process`
    // while `handle_rpc` already holds a mutable borrow on `ENGINE`; use `try_borrow_mut` cleanly.
    if reason != 2 {
        ENGINE.with(|cell| {
            let Ok(mut borrow) = cell.try_borrow_mut() else {
                return;
            };
            let Some(state) = borrow.as_mut() else {
                return;
            };
            url = unsafe { WebKitApi::cstr_to_string((state.api.webkit_web_view_get_uri)(view)) };
            let recoverable_url = url.starts_with("http://") || url.starts_with("https://");
            if recoverable_url
                && state.web_process_crash_count < ZBROWSER_WEBKIT_MAX_AUTO_RELOAD_ON_CRASH
            {
                state.web_process_crash_count = state.web_process_crash_count.saturating_add(1);
                unsafe { (state.api.webkit_web_view_reload)(view) };
                reloaded = true;
            }
        });
    }
    send_json_line(&json!({
        "event": "web_process_terminated",
        "reason": reason_str,
        "code": reason,
        "url": url,
        "auto_reloaded": reloaded,
    }));
}

/// Automatically re-applies the active overlay whenever any document finishes loading in GUI mode,
/// resets crash-recovery counters, and trims glibc heap arenas.
extern "C" fn on_view_load_overlay_sync(
    view: *mut c_void,
    load_event: c_int,
    _user: *mut c_void,
) {
    if load_event != WEBKIT_LOAD_FINISHED {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.web_process_crash_count = 0;
        if state.debug_logging {
            let (u, t) = state.tab_url_and_title(view);
            send_json_event(json!({
                "event": "debug_load_finished",
                "url": u,
                "title": t,
                "remember_sessions": state.remember_sessions,
            }));
        }
        if !state.gui {
            return;
        }
        if let Some(ref cfg_json) = state.overlay_config_json {
            let expr = format!(
                "window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({cfg_json})"
            );
            fire_and_forget_js(state.api, view, &expr);
        }
    });
}

fn on_tracker_filter_ready(filter: *mut c_void) {
    if filter.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.compiled_filter.is_null()
            && let Some(unref_f) = state.api.webkit_user_content_filter_unref
        {
            unsafe { unref_f(state.compiled_filter) };
        }
        state.compiled_filter = filter;
        if let Some(add_filter) = state.api.webkit_user_content_manager_add_filter {
            unsafe {
                add_filter(state.user_content, filter);
                for tab in &state.tabs {
                    if !tab.ephemeral_ucm.is_null() {
                        add_filter(tab.ephemeral_ucm, filter);
                    }
                }
            }
        }
    });
}

fn on_headless_asset_filter_ready(filter: *mut c_void) {
    if filter.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.headless_asset_filter.is_null()
            && let Some(unref_f) = state.api.webkit_user_content_filter_unref
        {
            unsafe { unref_f(state.headless_asset_filter) };
        }
        state.headless_asset_filter = filter;
        state.sync_headless_asset_filter();
    });
}

fn apply_webview_background(api: &WebKitApi, view: *mut c_void, theme: &BrowserThemeColors) {
    let Some(set_bg) = api.webkit_web_view_set_background_color else {
        return;
    };
    let (r, g, b) = parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11));
    let rgba = GdkRGBA {
        red: f64::from(r) / 255.0,
        green: f64::from(g) / 255.0,
        blue: f64::from(b) / 255.0,
        alpha: 1.0,
    };
    unsafe { set_bg(view, &rgba) };
}

fn apply_webkit_settings(
    api: &WebKitApi,
    settings: *mut c_void,
    gui: bool,
    webgl: bool,
    disable_gpu: bool,
    block_images: bool,
) {
    let gpu_accel = (gui && !disable_gpu) || webgl;
    unsafe {
        if let Some(set_pc) = api.webkit_settings_set_enable_page_cache {
            set_pc(settings, 0);
        }
        if let Some(set_hw) = api.webkit_settings_set_hardware_acceleration_policy {
            let policy = match (gui && !disable_gpu, webgl) {
                (true, _) => WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS,
                (false, true) => WEBKIT_HARDWARE_ACCELERATION_POLICY_ON_DEMAND,
                (false, false) => WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER,
            };
            set_hw(settings, policy);
        }
        (api.webkit_settings_set_auto_load_images)(settings, i32::from(!(block_images && !gui)));
        if let Some(set_gl) = api.webkit_settings_set_enable_webgl {
            set_gl(settings, i32::from(gpu_accel));
        }
        if let Some(set_media) = api.webkit_settings_set_enable_media {
            set_media(settings, 1);
        }
        // Keep MSE, WebAudio, and Media Capabilities enabled even before a headless -> GUI switch
        // so players never boot crippled when a tab transitions to a visible window (headless
        // already blocks media downloads at the native C++ content-filter layer).
        if let Some(set_ms) = api.webkit_settings_set_enable_mediasource {
            set_ms(settings, 1);
        }
        if let Some(set_mc) = api.webkit_settings_set_enable_media_capabilities {
            set_mc(settings, 1);
        }
        if let Some(set_stream) = api.webkit_settings_set_enable_media_stream {
            set_stream(settings, 0);
        }
        if let Some(set_inline) = api.webkit_settings_set_media_playback_allows_inline {
            set_inline(settings, 1);
        }
        if let Some(set_gesture) = api.webkit_settings_set_media_playback_requires_user_gesture {
            set_gesture(settings, i32::from(!gui));
        }
        if let Some(set_wa) = api.webkit_settings_set_enable_webaudio {
            set_wa(settings, 1);
        }
        if let Some(set_em) = api.webkit_settings_set_enable_encrypted_media {
            set_em(settings, i32::from(gui));
        }
        if let Some(set_smooth) = api.webkit_settings_set_enable_smooth_scrolling {
            set_smooth(settings, i32::from(gui));
        }
        if let Some(set_dev) = api.webkit_settings_set_enable_developer_extras {
            set_dev(settings, i32::from(gui));
        }
        if let Some(set_dns) = api.webkit_settings_set_enable_dns_prefetching {
            set_dns(settings, 0);
        }
        if let Some(set_gest) = api.webkit_settings_set_enable_back_forward_navigation_gestures {
            set_gest(settings, 0);
        }
        if let Some(set_appcache) = api.webkit_settings_set_enable_offline_web_application_cache {
            set_appcache(settings, 0);
        }
        if let Some(set_ua) = api.webkit_settings_set_user_agent {
            let ua_c = WebKitApi::cstring(ZBROWSER_WEBKIT_DEFAULT_USER_AGENT);
            set_ua(settings, ua_c.as_ptr());
        }
    }
}

extern "C" fn on_script_dialog(
    view: *mut c_void,
    dialog: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if dialog.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(state) = borrow.as_mut() else {
            return 0;
        };
        let (Some(ref_fn), Some(type_fn), Some(msg_fn)) = (
            state.api.webkit_script_dialog_ref,
            state.api.webkit_script_dialog_get_dialog_type,
            state.api.webkit_script_dialog_get_message,
        ) else {
            return 0;
        };
        unsafe {
            if let Some(prev) = state.pending_dialog.take() {
                if let Some(close_fn) = state.api.webkit_script_dialog_close {
                    close_fn(prev.ptr);
                }
                if let Some(unref_fn) = state.api.webkit_script_dialog_unref {
                    unref_fn(prev.ptr);
                }
            }
            let held = ref_fn(dialog);
            let raw_ty = type_fn(held);
            let dtype = match raw_ty {
                WEBKIT_SCRIPT_DIALOG_CONFIRM => "confirm",
                WEBKIT_SCRIPT_DIALOG_PROMPT => "prompt",
                WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM => "beforeunload",
                WEBKIT_SCRIPT_DIALOG_ALERT => "alert",
                _ => "alert",
            }
            .to_string();
            let message = WebKitApi::cstr_to_string(msg_fn(held));
            let (url, _) = state.tab_url_and_title(view);
            // Auto-accept `beforeunload` immediately so navigation never stalls; hold others for explicit API.
            if raw_ty == WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM {
                if let Some(f) = state.api.webkit_script_dialog_confirm_set_confirmed {
                    f(held, 1);
                }
                if let Some(close_fn) = state.api.webkit_script_dialog_close {
                    close_fn(held);
                }
                if let Some(unref_fn) = state.api.webkit_script_dialog_unref {
                    unref_fn(held);
                }
            } else {
                state.pending_dialog = Some(PendingScriptDialog {
                    ptr: held,
                    dialog_type: dtype.clone(),
                    message: message.clone(),
                    url: url.clone(),
                });
            }
            send_json_line(&json!({
                "event": "script_dialog",
                "dialog_type": dtype,
                "message": message,
                "url": url,
            }));
        }
        1
    })
}

struct DownloadSignalCtx {
    dl_id: String,
}

extern "C" fn on_download_received_data(
    download: *mut c_void,
    _data_len: u64,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let bytes = state
            .api
            .webkit_download_get_received_data_length
            .map(|f| unsafe { f(download) })
            .unwrap_or(0);
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.received_bytes = bytes;
            if state.gui {
                let lbl = format!("↓ {} · {}", entry.filename, format_download_size(bytes));
                update_download_pill(&state.api, &state.chrome, Some(&lbl));
            }
        }
    });
}

extern "C" fn on_download_finished(download: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let bytes = state
            .api
            .webkit_download_get_received_data_length
            .map(|f| unsafe { f(download) })
            .unwrap_or(0);
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.received_bytes = bytes;
            entry.state = "completed".into();
            if state.gui {
                let lbl = format!("✓ {} ({})", entry.filename, format_download_size(bytes));
                update_download_pill(&state.api, &state.chrome, Some(&lbl));
            }
        }
    });
}

extern "C" fn on_download_failed(
    _download: *mut c_void,
    _err: *mut GError,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.state = "failed".into();
            if state.gui {
                let lbl = format!("× {} failed", entry.filename);
                update_download_pill(&state.api, &state.chrome, Some(&lbl));
            }
        }
    });
}

extern "C" fn drop_download_ctx(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut DownloadSignalCtx) };
    }
}

fn sanitize_download_filename(raw_url: &str, seq: u64) -> String {
    let tail = raw_url
        .split('?')
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    let clean: String = tail
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(80)
        .collect();
    if clean.is_empty() || clean.starts_with('.') {
        format!("download_{seq}.bin")
    } else {
        clean
    }
}

extern "C" fn on_download_started(_ctx: *mut c_void, download: *mut c_void, _user: *mut c_void) {
    if download.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.next_dl_seq += 1;
        let seq = state.next_dl_seq;
        let url = match (
            state.api.webkit_download_get_request,
            state.api.webkit_uri_request_get_uri,
        ) {
            (Some(get_req), Some(get_uri)) => unsafe {
                let req = get_req(download);
                match req.is_null() {
                    true => String::new(),
                    false => WebKitApi::cstr_to_string(get_uri(req)),
                }
            },
            _ => String::new(),
        };
        let filename = sanitize_download_filename(&url, seq);
        let _ = std::fs::create_dir_all(&state.downloads_dir);
        let dest_path = state.downloads_dir.join(&filename);
        let dest_uri = format!("file://{}", dest_path.display());
        if let Some(set_dest) = state.api.webkit_download_set_destination {
            let c_uri = WebKitApi::cstring(&dest_uri);
            unsafe { set_dest(download, c_uri.as_ptr()) };
        }
        let dl_id = format!("wk-dl-{seq}");
        if state.gui {
            let lbl = format!("↓ {filename}");
            update_download_pill(&state.api, &state.chrome, Some(&lbl));
        }
        state.downloads.push(TrackedDownload {
            id: dl_id.clone(),
            url,
            filename,
            saved_path: dest_path.display().to_string(),
            received_bytes: 0,
            state: "in_progress".into(),
        });
        if state.downloads.len() > 64 {
            state.downloads.remove(0);
        }

        let sig_recv = WebKitApi::cstring("received-data");
        let sig_fin = WebKitApi::cstring("finished");
        let sig_fail = WebKitApi::cstring("failed");
        unsafe {
            (state.api.g_signal_connect_data)(
                download,
                sig_recv.as_ptr(),
                on_download_received_data as *const c_void,
                Box::into_raw(Box::new(DownloadSignalCtx {
                    dl_id: dl_id.clone(),
                })) as *mut c_void,
                drop_download_ctx as *const c_void,
                0,
            );
            (state.api.g_signal_connect_data)(
                download,
                sig_fin.as_ptr(),
                on_download_finished as *const c_void,
                Box::into_raw(Box::new(DownloadSignalCtx {
                    dl_id: dl_id.clone(),
                })) as *mut c_void,
                drop_download_ctx as *const c_void,
                0,
            );
            (state.api.g_signal_connect_data)(
                download,
                sig_fail.as_ptr(),
                on_download_failed as *const c_void,
                Box::into_raw(Box::new(DownloadSignalCtx { dl_id })) as *mut c_void,
                drop_download_ctx as *const c_void,
                0,
            );
        }
    });
}

extern "C" fn on_vault_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return;
        };
        let parsed: Option<Value> = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(raw_ptr);
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(&s).ok()
                }
            }
        };
        let Some(obj) = parsed.as_ref().and_then(Value::as_object) else {
            return;
        };
        let domain = obj
            .get("domain")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let url = obj
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let username = obj
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let password = obj
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if domain.is_empty() || username.is_empty() || password.is_empty() {
            return;
        }
        state.offer_vault_login_prompt(PendingVaultLogin {
            url,
            domain,
            username,
            password,
        });
    });
}

unsafe fn create_bridge_ucm(
    api: &WebKitApi,
    compiled_filter: *mut c_void,
    headless_filter: *mut c_void,
) -> *mut c_void {
    let ucm = unsafe { (api.webkit_user_content_manager_new)() };
    let bridge_c = WebKitApi::cstring(ZBROWSER_BRIDGE_JS);
    let script = unsafe {
        (api.webkit_user_script_new)(
            bridge_c.as_ptr(),
            WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
            WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START,
            ptr::null(),
            ptr::null(),
        )
    };
    unsafe {
        (api.webkit_user_content_manager_add_script)(ucm, script);
        (api.webkit_user_script_unref)(script);
        if let Some(reg_fn) = api.webkit_user_content_manager_register_script_message_handler {
            let h_name = WebKitApi::cstring(ZBROWSER_VAULT_MSG_HANDLER);
            if reg_fn(ucm, h_name.as_ptr()) != 0 {
                let sig = WebKitApi::cstring(&format!(
                    "script-message-received::{ZBROWSER_VAULT_MSG_HANDLER}"
                ));
                (api.g_signal_connect_data)(
                    ucm,
                    sig.as_ptr(),
                    on_vault_script_message as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
        }
        if let Some(add_filter) = api.webkit_user_content_manager_add_filter {
            if !compiled_filter.is_null() {
                add_filter(ucm, compiled_filter);
            }
            if !headless_filter.is_null() {
                add_filter(ucm, headless_filter);
            }
        }
    }
    ucm
}

fn create_container_window(
    api: &WebKitApi,
    gui: bool,
    width: i32,
    height: i32,
    no_focus_steal: bool,
    steal_focus: bool,
    theme: &BrowserThemeColors,
) -> (*mut c_void, ChromeHandles, c_ulong) {
    if gui {
        crate::chrome::install_xdg_app_icon_and_desktop();
    }
    unsafe {
        let window = match (gui, api.gtk_offscreen_window_new) {
            (false, Some(offscreen_new)) => offscreen_new(),
            _ => (api.gtk_window_new)(GTK_WINDOW_TOPLEVEL),
        };
        let title_c = WebKitApi::cstring("Zenko Browser");
        (api.gtk_window_set_title)(window, title_c.as_ptr());
        (api.gtk_window_set_default_size)(window, width.max(320), height.max(320));
        (api.gtk_window_resize)(window, width.max(320), height.max(320));

        let chrome = if gui {
            if no_focus_steal && !steal_focus {
                (api.gtk_window_set_focus_on_map)(window, 0);
            }
            let sig_key = WebKitApi::cstring("key-press-event");
            (api.g_signal_connect_data)(
                window,
                sig_key.as_ptr(),
                on_window_key_press as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            attach_minimal_chrome(
                api,
                window,
                theme,
                send_json_event,
                on_chrome_nav_action,
                on_chrome_url_submit,
                on_chrome_find_change,
            )
        } else {
            ChromeHandles::default()
        };

        let sig_destroy = WebKitApi::cstring("destroy");
        let destroy_hid = (api.g_signal_connect_data)(
            window,
            sig_destroy.as_ptr(),
            on_window_destroy as *const c_void,
            api.gtk_main_quit as *mut c_void,
            ptr::null(),
            0,
        );
        (window, chrome, destroy_hid)
    }
}

impl EngineState {
    fn load_start_page_on_active(&self) {
        let Some(view) = self.active_view() else {
            return;
        };
        let Some(load_html) = self.api.webkit_web_view_load_html else {
            return;
        };
        let html = render_start_page_html(&self.data_dir, &self.theme, &self.search_engine);
        let c_html = WebKitApi::cstring(&html);
        let c_base = WebKitApi::cstring(ZBROWSER_START_PAGE_URI);
        unsafe { load_html(view, c_html.as_ptr(), c_base.as_ptr()) };
    }

    fn refresh_autocomplete(&self) {
        if !self.gui || self.chrome.url_completion_store.is_null() {
            return;
        }
        let items = collect_url_autocomplete_entries(&self.data_dir);
        refresh_url_autocomplete(&self.api, &self.chrome, &items);
    }

    fn run_find_query(&self, query: &str) {
        let Some(view) = self.active_view() else {
            return;
        };
        let Some(get_fc) = self.api.webkit_web_view_get_find_controller else {
            return;
        };
        let fc = unsafe { get_fc(view) };
        if fc.is_null() {
            return;
        }
        let trimmed = query.trim();
        if trimmed.is_empty() {
            if let Some(finish) = self.api.webkit_find_controller_search_finish {
                unsafe { finish(fc) };
            }
            return;
        }
        if let Some(search_fn) = self.api.webkit_find_controller_search {
            let c_q = WebKitApi::cstring(trimmed);
            unsafe {
                search_fn(
                    fc,
                    c_q.as_ptr(),
                    WEBKIT_FIND_OPTIONS_CASE_INSENSITIVE | WEBKIT_FIND_OPTIONS_WRAP_AROUND,
                    500,
                );
            }
        }
    }

    fn find_step(&self, forward: bool) {
        let Some(view) = self.active_view() else {
            return;
        };
        let Some(get_fc) = self.api.webkit_web_view_get_find_controller else {
            return;
        };
        let fc = unsafe { get_fc(view) };
        if fc.is_null() {
            return;
        }
        match forward {
            true => {
                if let Some(f) = self.api.webkit_find_controller_search_next {
                    unsafe { f(fc) };
                }
            }
            false => {
                if let Some(f) = self.api.webkit_find_controller_search_previous {
                    unsafe { f(fc) };
                }
            }
        }
    }

    fn close_find_bar(&self) {
        if let Some(view) = self.active_view()
            && let (Some(get_fc), Some(finish)) = (
                self.api.webkit_web_view_get_find_controller,
                self.api.webkit_find_controller_search_finish,
            )
        {
            let fc = unsafe { get_fc(view) };
            if !fc.is_null() {
                unsafe { finish(fc) };
            }
            if let Some(grab) = self.api.gtk_widget_grab_focus {
                unsafe { grab(view) };
            }
        }
        hide_find_bar(&self.api, &self.chrome);
    }

    fn push_closed_tab(&mut self, url: &str) {
        let u = url.trim();
        if !(u.starts_with("http://") || u.starts_with("https://")) {
            return;
        }
        if self.closed_tabs.len() >= ZBROWSER_CLOSED_TABS_MAX {
            self.closed_tabs.remove(0);
        }
        self.closed_tabs.push(u.to_string());
    }

    fn save_session_urls(&self) {
        let mut urls: Vec<String> = Vec::new();
        for tab in &self.tabs {
            let (u, _) = self.tab_url_and_title(tab.view);
            if u.starts_with("http://") || u.starts_with("https://") {
                urls.push(u);
            }
        }
        let path = self.data_dir.join(ZBROWSER_LAST_SESSION_FILENAME);
        if let Ok(bytes) = serde_json::to_vec_pretty(&urls) {
            let _ = write_owner_only_atomic(&path, &bytes);
        }
    }

    fn load_saved_session_urls(&self) -> Vec<String> {
        let path = self.data_dir.join(ZBROWSER_LAST_SESSION_FILENAME);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<String>>(&raw)
            .unwrap_or_default()
            .into_iter()
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .take(8)
            .collect()
    }

    fn is_vault_never_domain(&self, domain: &str) -> bool {
        let path = self.data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return false;
        };
        serde_json::from_str::<Vec<String>>(&raw)
            .unwrap_or_default()
            .iter()
            .any(|d| d.eq_ignore_ascii_case(domain))
    }

    fn offer_vault_login_prompt(&mut self, cand: PendingVaultLogin) {
        if self.is_vault_never_domain(&cand.domain) {
            return;
        }
        // Skip nagging if this exact (domain, username, password) is already encrypted in SecretVault.
        let meta_path = self.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
        let existing: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if let Some(found) = existing
            .iter()
            .find(|m| m.domain.eq_ignore_ascii_case(&cand.domain) && m.username.eq_ignore_ascii_case(&cand.username))
        {
            let vault = SecretVault::open(
                self.data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
                self.data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
            );
            let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{}", found.id);
            if let Ok(Some(stored)) = vault.get(&key)
                && stored.as_str() == cand.password
            {
                return;
            }
        }
        show_vault_prompt(&self.api, &self.chrome, &cand.domain, &cand.username);
        self.pending_vault_login = Some(cand);
    }

    fn commit_pending_vault_login(&mut self) {
        let Some(cand) = self.pending_vault_login.take() else {
            hide_vault_prompt(&self.api, &self.chrome);
            return;
        };
        hide_vault_prompt(&self.api, &self.chrome);
        let _ = std::fs::create_dir_all(&self.data_dir);
        let vault = SecretVault::open(
            self.data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
            self.data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
        );
        let meta_path = self.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
        let mut list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let now = format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        );
        let saved_ok = if let Some(ex) = list
            .iter_mut()
            .find(|m| m.domain.eq_ignore_ascii_case(&cand.domain) && m.username.eq_ignore_ascii_case(&cand.username))
        {
            let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{}", ex.id);
            if vault.set(&key, &cand.password).is_ok() {
                ex.url = cand.url.clone();
                ex.remember_session = true;
                ex.updated_at = now;
                true
            } else {
                false
            }
        } else {
            let id = format!("lg_{}", zenko_core::new_id());
            let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{id}");
            if vault.set(&key, &cand.password).is_ok() {
                list.insert(
                    0,
                    SavedLoginMeta {
                        id,
                        domain: cand.domain.clone(),
                        url: cand.url.clone(),
                        username: cand.username.clone(),
                        label: format!("{} ({})", cand.domain, cand.username),
                        remember_session: true,
                        updated_at: now,
                    },
                );
                true
            } else {
                false
            }
        };
        if saved_ok && let Ok(bytes) = serde_json::to_vec_pretty(&list) {
            let _ = write_owner_only_atomic(&meta_path, &bytes);
            send_json_event(json!({
                "event": "vault_login_saved",
                "domain": cand.domain,
                "username": cand.username,
            }));
        }
    }

    fn never_save_pending_vault_domain(&mut self) {
        let Some(cand) = self.pending_vault_login.take() else {
            hide_vault_prompt(&self.api, &self.chrome);
            return;
        };
        hide_vault_prompt(&self.api, &self.chrome);
        let path = self.data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME);
        let mut list: Vec<String> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if !list.iter().any(|d| d.eq_ignore_ascii_case(&cand.domain)) {
            list.push(cand.domain);
            if let Ok(bytes) = serde_json::to_vec_pretty(&list) {
                let _ = write_owner_only_atomic(&path, &bytes);
            }
        }
    }

    fn sync_tab_bar_visibility(&self) {
        let show = self.gui && self.tabs.len() > 1;
        unsafe {
            (self.api.gtk_notebook_set_show_tabs)(self.notebook, i32::from(show));
        }
    }

    fn sync_active_header(&self) {
        if let Some(view) = self.active_view() {
            let (url, title) = self.tab_url_and_title(view);
            update_header_title(&self.api, &self.chrome, &title, &url);
            update_bookmark_star(
                &self.api,
                &self.chrome,
                is_url_bookmarked(&self.data_dir, &url),
            );
        }
    }

    /// Attaches the native C++ headless font/media asset blocker when in headless mode (unless
    /// `full_render_override` is active) and removes it cleanly on `Headless -> GUI` or `full_render`.
    fn sync_headless_asset_filter(&self) {
        let allow_full_assets = self.gui || self.full_render_override;
        unsafe {
            match allow_full_assets {
                true => {
                    if let Some(rem) = self.api.webkit_user_content_manager_remove_filter_by_id
                        && !self.headless_asset_filter_id.is_empty()
                    {
                        let cid = WebKitApi::cstring(&self.headless_asset_filter_id);
                        rem(self.user_content, cid.as_ptr());
                        for tab in &self.tabs {
                            if !tab.ephemeral_ucm.is_null() {
                                rem(tab.ephemeral_ucm, cid.as_ptr());
                            }
                        }
                    }
                }
                false => {
                    if !self.headless_asset_filter.is_null()
                        && let Some(add_filter) = self.api.webkit_user_content_manager_add_filter
                    {
                        add_filter(self.user_content, self.headless_asset_filter);
                        for tab in &self.tabs {
                            if !tab.ephemeral_ucm.is_null() {
                                add_filter(tab.ephemeral_ucm, self.headless_asset_filter);
                            }
                        }
                    }
                }
            }
        }
    }

    fn clear_web_caches(&self) {
        unsafe {
            if let Some(clear_fn) = self.api.webkit_web_context_clear_cache {
                if !self.web_context.is_null() {
                    clear_fn(self.web_context);
                }
                for tab in &self.tabs {
                    if !tab.ephemeral_context.is_null() {
                        clear_fn(tab.ephemeral_context);
                    }
                }
            }
            if let Some(clear_wdm) = self.api.webkit_website_data_manager_clear
                && !self.website_data_manager.is_null()
            {
                clear_wdm(
                    self.website_data_manager,
                    WEBKIT_WEBSITE_DATA_MEMORY_CACHE,
                    0,
                    ptr::null_mut(),
                    ptr::null(),
                    ptr::null_mut(),
                );
            }
            if let Some(trim_fn) = self.api.malloc_trim {
                let _ = trim_fn(0);
            }
        }
    }

    fn toggle_devtools(&mut self, desired: Option<bool>) -> bool {
        let Some(view) = self.active_view() else {
            return self.devtools_open;
        };
        let (Some(get_insp), Some(show_fn), Some(close_fn)) = (
            self.api.webkit_web_view_get_inspector,
            self.api.webkit_web_inspector_show,
            self.api.webkit_web_inspector_close,
        ) else {
            return self.devtools_open;
        };
        let next = desired.unwrap_or(!self.devtools_open);
        unsafe {
            let insp = get_insp(view);
            if !insp.is_null() {
                match next {
                    true => show_fn(insp),
                    false => close_fn(insp),
                }
                self.devtools_open = next;
            }
        }
        self.devtools_open
    }

    /// Reparents the live `GtkNotebook` (and every open `WebKitWebView`) in-place between
    /// `GtkOffscreenWindow` (headless) and a themed visible `GtkWindow` (GUI) with zero reload.
    fn reparent_window_mode(
        &mut self,
        target_gui: bool,
        steal_focus: bool,
        mute_audio: Option<bool>,
    ) -> bool {
        if let Some(mute) = mute_audio {
            self.mute_audio = mute;
        } else {
            self.mute_audio = !target_gui;
        }

        if target_gui == self.gui {
            unsafe {
                if target_gui
                    && steal_focus
                    && let Some(present) = self.api.gtk_window_present
                {
                    present(self.window);
                }
                if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
                    for tab in &self.tabs {
                        set_muted(tab.view, 0);
                    }
                }
            }
            return false;
        }

        // On pure Wayland (without XWayland / `GDK_BACKEND=x11`), `GdkOffscreenWindow` cannot
        // create an EGL context for WebKit2GTK 2.52+, so decline in-place offscreen reparenting
        // and let `BrowserManager` hand off cleanly to an Xvfb headless instance.
        if !target_gui && !is_x11_gdk_backend() {
            return false;
        }

        let (Some(g_ref), Some(container_remove)) =
            (self.api.g_object_ref, self.api.gtk_container_remove)
        else {
            return false;
        };

        unsafe {
            let old_window = self.window;
            let old_destroy_hid = self.window_destroy_hid;
            if old_destroy_hid != 0 && !old_window.is_null() {
                (self.api.g_signal_handler_disconnect)(old_window, old_destroy_hid);
                self.window_destroy_hid = 0;
            }

            // Hold a strong ref on the live notebook while moving it to the new window container.
            let _ = g_ref(self.notebook);
            let old_parent = match self.chrome.content_box.is_null() {
                true => old_window,
                false => self.chrome.content_box,
            };
            container_remove(old_parent, self.notebook);

            let (new_window, new_chrome, new_destroy_hid) = create_container_window(
                &self.api,
                target_gui,
                self.viewport_width,
                self.viewport_height,
                self.no_focus_steal,
                steal_focus,
                &self.theme,
            );

            if let Some(set_req) = self.api.gtk_widget_set_size_request {
                set_req(self.notebook, self.viewport_width, self.viewport_height);
            }
            if !new_chrome.content_box.is_null()
                && let Some(pack) = self.api.gtk_box_pack_start
            {
                pack(new_chrome.content_box, self.notebook, 1, 1, 0);
            } else {
                (self.api.gtk_container_add)(new_window, self.notebook);
            }
            (self.api.g_object_unref)(self.notebook);

            if !self.chrome.css_provider.is_null() {
                (self.api.g_object_unref)(self.chrome.css_provider);
            }
            if !old_window.is_null() {
                (self.api.gtk_widget_destroy)(old_window);
            }

            self.window = new_window;
            self.window_destroy_hid = new_destroy_hid;
            self.chrome = new_chrome;
            self.gui = target_gui;
            if self.gui {
                self.refresh_autocomplete();
            }
            self.last_header_key.clear();
            self.sync_headless_asset_filter();

            apply_webkit_settings(
                &self.api,
                self.settings,
                self.gui,
                self.webgl,
                self.disable_gpu,
                self.block_images,
            );
            apply_webkit_memory_pressure_diet(&self.api, self.gui);
            let cache_model = match self.gui {
                true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
                false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
            };
            (self.api.webkit_web_context_set_cache_model)(self.web_context, cache_model);
            for tab in &self.tabs {
                // Never call `webkit_web_view_set_is_muted(view, 1)` on GUI views: WebKit2GTK 2.52
                // stalls the GStreamer audio sink clock at t=0.00s when the view is muted at the
                // WebKit level, causing YouTube/MSE players to throw "Something went wrong".
                if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
                    set_muted(tab.view, 0);
                }
                if !self.gui
                    && let Some(set_zoom) = self.api.webkit_web_view_set_zoom_level
                {
                    set_zoom(tab.view, 1.0);
                }
            }
            self.sync_tab_bar_visibility();
            self.sync_active_header();
            (self.api.gtk_widget_show_all)(self.window);
            if let Some(queue_draw) = self.api.gtk_widget_queue_draw {
                queue_draw(self.window);
                queue_draw(self.notebook);
                for tab in &self.tabs {
                    queue_draw(tab.view);
                }
            }
            if target_gui
                && steal_focus
                && let Some(present) = self.api.gtk_window_present
            {
                present(self.window);
            }
            if let Some(iter_do) = self.api.gtk_main_iteration_do {
                for _ in 0..6 {
                    if iter_do(0) == 0 {
                        break;
                    }
                }
            }
            if let Some(view) = self.active_view() {
                apply_webkit_focus_state(&self.api, self.window, view, true);
                // When transitioning Headless -> GUI on a live HTTP(S) page whose media resources
                // were blocked by `headless_asset_filter`, reload once so video/MSE players boot cleanly.
                if target_gui && !self.full_render_override {
                    let (cur_u, _) = self.tab_url_and_title(view);
                    if cur_u.starts_with("http://") || cur_u.starts_with("https://") {
                        (self.api.webkit_web_view_reload)(view);
                    }
                }
                if target_gui
                    && let Some(ref cfg_json) = self.overlay_config_json
                {
                    let expr = format!(
                        "window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({cfg_json})"
                    );
                    fire_and_forget_js(self.api, view, &expr);
                } else if !target_gui {
                    fire_and_forget_js(
                        self.api,
                        view,
                        "window.__zbrowser && window.__zbrowser.hideBanner && window.__zbrowser.hideBanner()",
                    );
                }
            }
        }
        true
    }

    fn create_tab(&mut self, initial_url: Option<&str>, isolated: bool) -> usize {
        self.next_tab_seq += 1;
        let id = format!("wk-tab-{}", self.next_tab_seq);
        let p_ctx = WebKitApi::cstring("web-context");
        let p_ucm = WebKitApi::cstring("user-content-manager");
        let p_set = WebKitApi::cstring("settings");

        let (
            ctx_for_view,
            ucm_for_view,
            ephemeral_context,
            ephemeral_ucm,
            ephemeral_cookie_manager,
            is_isolated,
        ) = if isolated
            && let Some(new_ephem_dm) = self.api.webkit_website_data_manager_new_ephemeral
        {
            unsafe {
                let dm = new_ephem_dm();
                if !dm.is_null() {
                    let ecm = (self.api.webkit_website_data_manager_get_cookie_manager)(dm);
                    if !ecm.is_null()
                        && let Some(g_ref) = self.api.g_object_ref
                    {
                        let _ = g_ref(ecm);
                    }
                    let ectx = (self.api.webkit_web_context_new_with_website_data_manager)(dm);
                    (self.api.g_object_unref)(dm);
                    if !ectx.is_null() {
                        (self.api.webkit_web_context_set_cache_model)(
                            ectx,
                            WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
                        );
                        let sig_dl = WebKitApi::cstring("download-started");
                        (self.api.g_signal_connect_data)(
                            ectx,
                            sig_dl.as_ptr(),
                            on_download_started as *const c_void,
                            ptr::null_mut(),
                            ptr::null(),
                            0,
                        );
                        let h_filter = match self.gui {
                            true => ptr::null_mut(),
                            false => self.headless_asset_filter,
                        };
                        let eucm = create_bridge_ucm(&self.api, self.compiled_filter, h_filter);
                        (ectx, eucm, ectx, eucm, ecm, true)
                    } else {
                        if !ecm.is_null() {
                            (self.api.g_object_unref)(ecm);
                        }
                        (
                            self.web_context,
                            self.user_content,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            false,
                        )
                    }
                } else {
                    (
                        self.web_context,
                        self.user_content,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        false,
                    )
                }
            }
        } else {
            (
                self.web_context,
                self.user_content,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                false,
            )
        };

        let view = unsafe {
            let vtype = (self.api.webkit_web_view_get_type)();
            (self.api.g_object_new)(
                vtype,
                p_ctx.as_ptr(),
                ctx_for_view,
                p_ucm.as_ptr(),
                ucm_for_view,
                p_set.as_ptr(),
                self.settings,
                ptr::null::<c_void>(),
            )
        };
        let lbl_c = WebKitApi::cstring("New Tab");
        let label = unsafe { (self.api.gtk_label_new)(lbl_c.as_ptr()) };
        let page_idx = unsafe {
            if let Some(set_req) = self.api.gtk_widget_set_size_request {
                set_req(view, self.viewport_width, self.viewport_height);
            }
            let idx = (self.api.gtk_notebook_append_page)(self.notebook, view, label);
            (self.api.gtk_widget_show)(view);
            (self.api.gtk_notebook_set_current_page)(self.notebook, idx);
            idx.max(0) as usize
        };
        apply_webview_background(&self.api, view, &self.theme);
        // Never mute via `webkit_web_view_set_is_muted(view, 1)` (WebKit2GTK 2.52 GStreamer clock bug).
        if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
            unsafe { set_muted(view, 0) };
        }
        if !self.gui
            && let Some(set_zoom) = self.api.webkit_web_view_set_zoom_level
        {
            unsafe { set_zoom(view, 1.0) };
        }
        let sig_title = WebKitApi::cstring("notify::title");
        let sig_uri = WebKitApi::cstring("notify::uri");
        let sig_prog = WebKitApi::cstring("notify::estimated-load-progress");
        let sig_dialog = WebKitApi::cstring("script-dialog");
        let sig_load = WebKitApi::cstring("load-changed");
        let sig_term = WebKitApi::cstring("web-process-terminated");
        unsafe {
            (self.api.g_signal_connect_data)(
                view,
                sig_title.as_ptr(),
                on_view_title_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_uri.as_ptr(),
                on_view_title_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_prog.as_ptr(),
                on_view_progress_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_dialog.as_ptr(),
                on_script_dialog as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_load.as_ptr(),
                on_view_load_overlay_sync as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_term.as_ptr(),
                on_web_process_terminated as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
        }
        let initial_origin = initial_url
            .and_then(extract_http_origin)
            .unwrap_or_default();
        if let Some(url) = initial_url {
            let c_url = WebKitApi::cstring(url);
            unsafe { (self.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        self.tabs.push(TabEntry {
            id,
            view,
            isolated: is_isolated,
            ephemeral_context,
            ephemeral_ucm,
            ephemeral_cookie_manager,
            last_origin: initial_origin,
            last_tab_label: String::new(),
        });
        self.active_idx = page_idx.min(self.tabs.len().saturating_sub(1));
        self.sync_tab_bar_visibility();
        self.sync_active_header();
        apply_webkit_focus_state(&self.api, self.window, view, true);
        self.active_idx
    }

    fn active_view(&self) -> Option<*mut c_void> {
        self.tabs
            .get(self.active_idx)
            .or_else(|| self.tabs.first())
            .map(|t| t.view)
    }

    fn active_cookie_manager(&self) -> *mut c_void {
        if let Some(tab) = self.tabs.get(self.active_idx).or_else(|| self.tabs.first())
            && !tab.ephemeral_cookie_manager.is_null()
        {
            return tab.ephemeral_cookie_manager;
        }
        self.cookie_manager
    }

    fn active_http_url(&self) -> Option<String> {
        let view = self.active_view()?;
        let (url, _) = self.tab_url_and_title(view);
        (url.starts_with("http://") || url.starts_with("https://")).then_some(url)
    }

    fn tab_url_and_title(&self, view: *mut c_void) -> (String, String) {
        let url = unsafe { WebKitApi::cstr_to_string((self.api.webkit_web_view_get_uri)(view)) };
        let title =
            unsafe { WebKitApi::cstr_to_string((self.api.webkit_web_view_get_title)(view)) };
        (
            match url.is_empty() {
                true => "about:blank".into(),
                false => url,
            },
            title,
        )
    }

    fn list_tabs(&self) -> Vec<SidecarTab> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(idx, tab)| {
                let (url, title) = self.tab_url_and_title(tab.view);
                let playing_audio = self
                    .api
                    .webkit_web_view_is_playing_audio
                    .map(|f| unsafe { f(tab.view) != 0 })
                    .unwrap_or(false);
                SidecarTab {
                    id: tab.id.clone(),
                    index: idx,
                    title,
                    url,
                    active: idx == self.active_idx,
                    isolated: tab.isolated,
                    playing_audio,
                }
            })
            .collect()
    }
}

struct NavWaiter {
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    holds_view_ref: bool,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    isolated: bool,
    timeout_secs: u64,
    redirect_retries: u8,
    require_started: bool,
    saw_started: bool,
    timed_out: bool,
    changed_hid: c_ulong,
    failed_hid: c_ulong,
    timeout_sid: c_uint,
    commit_settle_sid: c_uint,
    done: bool,
}

impl Drop for NavWaiter {
    fn drop(&mut self) {
        if self.holds_view_ref && !self.view.is_null() {
            unsafe { (self.api.g_object_unref)(self.view) };
            self.holds_view_ref = false;
            self.view = ptr::null_mut();
        }
    }
}

impl NavWaiter {
    fn disconnect_signals(&mut self) {
        unsafe {
            if self.changed_hid != 0 {
                (self.api.g_signal_handler_disconnect)(self.view, self.changed_hid);
                self.changed_hid = 0;
            }
            if self.failed_hid != 0 {
                (self.api.g_signal_handler_disconnect)(self.view, self.failed_hid);
                self.failed_hid = 0;
            }
            if self.timeout_sid != 0 {
                // `g_timeout_add_full` invokes `destroy_waiter_rc` automatically on cancel!
                (self.api.g_source_remove)(self.timeout_sid);
                self.timeout_sid = 0;
            }
            if self.commit_settle_sid != 0 {
                (self.api.g_source_remove)(self.commit_settle_sid);
                self.commit_settle_sid = 0;
            }
        }
    }

    fn finish_with_settle(waiter_rc: Rc<RefCell<Self>>) {
        {
            let mut w = waiter_rc.borrow_mut();
            if w.done {
                return;
            }
            w.done = true;
            w.disconnect_signals();
        }
        let api = waiter_rc.borrow().api;
        let boxed = Box::new(waiter_rc);
        unsafe {
            (api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_WEBKIT_NAV_SETTLE_MS,
                on_nav_settle_done,
                Box::into_raw(boxed) as *mut c_void,
                Some(destroy_waiter_rc),
            );
        }
    }

    fn finish_err(waiter_rc: Rc<RefCell<Self>>, err_msg: String) {
        let req_id = {
            let mut w = waiter_rc.borrow_mut();
            if w.done {
                return;
            }
            w.done = true;
            w.disconnect_signals();
            w.req_id
        };
        send_response(RpcResponse::err(req_id, err_msg));
    }
}

extern "C" fn on_nav_settle_done(user_data: *mut c_void) -> GBoolean {
    // Borrow only; GLib invokes `destroy_waiter_rc` when `G_SOURCE_REMOVE` completes.
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    let (api, req_id, view, tab_id, tab_index, isolated, timeout_secs, redirect_retries, timed_out) = {
        let w = waiter_rc.borrow();
        (
            w.api,
            w.req_id,
            w.view,
            w.tab_id.clone(),
            w.tab_index,
            w.isolated,
            w.timeout_secs,
            w.redirect_retries,
            w.timed_out,
        )
    };
    let tab_alive = ENGINE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|st| st.tabs.iter().any(|t| t.view == view)))
            .unwrap_or(false)
    });
    if !tab_alive {
        send_response(RpcResponse::err(req_id, "tab closed during navigation"));
        return G_SOURCE_REMOVE;
    }
    let still_loading = unsafe { (api.webkit_web_view_is_loading)(view) != 0 };
    if !timed_out && still_loading && redirect_retries < ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES {
        attach_load_waiter_inner(
            api,
            req_id,
            view,
            timeout_secs.clamp(4, 8),
            tab_id,
            tab_index,
            isolated,
            false,
            redirect_retries.saturating_add(1),
        );
        return G_SOURCE_REMOVE;
    }
    let url = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_uri)(view)) };
    let title = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_title)(view)) };
    ENGINE.with(|cell| {
        if let Ok(borrow) = cell.try_borrow()
            && let Some(st) = borrow.as_ref()
        {
            let lbl = make_clean_tab_title(&title, &url);
            if let Some(set_tab) = st.api.gtk_notebook_set_tab_label_text {
                let c = WebKitApi::cstring(&lbl);
                unsafe { set_tab(st.notebook, view, c.as_ptr()) };
            }
            if st.active_view() == Some(view) {
                update_header_title(&st.api, &st.chrome, &title, &url);
                apply_webkit_focus_state(&st.api, st.window, view, true);
            }
        }
    });
    let mut payload = json!({
        "url": match url.is_empty() { true => "about:blank", false => url.as_str() },
        "title": title,
    });
    if let (Some(id), Some(index)) = (tab_id, tab_index)
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("id".into(), json!(id));
        obj.insert("index".into(), json!(index));
        obj.insert("active".into(), json!(true));
        obj.insert("isolated".into(), json!(isolated));
    }
    send_response(RpcResponse::ok(req_id, payload));
    G_SOURCE_REMOVE
}

extern "C" fn on_nav_commit_settle(user_data: *mut c_void) -> GBoolean {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    let should_finish = {
        let mut w = waiter_rc.borrow_mut();
        w.commit_settle_sid = 0;
        if w.done {
            false
        } else {
            let url = unsafe { WebKitApi::cstr_to_string((w.api.webkit_web_view_get_uri)(w.view)) };
            if url.starts_with("http://") || url.starts_with("https://") {
                w.timed_out = true;
                true
            } else {
                false
            }
        }
    };
    if should_finish {
        NavWaiter::finish_with_settle(waiter_rc);
    }
    G_SOURCE_REMOVE
}

extern "C" fn on_load_changed(_view: *mut c_void, load_event: c_int, user_data: *mut c_void) {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    if load_event == 0 || load_event == 1 {
        let mut w = waiter_rc.borrow_mut();
        w.saw_started = true;
        if w.commit_settle_sid != 0 {
            unsafe { (w.api.g_source_remove)(w.commit_settle_sid) };
            w.commit_settle_sid = 0;
        }
        return;
    }
    if load_event == 2 {
        let api = {
            let mut w = waiter_rc.borrow_mut();
            w.saw_started = true;
            if w.done || w.commit_settle_sid != 0 {
                return;
            }
            w.api
        };
        let commit_ptr = Box::into_raw(Box::new(waiter_rc.clone())) as *mut c_void;
        let sid = unsafe {
            (api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_WEBKIT_NAV_COMMIT_SETTLE_MS,
                on_nav_commit_settle,
                commit_ptr,
                Some(destroy_waiter_rc),
            )
        };
        waiter_rc.borrow_mut().commit_settle_sid = sid;
        return;
    }
    if load_event != WEBKIT_LOAD_FINISHED {
        return;
    }
    let ready = {
        let w = waiter_rc.borrow();
        !w.require_started || w.saw_started
    };
    if !ready {
        return;
    }
    NavWaiter::finish_with_settle(waiter_rc);
}

extern "C" fn on_load_failed(
    _view: *mut c_void,
    _load_event: c_int,
    _failing_uri: *const c_char,
    error: *mut GError,
    user_data: *mut c_void,
) -> GBoolean {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    let msg = if error.is_null() {
        "WebKit navigation failed".into()
    } else {
        unsafe { WebKitApi::cstr_to_string((*error).message) }
    };
    let lower = msg.to_ascii_lowercase();
    if lower.contains("cancelled") || lower.contains("interrupted by policy") {
        return 0;
    }
    NavWaiter::finish_err(waiter_rc, format!("WebKit navigation failed: {msg}"));
    0
}

extern "C" fn on_nav_timeout(user_data: *mut c_void) -> GBoolean {
    // Borrow only; GLib invokes `destroy_waiter_rc` when `G_SOURCE_REMOVE` completes.
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    {
        let mut w = waiter_rc.borrow_mut();
        w.timeout_sid = 0;
        w.timed_out = true;
    }
    NavWaiter::finish_with_settle(waiter_rc);
    G_SOURCE_REMOVE
}

#[allow(clippy::too_many_arguments)]
fn attach_load_waiter(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    timeout_secs: u64,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    isolated: bool,
    require_started: bool,
) {
    attach_load_waiter_inner(
        api,
        req_id,
        view,
        timeout_secs,
        tab_id,
        tab_index,
        isolated,
        require_started,
        0,
    );
}

#[allow(clippy::too_many_arguments)]
fn attach_load_waiter_inner(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    timeout_secs: u64,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    isolated: bool,
    require_started: bool,
    redirect_retries: u8,
) {
    let holds_view_ref = if let Some(g_ref) = api.g_object_ref {
        unsafe {
            let _ = g_ref(view);
        }
        true
    } else {
        false
    };
    let waiter = Rc::new(RefCell::new(NavWaiter {
        api,
        req_id,
        view,
        holds_view_ref,
        tab_id,
        tab_index,
        isolated,
        timeout_secs,
        redirect_retries,
        require_started,
        saw_started: false,
        timed_out: false,
        changed_hid: 0,
        failed_hid: 0,
        timeout_sid: 0,
        commit_settle_sid: 0,
        done: false,
    }));
    let sig_changed = WebKitApi::cstring("load-changed");
    let sig_failed = WebKitApi::cstring("load-failed");

    let changed_ptr = Box::into_raw(Box::new(waiter.clone())) as *mut c_void;
    let failed_ptr = Box::into_raw(Box::new(waiter.clone())) as *mut c_void;
    let timeout_ptr = Box::into_raw(Box::new(waiter.clone())) as *mut c_void;

    unsafe {
        let changed_hid = (api.g_signal_connect_data)(
            view,
            sig_changed.as_ptr(),
            on_load_changed as *const c_void,
            changed_ptr,
            drop_waiter_rc as *const c_void,
            0,
        );
        let failed_hid = (api.g_signal_connect_data)(
            view,
            sig_failed.as_ptr(),
            on_load_failed as *const c_void,
            failed_ptr,
            drop_waiter_rc as *const c_void,
            0,
        );
        let timeout_ms = (timeout_secs.saturating_sub(2).clamp(2, 28) * 1000) as c_uint;
        let timeout_sid = (api.g_timeout_add_full)(
            G_PRIORITY_DEFAULT,
            timeout_ms,
            on_nav_timeout,
            timeout_ptr,
            Some(destroy_waiter_rc),
        );
        let mut w = waiter.borrow_mut();
        w.changed_hid = changed_hid;
        w.failed_hid = failed_hid;
        w.timeout_sid = timeout_sid;
    }
}

extern "C" fn drop_waiter_rc(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut Rc<RefCell<NavWaiter>>) };
    }
}

extern "C" fn destroy_waiter_rc(data: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut Rc<RefCell<NavWaiter>>) };
    }
}

struct EvalContext {
    api: WebKitApi,
    req_id: u64,
    expr: String,
    injected_bridge: bool,
}

extern "C" fn on_eval_finished(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut EvalContext) };
    let mut err: *mut GError = ptr::null_mut();
    let jsc_val = unsafe {
        (ctx.api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let msg = unsafe { ctx.api.take_gerror(err) };
        if !jsc_val.is_null() {
            unsafe { (ctx.api.g_object_unref)(jsc_val) };
        }
        send_response(RpcResponse::err(ctx.req_id, msg));
        return;
    }
    if jsc_val.is_null() {
        send_response(RpcResponse::ok(ctx.req_id, Value::Null));
        return;
    }
    let out_val = unsafe {
        if (ctx.api.jsc_value_is_undefined)(jsc_val) != 0 {
            Value::Null
        } else {
            let json_ptr = (ctx.api.jsc_value_to_json)(jsc_val, 0);
            if !json_ptr.is_null() {
                let s = WebKitApi::cstr_to_string(json_ptr);
                (ctx.api.g_free)(json_ptr as *mut c_void);
                serde_json::from_str::<Value>(&s).unwrap_or(Value::String(s))
            } else {
                let str_ptr = (ctx.api.jsc_value_to_string)(jsc_val);
                let s = WebKitApi::cstr_to_string(str_ptr);
                if !str_ptr.is_null() {
                    (ctx.api.g_free)(str_ptr as *mut c_void);
                }
                Value::String(s)
            }
        }
    };
    unsafe { (ctx.api.g_object_unref)(jsc_val) };

    // Lazy bridge injection fallback: only ships the full `bridge.js` when a page missed `DOCUMENT_START`.
    if !ctx.injected_bridge
        && out_val
            .get("__zb_need_bridge")
            .and_then(Value::as_bool)
            == Some(true)
    {
        eval_async_js_inner(ctx.api, ctx.req_id, source_obj, &ctx.expr, true);
        return;
    }

    send_response(RpcResponse::ok(ctx.req_id, out_val));
}

fn eval_async_js(api: WebKitApi, req_id: u64, view: *mut c_void, expr: &str) {
    eval_async_js_inner(api, req_id, view, expr, false);
}

fn eval_async_js_inner(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    expr: &str,
    embed_bridge: bool,
) {
    let wrapped = match embed_bridge {
        false => format!(
            "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) return {{ __zb_need_bridge: true }};\nreturn await (\n{expr}\n);"
        ),
        true => format!(
            "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) {{\n{ZBROWSER_BRIDGE_JS}\n}}\nreturn await (\n{expr}\n);"
        ),
    };
    let c_body = WebKitApi::cstring(&wrapped);
    let ctx = Box::new(EvalContext {
        api,
        req_id,
        expr: expr.to_string(),
        injected_bridge: embed_bridge,
    });
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_eval_finished,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

enum SnapshotOutput {
    Png,
    Pdf,
}

struct SnapshotContext {
    api: WebKitApi,
    req_id: u64,
    format: SnapshotOutput,
    width: i32,
    height: i32,
}

fn fallback_widget_surface(api: &WebKitApi, view: *mut c_void, width: i32, height: i32) -> *mut c_void {
    let (Some(create_img), Some(cr_new), Some(draw_fn), Some(cr_destroy)) = (
        api.cairo_image_surface_create,
        api.cairo_create,
        api.gtk_widget_draw,
        api.cairo_destroy,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let surf = create_img(CAIRO_FORMAT_ARGB32, width.max(320), height.max(320));
        if surf.is_null() {
            return ptr::null_mut();
        }
        let cr = cr_new(surf);
        if !cr.is_null() {
            draw_fn(view, cr);
            cr_destroy(cr);
        }
        if let Some(flush_fn) = api.cairo_surface_flush {
            flush_fn(surf);
        }
        surf
    }
}

extern "C" fn cairo_vec_writer(
    closure: *mut c_void,
    data: *const u8,
    length: c_uint,
) -> c_int {
    let buf = unsafe { &mut *(closure as *mut Vec<u8>) };
    let slice = unsafe { std::slice::from_raw_parts(data, length as usize) };
    buf.extend_from_slice(slice);
    CAIRO_STATUS_SUCCESS
}

extern "C" fn on_snapshot_finished(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut SnapshotContext) };
    let mut err: *mut GError = ptr::null_mut();
    let raw_surface =
        unsafe { (ctx.api.webkit_web_view_get_snapshot_finish)(source_obj, res, &mut err) };
    let err_msg = match err.is_null() {
        true => None,
        false => Some(unsafe { ctx.api.take_gerror(err) }),
    };
    let surface = match raw_surface.is_null() {
        false => raw_surface,
        true => fallback_widget_surface(&ctx.api, source_obj, ctx.width, ctx.height),
    };
    if surface.is_null() {
        send_response(RpcResponse::err(
            ctx.req_id,
            err_msg.unwrap_or_else(|| "WebKit snapshot returned null Cairo surface".into()),
        ));
        return;
    }
    match ctx.format {
        SnapshotOutput::Png => {
            let mut png_bytes: Vec<u8> = Vec::with_capacity(64 * 1024);
            let status = unsafe {
                (ctx.api.cairo_surface_write_to_png_stream)(
                    surface,
                    cairo_vec_writer,
                    (&mut png_bytes as *mut Vec<u8>) as *mut c_void,
                )
            };
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
            if status != CAIRO_STATUS_SUCCESS {
                send_response(RpcResponse::err(
                    ctx.req_id,
                    format!("Cairo PNG encode failed (status={status})"),
                ));
                return;
            }
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
            send_response(RpcResponse::ok(ctx.req_id, json!({ "png_base64": b64 })));
        }
        SnapshotOutput::Pdf => {
            let pdf_res: Result<Vec<u8>, String> = match (
                ctx.api.cairo_image_surface_get_width,
                ctx.api.cairo_image_surface_get_height,
                ctx.api.cairo_pdf_surface_create_for_stream,
                ctx.api.cairo_create,
                ctx.api.cairo_set_source_surface,
                ctx.api.cairo_paint,
                ctx.api.cairo_show_page,
                ctx.api.cairo_destroy,
            ) {
                (
                    Some(get_w),
                    Some(get_h),
                    Some(pdf_create),
                    Some(cr_new),
                    Some(set_src),
                    Some(paint),
                    Some(show_page),
                    Some(cr_destroy),
                ) => unsafe {
                    let w = (get_w(surface).max(320)) as f64;
                    let h = (get_h(surface).max(320)) as f64;
                    let mut pdf_bytes: Vec<u8> = Vec::with_capacity(96 * 1024);
                    let pdf_surface = pdf_create(
                        cairo_vec_writer,
                        (&mut pdf_bytes as *mut Vec<u8>) as *mut c_void,
                        w,
                        h,
                    );
                    if pdf_surface.is_null() {
                        Err("Cairo PDF surface allocation failed".into())
                    } else {
                        let cr = cr_new(pdf_surface);
                        set_src(cr, surface, 0.0, 0.0);
                        paint(cr);
                        show_page(cr);
                        cr_destroy(cr);
                        if let Some(fin) = ctx.api.cairo_surface_finish {
                            fin(pdf_surface);
                        }
                        (ctx.api.cairo_surface_destroy)(pdf_surface);
                        Ok(pdf_bytes)
                    }
                },
                _ => Err("Cairo PDF surface symbols unavailable on this host".into()),
            };
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
            match pdf_res {
                Ok(bytes) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    send_response(RpcResponse::ok(ctx.req_id, json!({ "pdf_base64": b64 })));
                }
                Err(e) => send_response(RpcResponse::err(ctx.req_id, e)),
            }
        }
    }
}

enum IncomingEvent {
    Rpc(RpcRequest),
    Eof,
}

extern "C" fn on_idle_dispatch(user_data: *mut c_void) -> GBoolean {
    let event_ptr = user_data as *mut IncomingEvent;
    let deferred = ENGINE.with(|cell| match cell.try_borrow_mut() {
        Ok(mut borrow) => {
            let event = unsafe { *Box::from_raw(event_ptr) };
            if let Some(state) = borrow.as_mut() {
                match event {
                    IncomingEvent::Eof => {
                        unsafe { (state.api.gtk_main_quit)() };
                    }
                    IncomingEvent::Rpc(req) => handle_rpc(state, req),
                }
            }
            false
        }
        // Re-entered via nested `gtk_main_iteration_do` while `ENGINE` is already borrowed;
        // leave the idle source scheduled so GLib re-dispatches once the outer borrow drops.
        Err(_) => true,
    });
    match deferred {
        true => G_SOURCE_CONTINUE,
        false => G_SOURCE_REMOVE,
    }
}

fn handle_rpc(state: &mut EngineState, req: RpcRequest) {
    let id = req.id;
    let params = req.params;
    match req.method.as_str() {
        "list_tabs" => {
            let tabs = state.list_tabs();
            send_response(RpcResponse::ok(id, json!({ "tabs": tabs })));
        }
        "open_tab" | "open_isolated_tab" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("about:blank");
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(25);
            let isolated = req.method == "open_isolated_tab"
                || params
                    .get("isolated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let idx = state.create_tab(None, isolated);
            let tab_id = state.tabs[idx].id.clone();
            let view = state.tabs[idx].view;
            let actually_isolated = state.tabs[idx].isolated;
            if let Some(orig) = extract_http_origin(url) {
                state.tabs[idx].last_origin = orig;
            }
            attach_load_waiter(
                state.api,
                id,
                view,
                timeout,
                Some(tab_id),
                Some(idx),
                actually_isolated,
                true,
            );
            let c_url = WebKitApi::cstring(url);
            unsafe { (state.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        "switch_tab" => {
            let tab_ref = params.get("tab").and_then(Value::as_str).unwrap_or("").trim();
            let found = if let Ok(idx) = tab_ref.parse::<usize>() {
                (idx < state.tabs.len()).then_some(idx)
            } else {
                state.tabs.iter().enumerate().find_map(|(i, t)| {
                    let (u, _) = state.tab_url_and_title(t.view);
                    (t.id == tab_ref || u.contains(tab_ref)).then_some(i)
                })
            };
            match found {
                Some(idx) => {
                    state.active_idx = idx;
                    unsafe {
                        (state.api.gtk_notebook_set_current_page)(state.notebook, idx as c_int);
                    }
                    state.sync_active_header();
                    if let Some(view) = state.active_view() {
                        apply_webkit_focus_state(&state.api, state.window, view, true);
                    }
                    let tabs = state.list_tabs();
                    if let Some(tab) = tabs.into_iter().nth(idx) {
                        send_response(RpcResponse::ok(id, json!({ "tab": tab })));
                    } else {
                        send_response(RpcResponse::err(id, "tab index out of bounds"));
                    }
                }
                None => send_response(RpcResponse::err(id, format!("tab `{tab_ref}` not found"))),
            }
        }
        "close_tab" => {
            let tab_ref = params
                .get("tab")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let target_idx = match tab_ref {
                Some(r) => {
                    if let Ok(idx) = r.parse::<usize>() {
                        (idx < state.tabs.len()).then_some(idx)
                    } else {
                        state.tabs.iter().position(|t| t.id == r)
                    }
                }
                None => (!state.tabs.is_empty()).then_some(state.active_idx),
            };
            let Some(idx) = target_idx else {
                send_response(RpcResponse::err(id, "target tab not found"));
                return;
            };
            if state.tabs.len() <= 1 {
                let view = state.tabs[0].view;
                state.tabs[0].last_origin.clear();
                let blank = WebKitApi::cstring("about:blank");
                unsafe { (state.api.webkit_web_view_load_uri)(view, blank.as_ptr()) };
                state.clear_web_caches();
                state.sync_active_header();
                send_response(RpcResponse::ok(id, json!({ "tabs": state.list_tabs() })));
                return;
            }
            let removed = state.tabs.remove(idx);
            unsafe {
                // Hold a strong ref across `gtk_notebook_remove_page` so `gtk_widget_destroy`
                // never touches an already-freed widget (fixes double-destroy UAF).
                if let Some(g_ref) = state.api.g_object_ref {
                    let _ = g_ref(removed.view);
                    (state.api.gtk_notebook_remove_page)(state.notebook, idx as c_int);
                    (state.api.gtk_widget_destroy)(removed.view);
                    (state.api.g_object_unref)(removed.view);
                } else {
                    (state.api.gtk_notebook_remove_page)(state.notebook, idx as c_int);
                }
                if !removed.ephemeral_ucm.is_null() {
                    (state.api.g_object_unref)(removed.ephemeral_ucm);
                }
                if !removed.ephemeral_cookie_manager.is_null() {
                    (state.api.g_object_unref)(removed.ephemeral_cookie_manager);
                }
                if !removed.ephemeral_context.is_null() {
                    (state.api.g_object_unref)(removed.ephemeral_context);
                }
            }
            state.clear_web_caches();
            if state.active_idx >= state.tabs.len() {
                state.active_idx = state.tabs.len().saturating_sub(1);
            }
            unsafe {
                (state.api.gtk_notebook_set_current_page)(
                    state.notebook,
                    state.active_idx as c_int,
                );
            }
            state.sync_tab_bar_visibility();
            state.sync_active_header();
            send_response(RpcResponse::ok(id, json!({ "tabs": state.list_tabs() })));
        }
        "set_window_mode" => {
            let target_gui = params.get("gui").and_then(Value::as_bool).unwrap_or(true);
            let steal_focus = params
                .get("steal_focus")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mute_audio = params.get("mute_audio").and_then(Value::as_bool);
            let reparented = state.reparent_window_mode(target_gui, steal_focus, mute_audio);
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": state.gui == target_gui,
                    "gui": state.gui,
                    "reparented": reparented,
                }),
            ));
        }
        "navigate" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("about:blank");
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(25);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            // Cross-origin memory governor: reclaim WebKit caches and recycle heavy renderers on origin switches.
            if let Some(next_origin) = extract_http_origin(url) {
                let prev_origin = state
                    .tabs
                    .get(state.active_idx)
                    .map(|t| t.last_origin.as_str())
                    .unwrap_or("");
                if !prev_origin.is_empty() && prev_origin != next_origin {
                    state.clear_web_caches();
                    let pss_mb = measure_self_tree_pss_mb();
                    if pss_mb > ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB
                        && let Some(term_fn) = state.api.webkit_web_view_terminate_web_process
                    {
                        unsafe { term_fn(view) };
                    }
                }
                if let Some(tab) = state.tabs.get_mut(state.active_idx) {
                    tab.last_origin = next_origin;
                }
            }
            attach_load_waiter(state.api, id, view, timeout, None, None, false, true);
            let c_url = WebKitApi::cstring(url);
            unsafe { (state.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        "history_delta" => {
            let delta = params.get("delta").and_then(Value::as_i64).unwrap_or(0);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            if delta < 0 {
                let can = unsafe { (state.api.webkit_web_view_can_go_back)(view) != 0 };
                if !can {
                    send_response(RpcResponse::err(id, "no previous history entry"));
                    return;
                }
                attach_load_waiter(state.api, id, view, 15, None, None, false, true);
                unsafe { (state.api.webkit_web_view_go_back)(view) };
            } else if delta > 0 {
                let can = unsafe { (state.api.webkit_web_view_can_go_forward)(view) != 0 };
                if !can {
                    send_response(RpcResponse::err(id, "no forward history entry"));
                    return;
                }
                attach_load_waiter(state.api, id, view, 15, None, None, false, true);
                unsafe { (state.api.webkit_web_view_go_forward)(view) };
            } else {
                let (url, title) = state.tab_url_and_title(view);
                send_response(RpcResponse::ok(id, json!({ "url": url, "title": title })));
            }
        }
        "reload" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            attach_load_waiter(state.api, id, view, 20, None, None, false, true);
            unsafe { (state.api.webkit_web_view_reload)(view) };
        }
        "wait_settle_and_url" => {
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(15);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let loading = unsafe { (state.api.webkit_web_view_is_loading)(view) != 0 };
            if loading {
                attach_load_waiter(state.api, id, view, timeout, None, None, false, false);
            } else {
                let holds_view_ref = if let Some(g_ref) = state.api.g_object_ref {
                    unsafe {
                        let _ = g_ref(view);
                    }
                    true
                } else {
                    false
                };
                let waiter = Rc::new(RefCell::new(NavWaiter {
                    api: state.api,
                    req_id: id,
                    view,
                    holds_view_ref,
                    tab_id: None,
                    tab_index: None,
                    isolated: false,
                    timeout_secs: timeout,
                    redirect_retries: 0,
                    require_started: false,
                    saw_started: true,
                    timed_out: true,
                    changed_hid: 0,
                    failed_hid: 0,
                    timeout_sid: 0,
                    commit_settle_sid: 0,
                    done: false,
                }));
                NavWaiter::finish_with_settle(waiter);
            }
        }
        "set_viewport" => {
            let width = params.get("width").and_then(Value::as_i64).unwrap_or(1280) as c_int;
            let height = params.get("height").and_then(Value::as_i64).unwrap_or(840) as c_int;
            state.viewport_width = width.max(320);
            state.viewport_height = height.max(320);
            unsafe {
                // GTK3 shrink algorithm: clear rigid minimum size requests (`-1, -1`) first so
                // `GtkOffscreenWindow` and `GtkWindow` can shrink below prior widths (e.g. 1280 -> 390).
                if let Some(set_req) = state.api.gtk_widget_set_size_request {
                    set_req(state.window, -1, -1);
                    set_req(state.notebook, -1, -1);
                    for tab in &state.tabs {
                        set_req(tab.view, -1, -1);
                    }
                    set_req(state.notebook, state.viewport_width, state.viewport_height);
                    for tab in &state.tabs {
                        set_req(tab.view, state.viewport_width, state.viewport_height);
                    }
                    if !state.gui {
                        set_req(state.window, state.viewport_width, state.viewport_height);
                    }
                }
                (state.api.gtk_window_set_default_size)(
                    state.window,
                    state.viewport_width,
                    state.viewport_height,
                );
                (state.api.gtk_window_resize)(
                    state.window,
                    state.viewport_width,
                    state.viewport_height,
                );
                if let Some(q_resize) = state.api.gtk_widget_queue_resize {
                    q_resize(state.window);
                    q_resize(state.notebook);
                }
                if let Some(iter_do) = state.api.gtk_main_iteration_do {
                    for _ in 0..16 {
                        if iter_do(0) == 0 {
                            break;
                        }
                    }
                }
            }
            send_response(RpcResponse::ok(
                id,
                json!({ "width": state.viewport_width, "height": state.viewport_height }),
            ));
        }
        "set_resource_policy" => {
            let raw = params
                .get("policy")
                .and_then(Value::as_str)
                .unwrap_or("agent_default");
            let norm = raw.trim().to_ascii_lowercase();
            let (full_override, block_imgs) = match norm.as_str() {
                "full_render" | "full" => (true, false),
                "text_only" | "text" => (false, true),
                _ => (false, state.block_images),
            };
            state.full_render_override = full_override;
            let effective_rich = state.gui || state.full_render_override;
            apply_webkit_settings(
                &state.api,
                state.settings,
                effective_rich,
                state.webgl,
                state.disable_gpu,
                block_imgs,
            );
            unsafe {
                let cm = match effective_rich {
                    true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
                    false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
                };
                (state.api.webkit_web_context_set_cache_model)(state.web_context, cm);
            }
            state.sync_headless_asset_filter();
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": true,
                    "policy": norm,
                    "full_render_override": state.full_render_override
                }),
            ));
        }
        "set_user_agent" => {
            let ua = params.get("user_agent").and_then(Value::as_str).unwrap_or("");
            if let Some(set_ua) = state.api.webkit_settings_set_user_agent {
                let effective = match ua.trim().is_empty() {
                    true => ZBROWSER_WEBKIT_DEFAULT_USER_AGENT,
                    false => ua.trim(),
                };
                let c = WebKitApi::cstring(effective);
                unsafe { set_ua(state.settings, c.as_ptr()) };
            }
            send_response(RpcResponse::ok(id, json!({ "user_agent": ua })));
        }
        "set_theme" => {
            if let Ok(theme) = serde_json::from_value::<BrowserThemeColors>(params) {
                apply_theme_css(&state.api, state.chrome.css_provider, &theme);
                for tab in &state.tabs {
                    apply_webview_background(&state.api, tab.view, &theme);
                }
                state.theme = theme;
                send_response(RpcResponse::ok(id, json!({ "ok": true })));
            } else {
                send_response(RpcResponse::err(id, "invalid theme payload"));
            }
        }
        "set_overlay" => {
            if let Ok(cfg_json) = serde_json::to_string(&params) {
                state.overlay_config_json = Some(cfg_json.clone());
                if state.gui
                    && let Some(view) = state.active_view()
                {
                    let expr = format!(
                        "window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({cfg_json})"
                    );
                    fire_and_forget_js(state.api, view, &expr);
                }
                send_response(RpcResponse::ok(id, json!({ "ok": true })));
            } else {
                send_response(RpcResponse::err(id, "invalid overlay payload"));
            }
        }
        "devtools" => {
            let op = params
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or("toggle")
                .trim()
                .to_ascii_lowercase();
            let desired = match op.as_str() {
                "open" | "show" | "on" => Some(true),
                "close" | "hide" | "off" => Some(false),
                _ => None,
            };
            let open = state.toggle_devtools(desired);
            send_response(RpcResponse::ok(id, json!({ "open": open })));
        }
        "eval_bridge" => {
            let expr = params.get("expr").and_then(Value::as_str).unwrap_or("null");
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            eval_async_js(state.api, id, view, expr);
        }
        "mouse_move" => {
            let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let native = synthesize_gdk_motion(&state.api, view, x, y, 0);
            send_response(RpcResponse::ok(
                id,
                json!({ "ok": true, "native": native, "x": x, "y": y }),
            ));
        }
        "mouse_click" => {
            let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            let button = params.get("button").and_then(Value::as_str).unwrap_or("left");
            let click_count = params.get("click_count").and_then(Value::as_u64).unwrap_or(1) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let native =
                synthesize_gdk_click(&state.api, state.window, view, x, y, button, click_count);
            send_response(RpcResponse::ok(
                id,
                json!({ "ok": true, "native": native, "x": x, "y": y }),
            ));
        }
        "drag_drop" => {
            let x1 = params.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
            let y1 = params.get("y1").and_then(Value::as_f64).unwrap_or(0.0);
            let x2 = params.get("x2").and_then(Value::as_f64).unwrap_or(0.0);
            let y2 = params.get("y2").and_then(Value::as_f64).unwrap_or(0.0);
            let steps = params.get("steps").and_then(Value::as_u64).unwrap_or(8) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let native =
                synthesize_gdk_drag(&state.api, state.window, view, x1, y1, x2, y2, steps);
            send_response(RpcResponse::ok(id, json!({ "ok": true, "native": native })));
        }
        "dispatch_key" => {
            let key = params.get("key").and_then(Value::as_str).unwrap_or("Enter");
            let modifiers = params.get("modifiers").and_then(Value::as_u64).unwrap_or(0) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let prev_url = state.tab_url_and_title(view).0;
            let native_ok = synthesize_gdk_key(&state.api, state.window, view, key, modifiers);
            if native_ok {
                if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
                    struct EnterFallbackCtx {
                        api: WebKitApi,
                        req_id: u64,
                        view: *mut c_void,
                        holds_view_ref: bool,
                        prev_url: String,
                        modifiers: u8,
                    }
                    impl Drop for EnterFallbackCtx {
                        fn drop(&mut self) {
                            if self.holds_view_ref && !self.view.is_null() {
                                unsafe { (self.api.g_object_unref)(self.view) };
                                self.holds_view_ref = false;
                                self.view = ptr::null_mut();
                            }
                        }
                    }
                    extern "C" fn destroy_enter_fallback_ctx(data: *mut c_void) {
                        if !data.is_null() {
                            let _ = unsafe { Box::from_raw(data as *mut EnterFallbackCtx) };
                        }
                    }
                    extern "C" fn on_enter_check(user_data: *mut c_void) -> GBoolean {
                        // Borrow only; GLib invokes `destroy_enter_fallback_ctx` on removal.
                        let ctx = unsafe { &*(user_data as *const EnterFallbackCtx) };
                        let tab_alive = ENGINE.with(|cell| {
                            cell.try_borrow()
                                .ok()
                                .and_then(|b| {
                                    b.as_ref()
                                        .map(|st| st.tabs.iter().any(|t| t.view == ctx.view))
                                })
                                .unwrap_or(false)
                        });
                        if !tab_alive {
                            send_response(RpcResponse::err(ctx.req_id, "tab closed"));
                            return G_SOURCE_REMOVE;
                        }
                        let loading =
                            unsafe { (ctx.api.webkit_web_view_is_loading)(ctx.view) != 0 };
                        let cur_url = unsafe {
                            WebKitApi::cstr_to_string((ctx.api.webkit_web_view_get_uri)(ctx.view))
                        };
                        if loading || (!cur_url.is_empty() && cur_url != ctx.prev_url) {
                            send_response(RpcResponse::ok(
                                ctx.req_id,
                                json!({ "ok": true, "native": true }),
                            ));
                        } else {
                            let js = build_key_dispatch_js("Enter", ctx.modifiers);
                            eval_async_js(ctx.api, ctx.req_id, ctx.view, &js);
                        }
                        G_SOURCE_REMOVE
                    }
                    let holds_view_ref = if let Some(g_ref) = state.api.g_object_ref {
                        unsafe {
                            let _ = g_ref(view);
                        }
                        true
                    } else {
                        false
                    };
                    let ctx = Box::new(EnterFallbackCtx {
                        api: state.api,
                        req_id: id,
                        view,
                        holds_view_ref,
                        prev_url,
                        modifiers,
                    });
                    unsafe {
                        (state.api.g_timeout_add_full)(
                            G_PRIORITY_DEFAULT,
                            50,
                            on_enter_check,
                            Box::into_raw(ctx) as *mut c_void,
                            Some(destroy_enter_fallback_ctx),
                        );
                    }
                } else {
                    send_response(RpcResponse::ok(id, json!({ "ok": true, "native": true })));
                }
            } else {
                let js = build_key_dispatch_js(key, modifiers);
                eval_async_js(state.api, id, view, &js);
            }
        }
        "pending_dialog" => {
            let payload = match state.pending_dialog.as_ref() {
                Some(d) => json!({
                    "dialog": {
                        "dialog_type": d.dialog_type,
                        "message": d.message,
                        "url": d.url,
                    }
                }),
                None => json!({ "dialog": Value::Null }),
            };
            send_response(RpcResponse::ok(id, payload));
        }
        "handle_dialog" => {
            let accept = params.get("accept").and_then(Value::as_bool).unwrap_or(true);
            let prompt_text = params.get("prompt_text").and_then(Value::as_str);
            let Some(dlg) = state.pending_dialog.take() else {
                // Also propagate default policy into the non-blocking in-page JS dialog trap.
                if let Some(view) = state.active_view() {
                    let pt = match prompt_text {
                        Some(s) => serde_json::to_string(s).unwrap_or_else(|_| "null".into()),
                        None => "null".into(),
                    };
                    fire_and_forget_js(
                        state.api,
                        view,
                        &format!(
                            "window.__zbrowser && window.__zbrowser.configureDialog && window.__zbrowser.configureDialog({accept}, {pt})"
                        ),
                    );
                }
                send_response(RpcResponse::ok(
                    id,
                    json!({ "handled": true, "configured_in_page_trap": true }),
                ));
                return;
            };
            unsafe {
                if dlg.dialog_type == "confirm" || dlg.dialog_type == "beforeunload" {
                    if let Some(f) = state.api.webkit_script_dialog_confirm_set_confirmed {
                        f(dlg.ptr, i32::from(accept));
                    }
                } else if dlg.dialog_type == "prompt" {
                    if accept {
                        if let Some(f) = state.api.webkit_script_dialog_prompt_set_text {
                            let c = WebKitApi::cstring(prompt_text.unwrap_or(""));
                            f(dlg.ptr, c.as_ptr());
                        }
                    } else if let Some(f) = state.api.webkit_script_dialog_prompt_set_text {
                        f(dlg.ptr, ptr::null());
                    }
                }
                if let Some(close_fn) = state.api.webkit_script_dialog_close {
                    close_fn(dlg.ptr);
                }
                if let Some(unref_fn) = state.api.webkit_script_dialog_unref {
                    unref_fn(dlg.ptr);
                }
            }
            send_response(RpcResponse::ok(id, json!({ "handled": true })));
        }
        "list_cookies" => {
            let cm = state.active_cookie_manager();
            let target_url = params
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| state.active_http_url());
            crate::cookies::list_cookies_async(
                state.api,
                cm,
                id,
                target_url.as_deref(),
                send_response,
            );
        }
        "set_cookies" => {
            let cm = state.active_cookie_manager();
            let raw_cookies = params
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let default_host = params
                .get("url")
                .and_then(Value::as_str)
                .and_then(crate::cookies::extract_http_host)
                .or_else(|| {
                    state
                        .active_http_url()
                        .as_deref()
                        .and_then(crate::cookies::extract_http_host)
                });
            crate::cookies::set_cookies_async(
                state.api,
                cm,
                id,
                raw_cookies,
                default_host,
                send_response,
            );
        }
        "clear_cookies" => {
            let cm = state.active_cookie_manager();
            let target_url = params
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| state.active_http_url());
            crate::cookies::clear_cookies_async(
                state.api,
                cm,
                id,
                target_url.as_deref(),
                send_response,
            );
        }
        "list_downloads" => {
            let items: Vec<Value> = state
                .downloads
                .iter()
                .map(|d| {
                    json!({
                        "guid": d.id,
                        "url": d.url,
                        "filename": d.filename,
                        "saved_path": d.saved_path,
                        "received_bytes": d.received_bytes,
                        "total_bytes": d.received_bytes,
                        "state": d.state,
                    })
                })
                .collect();
            send_response(RpcResponse::ok(id, json!({ "downloads": items })));
        }
        "capture_png" => {
            let full_page = params
                .get("full_page")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let region = match full_page {
                true => WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
                false => WEBKIT_SNAPSHOT_REGION_VISIBLE,
            };
            let ctx = Box::new(SnapshotContext {
                api: state.api,
                req_id: id,
                format: SnapshotOutput::Png,
                width: state.viewport_width,
                height: state.viewport_height,
            });
            unsafe {
                (state.api.webkit_web_view_get_snapshot)(
                    view,
                    region,
                    WEBKIT_SNAPSHOT_OPTIONS_NONE,
                    ptr::null_mut(),
                    on_snapshot_finished,
                    Box::into_raw(ctx) as *mut c_void,
                );
            }
        }
        "print_pdf" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let ctx = Box::new(SnapshotContext {
                api: state.api,
                req_id: id,
                format: SnapshotOutput::Pdf,
                width: state.viewport_width,
                height: state.viewport_height,
            });
            unsafe {
                (state.api.webkit_web_view_get_snapshot)(
                    view,
                    WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
                    WEBKIT_SNAPSHOT_OPTIONS_NONE,
                    ptr::null_mut(),
                    on_snapshot_finished,
                    Box::into_raw(ctx) as *mut c_void,
                );
            }
        }
        "suspend_tab" => {
            let tab_ref = params.get("tab").and_then(Value::as_str).unwrap_or("").trim();
            let target_idx = if let Ok(idx) = tab_ref.parse::<usize>() {
                (idx < state.tabs.len()).then_some(idx)
            } else {
                state.tabs.iter().position(|t| t.id == tab_ref)
            };
            let suspended = match target_idx {
                Some(idx) if idx != state.active_idx => {
                    let view = state.tabs[idx].view;
                    state.tabs[idx].last_origin.clear();
                    let blank = WebKitApi::cstring("about:blank");
                    unsafe {
                        (state.api.webkit_web_view_load_uri)(view, blank.as_ptr());
                        // Terminate the suspended background tab's `WebKitWebProcess` immediately so
                        // 100% of its JS/DOM/image RAM returns to the OS (`reason == 2` skips auto-reload).
                        if let Some(term_fn) = state.api.webkit_web_view_terminate_web_process {
                            term_fn(view);
                        }
                    }
                    state.clear_web_caches();
                    true
                }
                _ => false,
            };
            send_response(RpcResponse::ok(id, json!({ "suspended": suspended })));
        }
        "trim_memory" => {
            let before = measure_self_tree_pss_mb();
            for tab in &state.tabs {
                fire_and_forget_js(
                    state.api,
                    tab.view,
                    "window.__zbrowser && window.__zbrowser.trimMediaAndCaches && window.__zbrowser.trimMediaAndCaches()",
                );
            }
            state.clear_web_caches();
            let after = measure_self_tree_pss_mb();
            send_response(RpcResponse::ok(
                id,
                json!({ "before_pss_mb": before, "after_pss_mb": after }),
            ));
        }
        "ping" => {
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": true,
                    "pid": std::process::id(),
                    "backend": zenko_core::ZBROWSER_BACKEND_ID_WEBKIT,
                    "gui": state.gui,
                    "standalone": state.standalone,
                    "tab_count": state.tabs.len(),
                }),
            ));
        }
        "focus_window" => {
            if state.gui
                && let Some(present) = state.api.gtk_window_present
            {
                unsafe { present(state.window) };
            }
            send_response(RpcResponse::ok(id, json!({ "focused": state.gui })));
        }
        "open_url" => {
            let raw = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let resolved = if raw.is_empty() || raw.eq_ignore_ascii_case(ZBROWSER_START_PAGE_URI) {
                None
            } else {
                normalize_human_url_input_with_engine(raw, &state.search_engine)
                    .or_else(|| Some(raw.to_string()))
            };
            let idx = match resolved.as_deref() {
                Some(u) => state.create_tab(Some(u), false),
                None => {
                    let i = state.create_tab(None, false);
                    state.load_start_page_on_active();
                    i
                }
            };
            let tab_id = state.tabs.get(idx).map(|t| t.id.clone()).unwrap_or_default();
            if state.gui
                && let Some(present) = state.api.gtk_window_present
            {
                unsafe { present(state.window) };
            }
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": true,
                    "tab_id": tab_id,
                    "url": resolved.unwrap_or_else(|| ZBROWSER_START_PAGE_URI.to_string()),
                }),
            ));
        }
        "detach" => {
            state.overlay_config_json = None;
            if let Some(view) = state.active_view() {
                fire_and_forget_js(
                    state.api,
                    view,
                    "if (window.__zbrowser) { window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({active:false}); window.__zbrowser.hideBanner && window.__zbrowser.hideBanner(); }",
                );
            }
            send_response(RpcResponse::ok(id, json!({ "detached": true })));
        }
        "shutdown" => {
            let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
            if state.standalone && crate::ipc::is_socket_request_id(id) && !force {
                state.overlay_config_json = None;
                if let Some(view) = state.active_view() {
                    fire_and_forget_js(
                        state.api,
                        view,
                        "if (window.__zbrowser) { window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({active:false}); window.__zbrowser.hideBanner && window.__zbrowser.hideBanner(); }",
                    );
                }
                send_response(RpcResponse::ok(
                    id,
                    json!({ "shutdown": false, "detached": true }),
                ));
            } else {
                send_response(RpcResponse::ok(id, json!({ "shutdown": true })));
                unsafe { (state.api.gtk_main_quit)() };
            }
        }
        other => {
            send_response(RpcResponse::err(
                id,
                format!("unknown zenko-webkit RPC method `{other}`"),
            ));
        }
    }
}

extern "C" fn on_window_destroy(_widget: *mut c_void, user_data: *mut c_void) {
    let quit_fn: unsafe extern "C" fn() = unsafe { std::mem::transmute(user_data) };
    unsafe { quit_fn() };
}

fn apply_webkit_memory_pressure_diet(api: &WebKitApi, gui: bool) {
    if let (Some(new_fn), Some(set_limit), Some(set_mgr), Some(free_fn)) = (
        api.webkit_memory_pressure_settings_new,
        api.webkit_memory_pressure_settings_set_memory_limit,
        api.webkit_website_data_manager_set_memory_pressure_settings,
        api.webkit_memory_pressure_settings_free,
    ) {
        unsafe {
            let mps = new_fn();
            if !mps.is_null() {
                let (limit_mb, conservative, strict, poll_secs) = match gui {
                    true => (
                        ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB,
                        ZBROWSER_WEBKIT_RAM_CONSERVATIVE_GUI,
                        ZBROWSER_WEBKIT_RAM_STRICT_GUI,
                        ZBROWSER_WEBKIT_RAM_POLL_SECS_GUI,
                    ),
                    false => (
                        ZBROWSER_WEBKIT_RAM_LIMIT_MB,
                        ZBROWSER_WEBKIT_RAM_CONSERVATIVE_HEADLESS,
                        ZBROWSER_WEBKIT_RAM_STRICT_HEADLESS,
                        ZBROWSER_WEBKIT_RAM_POLL_SECS_HEADLESS,
                    ),
                };
                set_limit(mps, limit_mb);
                // WebKit asserts `conservative < strict` (default strict is 0.50), so raise strict FIRST!
                if let Some(set_strict) = api.webkit_memory_pressure_settings_set_strict_threshold {
                    set_strict(mps, strict);
                }
                if let Some(set_cons) =
                    api.webkit_memory_pressure_settings_set_conservative_threshold
                {
                    set_cons(mps, conservative);
                }
                if let Some(set_kill) = api.webkit_memory_pressure_settings_set_kill_threshold {
                    set_kill(mps, 0.0);
                }
                if let Some(set_poll) = api.webkit_memory_pressure_settings_set_poll_interval {
                    set_poll(mps, poll_secs);
                }
                set_mgr(mps);
                free_fn(mps);
            }
        }
    }
}

/// Locks GTK Xft DPI to exact 96 DPI in both headless and GUI modes so host GNOME/Wayland
/// fractional text-scaling-factor (e.g. 1.1x) never shrinks CSS viewports (`1280x840 -> 1163x763`)
/// or offsets CSS-vs-GDK click coordinates. Opt out via `ZENKO_WEBKIT_RESPECT_HOST_DPI=1`.
fn lock_deterministic_screen_dpi(api: &WebKitApi, gui: bool) {
    if gui && env_flag_enabled(ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV) {
        return;
    }
    let pango_dpi = (ZBROWSER_WEBKIT_DEFAULT_DPI as c_int) * ZBROWSER_WEBKIT_DPI_PANGO_SCALE;
    unsafe {
        if let Some(get_screen) = api.gdk_screen_get_default {
            let screen = get_screen();
            if !screen.is_null()
                && let Some(set_res) = api.gdk_screen_set_resolution
            {
                set_res(screen, ZBROWSER_WEBKIT_DEFAULT_DPI);
            }
        }
        if let Some(get_settings) = api.gtk_settings_get_default {
            let gtk_settings = get_settings();
            if !gtk_settings.is_null() {
                let prop = WebKitApi::cstring("gtk-xft-dpi");
                if let Some(set_long) = api.gtk_settings_set_long_property {
                    let origin = WebKitApi::cstring(zenko_core::ZBROWSER_APP_ID);
                    set_long(
                        gtk_settings,
                        prop.as_ptr(),
                        c_long::from(pango_dpi),
                        origin.as_ptr(),
                    );
                } else if let Some(set_prop) = api.g_object_set {
                    set_prop(
                        gtk_settings,
                        prop.as_ptr(),
                        pango_dpi,
                        ptr::null::<c_char>(),
                    );
                }
            }
        }
    }
}

pub fn run_sidecar(cfg: SidecarLaunchConfig) -> Result<(), String> {
    let webgl = env_flag_enabled(ZBROWSER_WEBKIT_ENABLE_WEBGL_ENV);
    let disable_gpu = env_flag_enabled(ZBROWSER_WEBKIT_DISABLE_GPU_ENV);
    let api = WebKitApi::load()?;

    if let Some(set_prg) = api.g_set_prgname {
        let c = WebKitApi::cstring(zenko_core::ZBROWSER_APP_ID);
        unsafe { set_prg(c.as_ptr()) };
    }
    if let Some(set_app) = api.g_set_application_name {
        let c = WebKitApi::cstring(zenko_core::ZBROWSER_APP_NAME);
        unsafe { set_app(c.as_ptr()) };
    }

    let ok = unsafe { (api.gtk_init_check)(ptr::null_mut(), ptr::null_mut()) };
    if ok == 0 {
        return Err(
            "GTK3 display initialization failed (ensure Wayland/X11 display is active or Xvfb is installed for displayless headless mode)".into(),
        );
    }
    lock_deterministic_screen_dpi(&api, cfg.gui);

    let data_dir = cfg.profile_dir.join("webkit_data");
    let cache_dir = cfg.profile_dir.join("webkit_cache");
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = std::fs::create_dir_all(&cache_dir);
    let _ = std::fs::create_dir_all(&cfg.downloads_dir);
    let cookies_path = data_dir.join("cookies.sqlite");

    let k_data = WebKitApi::cstring("base-data-directory");
    let k_cache = WebKitApi::cstring("base-cache-directory");
    let v_data = WebKitApi::cstring(&data_dir.to_string_lossy());
    let v_cache = WebKitApi::cstring(&cache_dir.to_string_lossy());
    let v_cookies = WebKitApi::cstring(&cookies_path.to_string_lossy());

    let (
        window,
        window_destroy_hid,
        notebook,
        website_data_manager,
        web_context,
        cookie_manager,
        user_content,
        settings,
        filter_store,
        filter_store_dir,
        filter_store_ephemeral,
        chrome,
    ) = unsafe {
        apply_webkit_memory_pressure_diet(&api, cfg.gui);
        let wdm = (api.webkit_website_data_manager_new)(
            k_data.as_ptr(),
            v_data.as_ptr(),
            k_cache.as_ptr(),
            v_cache.as_ptr(),
            ptr::null::<c_void>(),
        );
        if cfg.remember_sessions
            && let Some(set_itp) = api.webkit_website_data_manager_set_itp_enabled
        {
            // Disable Intelligent Tracking Prevention on persistent profiles so cross-subdomain
            // OAuth logins (Google <-> YouTube, GitHub, Microsoft) stay remembered across restarts.
            set_itp(wdm, 0);
        }
        let cm = (api.webkit_website_data_manager_get_cookie_manager)(wdm);
        if !cm.is_null() {
            (api.webkit_cookie_manager_set_persistent_storage)(
                cm,
                v_cookies.as_ptr(),
                WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE,
            );
            if cfg.remember_sessions
                && let Some(set_pol) = api.webkit_cookie_manager_set_accept_policy
            {
                set_pol(cm, WEBKIT_COOKIE_POLICY_ACCEPT_ALWAYS);
            }
            if let Some(g_ref) = api.g_object_ref {
                let _ = g_ref(cm);
            }
        }
        let web_context = (api.webkit_web_context_new_with_website_data_manager)(wdm);
        // Use full `WEB_BROWSER` cache model in GUI mode so MSE/media subresources stay stable
        // during long playback; keep zero-BFCache `DOCUMENT_VIEWER` in headless mode for low RAM.
        let initial_cache_model = match cfg.gui {
            true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
            false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
        };
        (api.webkit_web_context_set_cache_model)(web_context, initial_cache_model);
        let sig_dl = WebKitApi::cstring("download-started");
        (api.g_signal_connect_data)(
            web_context,
            sig_dl.as_ptr(),
            on_download_started as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );

        let user_content = create_bridge_ucm(&api, ptr::null_mut(), ptr::null_mut());
        let (filter_store, filter_store_dir, filter_store_ephemeral) =
            create_filter_store(&api, &cfg.profile_dir);

        let settings = (api.webkit_settings_new)();
        (api.g_object_ref_sink)(settings);
        apply_webkit_settings(&api, settings, cfg.gui, webgl, disable_gpu, cfg.block_images);

        let (window, chrome, window_destroy_hid) = create_container_window(
            &api,
            cfg.gui,
            cfg.width,
            cfg.height,
            cfg.no_focus_steal,
            false,
            &cfg.theme,
        );

        let notebook = (api.gtk_notebook_new)();
        set_widget_name(&api, notebook, "zenko-notebook");
        (api.gtk_notebook_set_show_tabs)(notebook, 0);
        (api.gtk_notebook_set_show_border)(notebook, 0);
        if let Some(scroll_fn) = api.gtk_notebook_set_scrollable {
            scroll_fn(notebook, 1);
        }
        if let Some(set_req) = api.gtk_widget_set_size_request {
            set_req(notebook, cfg.width.max(320), cfg.height.max(320));
        }
        let sig_switch = WebKitApi::cstring("switch-page");
        (api.g_signal_connect_data)(
            notebook,
            sig_switch.as_ptr(),
            on_notebook_switch_page as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );
        if !chrome.content_box.is_null()
            && let Some(pack) = api.gtk_box_pack_start
        {
            pack(chrome.content_box, notebook, 1, 1, 0);
        } else {
            (api.gtk_container_add)(window, notebook);
        }

        (
            window,
            window_destroy_hid,
            notebook,
            wdm,
            web_context,
            cm,
            user_content,
            settings,
            filter_store,
            filter_store_dir,
            filter_store_ephemeral,
            chrome,
        )
    };

    let (headless_filter_id, headless_filter_rules) =
        headless_asset_filter_spec(cfg.block_images);

    let mut state = EngineState {
        api,
        gui: cfg.gui,
        standalone: cfg.standalone,
        full_render_override: false,
        webgl,
        disable_gpu,
        block_images: cfg.block_images,
        block_trackers: cfg.block_trackers,
        mute_audio: cfg.mute_audio,
        no_focus_steal: cfg.no_focus_steal,
        viewport_width: cfg.width.max(320),
        viewport_height: cfg.height.max(320),
        web_process_crash_count: 0,
        data_dir: cfg.data_dir,
        downloads_dir: cfg.downloads_dir,
        search_engine: cfg.search_engine,
        remember_sessions: cfg.remember_sessions,
        restore_session: cfg.restore_session,
        debug_logging: cfg.debug_logging,
        window,
        window_destroy_hid,
        notebook,
        website_data_manager,
        web_context,
        cookie_manager,
        user_content,
        settings,
        filter_store,
        filter_store_dir,
        filter_store_ephemeral,
        compiled_filter: ptr::null_mut(),
        headless_asset_filter: ptr::null_mut(),
        headless_asset_filter_id: headless_filter_id.clone(),
        chrome,
        last_header_key: String::new(),
        theme: cfg.theme,
        overlay_config_json: None,
        devtools_open: false,
        tabs: Vec::new(),
        active_idx: 0,
        next_tab_seq: 0,
        next_dl_seq: 0,
        pending_dialog: None,
        pending_vault_login: None,
        downloads: Vec::new(),
        closed_tabs: Vec::new(),
    };
    let initial_urls = cfg.initial_urls;
    if !initial_urls.is_empty() {
        for raw in &initial_urls {
            if let Some(u) = normalize_human_url_input_with_engine(raw, &state.search_engine) {
                state.create_tab(Some(&u), false);
            }
        }
        if state.tabs.is_empty() {
            state.create_tab(None, false);
            if state.gui {
                state.load_start_page_on_active();
            }
        }
    } else if state.gui && state.restore_session {
        let restored = state.load_saved_session_urls();
        if restored.is_empty() {
            state.create_tab(None, false);
            state.load_start_page_on_active();
        } else {
            for u in restored {
                state.create_tab(Some(&u), false);
            }
        }
    } else {
        state.create_tab(None, false);
        if state.gui {
            state.load_start_page_on_active();
        }
    }
    if state.gui {
        state.refresh_autocomplete();
    }
    unsafe { (api.gtk_widget_show_all)(state.window) };
    if let Some(view) = state.active_view() {
        apply_webkit_focus_state(&api, state.window, view, true);
    }

    let start_filter_store = state.filter_store;
    let load_trackers = state.block_trackers;
    ENGINE.with(|cell| {
        *cell.borrow_mut() = Some(state);
    });
    if !start_filter_store.is_null() {
        if load_trackers {
            let (tracker_id, tracker_rules) = tracker_filter_spec();
            load_or_compile_filter_async(
                &api,
                start_filter_store,
                tracker_id,
                tracker_rules,
                on_tracker_filter_ready,
            );
        }
        load_or_compile_filter_async(
            &api,
            start_filter_store,
            headless_filter_id,
            headless_filter_rules,
            on_headless_asset_filter_ready,
        );
    }

    let idle_fn = api.g_idle_add;
    let ready_payload = json!({
        "ready": true,
        "backend": zenko_core::ZBROWSER_BACKEND_ID_WEBKIT,
        "gui": cfg.gui,
        "standalone": cfg.standalone,
        "pid": std::process::id(),
        "offscreen": !cfg.gui && api.gtk_offscreen_window_new.is_some(),
        "block_trackers": cfg.block_trackers,
        "remember_sessions": cfg.remember_sessions,
        "debug_logging": cfg.debug_logging,
    });

    crate::ipc::set_stdout_rpc_enabled(!cfg.standalone);

    if let Some(ref sock_path) = cfg.ipc_socket_path {
        if let Err(err) = crate::ipc::start_ipc_socket_server(
            sock_path,
            ready_payload.clone(),
            move |req| {
                let ev = Box::new(IncomingEvent::Rpc(req));
                unsafe { idle_fn(on_idle_dispatch, Box::into_raw(ev) as *mut c_void) };
            },
        ) {
            eprintln!("zenko-browser IPC socket warning: {err}");
        }
    }

    if !cfg.standalone {
        std::thread::spawn(move || {
            let stdin = io::stdin();
            for line_res in stdin.lock().lines() {
                let Ok(line) = line_res else {
                    break;
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<RpcRequest>(trimmed) {
                    Ok(req) => {
                        let ev = Box::new(IncomingEvent::Rpc(req));
                        unsafe { idle_fn(on_idle_dispatch, Box::into_raw(ev) as *mut c_void) };
                    }
                    Err(e) => {
                        send_response(RpcResponse::err(0, format!("invalid RPC JSON: {e}")));
                    }
                }
            }
            let eof = Box::new(IncomingEvent::Eof);
            unsafe { idle_fn(on_idle_dispatch, Box::into_raw(eof) as *mut c_void) };
        });

        send_json_line(&ready_payload);
    }

    unsafe { (api.gtk_main)() };

    crate::ipc::cleanup_bound_socket();

    ENGINE.with(|cell| {
        if let Some(mut st) = cell.borrow_mut().take() {
            st.pending_vault_login = None;
            if st.gui {
                st.save_session_urls();
            }
            unsafe {
                if let Some(dlg) = st.pending_dialog.take() {
                    if let Some(close_fn) = st.api.webkit_script_dialog_close {
                        close_fn(dlg.ptr);
                    }
                    if let Some(unref_fn) = st.api.webkit_script_dialog_unref {
                        unref_fn(dlg.ptr);
                    }
                }
                for tab in st.tabs.drain(..) {
                    if !tab.ephemeral_ucm.is_null() {
                        (st.api.g_object_unref)(tab.ephemeral_ucm);
                    }
                    if !tab.ephemeral_cookie_manager.is_null() {
                        (st.api.g_object_unref)(tab.ephemeral_cookie_manager);
                    }
                    if !tab.ephemeral_context.is_null() {
                        (st.api.g_object_unref)(tab.ephemeral_context);
                    }
                }
                if !st.compiled_filter.is_null()
                    && let Some(unref_f) = st.api.webkit_user_content_filter_unref
                {
                    unref_f(st.compiled_filter);
                }
                if !st.headless_asset_filter.is_null()
                    && let Some(unref_f) = st.api.webkit_user_content_filter_unref
                {
                    unref_f(st.headless_asset_filter);
                }
                if !st.filter_store.is_null() {
                    (st.api.g_object_unref)(st.filter_store);
                }
                if st.filter_store_ephemeral
                    && let Some(ref dir) = st.filter_store_dir
                {
                    let _ = std::fs::remove_dir_all(dir);
                }
                if !st.chrome.css_provider.is_null() {
                    (st.api.g_object_unref)(st.chrome.css_provider);
                }
                (st.api.g_object_unref)(st.settings);
                (st.api.g_object_unref)(st.user_content);
                if !st.cookie_manager.is_null() {
                    (st.api.g_object_unref)(st.cookie_manager);
                }
                if !st.website_data_manager.is_null() {
                    (st.api.g_object_unref)(st.website_data_manager);
                }
                (st.api.g_object_unref)(st.web_context);
            }
        }
    });
    Ok(())
}
