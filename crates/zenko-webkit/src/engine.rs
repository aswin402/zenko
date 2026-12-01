//! Event-driven GTK3 + WebKit2GTK-4.1 browser engine running on the GTK main thread.
//! Communicates with the parent `zenko-browser` via 1-line NDJSON over stdin/stdout.
//! Supports minimal theme-matched GTK3 chrome, native GDK pointer/key synthesis, WebKit DevTools,
//! JS script-dialog interception, jailed download tracking, and in-memory Cairo PDF export.

#![cfg(target_os = "linux")]

use crate::chrome::{
    ChromeHandles, apply_theme_css, attach_minimal_chrome, make_clean_tab_title, set_widget_name,
    update_header_title,
};
use crate::ffi::{
    CAIRO_FORMAT_ARGB32, CAIRO_STATUS_SUCCESS, G_SOURCE_REMOVE, GBoolean, GDK_2BUTTON_PRESS,
    GDK_BUTTON_PRESS, GDK_BUTTON_RELEASE, GDK_BUTTON1_MASK, GDK_BUTTON2_MASK, GDK_BUTTON3_MASK,
    GDK_KEY_PRESS, GDK_KEY_RELEASE, GDK_MOTION_NOTIFY, GError, GTK_WINDOW_TOPLEVEL, GdkEventButton,
    GdkEventMotion, GdkRGBA, GtkAllocation, WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
    WEBKIT_CACHE_MODEL_WEB_BROWSER, WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE, WEBKIT_LOAD_FINISHED,
    WEBKIT_SCRIPT_DIALOG_ALERT, WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM,
    WEBKIT_SCRIPT_DIALOG_CONFIRM, WEBKIT_SCRIPT_DIALOG_PROMPT, WEBKIT_SNAPSHOT_OPTIONS_NONE,
    WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT, WEBKIT_SNAPSHOT_REGION_VISIBLE,
    WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES, WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START, WebKitApi,
};
use crate::protocol::{
    RpcRequest, RpcResponse, SidecarTab, build_key_dispatch_js, map_key_descriptor,
};
use base64::Engine;
use libc::{c_char, c_int, c_uint, c_ulong, c_void};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use zenko_core::{
    BrowserThemeColors, ZBROWSER_BRIDGE_VERSION, ZBROWSER_WEBKIT_DEFAULT_DPI,
    ZBROWSER_WEBKIT_DEFAULT_USER_AGENT, ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB,
    ZBROWSER_WEBKIT_MAX_AUTO_RELOAD_ON_CRASH, ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES,
    ZBROWSER_WEBKIT_NAV_SETTLE_MS, ZBROWSER_WEBKIT_RAM_LIMIT_MB, parse_hex_rgb,
};

const ZBROWSER_BRIDGE_JS: &str = include_str!("../../zenko-browser/src/bridge.js");

pub struct SidecarLaunchConfig {
    pub gui: bool,
    pub profile_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub width: i32,
    pub height: i32,
    pub block_images: bool,
    pub mute_audio: bool,
    pub no_focus_steal: bool,
    pub theme: BrowserThemeColors,
}

struct TabEntry {
    id: String,
    view: *mut c_void,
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

struct EngineState {
    api: WebKitApi,
    gui: bool,
    mute_audio: bool,
    viewport_width: i32,
    viewport_height: i32,
    web_process_crash_count: u8,
    downloads_dir: PathBuf,
    window: *mut c_void,
    notebook: *mut c_void,
    web_context: *mut c_void,
    user_content: *mut c_void,
    settings: *mut c_void,
    chrome: ChromeHandles,
    theme: BrowserThemeColors,
    overlay_config_json: Option<String>,
    devtools_open: bool,
    tabs: Vec<TabEntry>,
    active_idx: usize,
    next_tab_seq: u64,
    next_dl_seq: u64,
    pending_dialog: Option<PendingScriptDialog>,
    downloads: Vec<TrackedDownload>,
}

static STDOUT_LOCK: Mutex<()> = Mutex::new(());

fn send_json_line(val: &Value) {
    let _guard = STDOUT_LOCK.lock();
    let mut out = io::stdout().lock();
    if let Ok(line) = serde_json::to_string(val) {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

fn send_json_event(val: Value) {
    send_json_line(&val);
}

fn send_response(resp: RpcResponse) {
    if let Ok(val) = serde_json::to_value(resp) {
        send_json_line(&val);
    }
}

thread_local! {
    static ENGINE: RefCell<Option<EngineState>> = const { RefCell::new(None) };
}

fn on_chrome_nav_action(action: &'static str) {
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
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

extern "C" fn on_view_title_changed(view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let borrow = cell.borrow();
        let Some(state) = borrow.as_ref() else {
            return;
        };
        let (url, title) = state.tab_url_and_title(view);
        let label = make_clean_tab_title(&title, &url);
        if let Some(set_tab) = state.api.gtk_notebook_set_tab_label_text {
            let c = WebKitApi::cstring(&label);
            unsafe { set_tab(state.notebook, view, c.as_ptr()) };
        }
        if state.active_view() == Some(view) {
            update_header_title(&state.api, &state.chrome, &title, &url);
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

fn fire_and_forget_js(api: WebKitApi, view: *mut c_void, expr: &str) {
    let wrapped = format!(
        "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) {{\n{ZBROWSER_BRIDGE_JS}\n}}\nreturn await (\n{expr}\n);"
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
/// and triggers a bounded automatic reload when an HTTP(S) tab was active so the view
/// recovers instead of remaining dead on a blank backing store.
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
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        url = unsafe { WebKitApi::cstr_to_string((state.api.webkit_web_view_get_uri)(view)) };
        let recoverable_url = url.starts_with("http://") || url.starts_with("https://");
        if reason != 2
            && recoverable_url
            && state.web_process_crash_count < ZBROWSER_WEBKIT_MAX_AUTO_RELOAD_ON_CRASH
        {
            state.web_process_crash_count = state.web_process_crash_count.saturating_add(1);
            unsafe { (state.api.webkit_web_view_reload)(view) };
            reloaded = true;
        }
    });
    send_json_line(&json!({
        "event": "web_process_terminated",
        "reason": reason_str,
        "code": reason,
        "url": url,
        "auto_reloaded": reloaded,
    }));
}

/// Automatically re-applies the active Border Beam / Aura + Bibata Cursor + Floating Menu
/// whenever any document finishes loading in GUI mode so overlays never vanish on navigation,
/// and resets the WebProcess crash recovery counter on clean page load completion.
extern "C" fn on_view_load_overlay_sync(
    view: *mut c_void,
    load_event: c_int,
    _user: *mut c_void,
) {
    if load_event != WEBKIT_LOAD_FINISHED {
        return;
    }
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.web_process_crash_count = 0;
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

extern "C" fn on_script_dialog(
    view: *mut c_void,
    dialog: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if dialog.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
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
            // Release any previously held dialog cleanly before replacing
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
            state.pending_dialog = Some(PendingScriptDialog {
                ptr: held,
                dialog_type: dtype.clone(),
                message: message.clone(),
                url: url.clone(),
            });
            send_json_line(&json!({
                "event": "script_dialog",
                "dialog_type": dtype,
                "message": message,
                "url": url,
            }));
        }
        // Return TRUE to handle asynchronously without popping a blocking modal GTK dialog.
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
        let mut borrow = cell.borrow_mut();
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
        }
    });
}

extern "C" fn on_download_finished(download: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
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
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.state = "failed".into();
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
        let mut borrow = cell.borrow_mut();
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

impl EngineState {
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

    fn create_tab(&mut self, initial_url: Option<&str>) -> usize {
        self.next_tab_seq += 1;
        let id = format!("wk-tab-{}", self.next_tab_seq);
        let p_ctx = WebKitApi::cstring("web-context");
        let p_ucm = WebKitApi::cstring("user-content-manager");
        let p_set = WebKitApi::cstring("settings");
        let view = unsafe {
            let vtype = (self.api.webkit_web_view_get_type)();
            (self.api.g_object_new_3props)(
                vtype,
                p_ctx.as_ptr(),
                self.web_context,
                p_ucm.as_ptr(),
                self.user_content,
                p_set.as_ptr(),
                self.settings,
                ptr::null(),
            )
        };
        let lbl_c = WebKitApi::cstring("New Tab");
        let label = unsafe { (self.api.gtk_label_new)(lbl_c.as_ptr()) };
        let page_idx = unsafe {
            let idx = (self.api.gtk_notebook_append_page)(self.notebook, view, label);
            (self.api.gtk_widget_show)(view);
            (self.api.gtk_notebook_set_current_page)(self.notebook, idx);
            idx.max(0) as usize
        };
        apply_webview_background(&self.api, view, &self.theme);
        if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
            unsafe { set_muted(view, i32::from(self.mute_audio)) };
        }
        let sig_title = WebKitApi::cstring("notify::title");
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
        if let Some(url) = initial_url {
            let c_url = WebKitApi::cstring(url);
            unsafe { (self.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        self.tabs.push(TabEntry { id, view });
        self.active_idx = page_idx.min(self.tabs.len().saturating_sub(1));
        self.sync_tab_bar_visibility();
        self.sync_active_header();
        self.active_idx
    }

    fn active_view(&self) -> Option<*mut c_void> {
        self.tabs
            .get(self.active_idx)
            .or_else(|| self.tabs.first())
            .map(|t| t.view)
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
                SidecarTab {
                    id: tab.id.clone(),
                    index: idx,
                    title,
                    url,
                    active: idx == self.active_idx,
                }
            })
            .collect()
    }
}

/// Resolves the default GDK pointer device for native event synthesis.
fn default_pointer_device(api: &WebKitApi) -> *mut c_void {
    let (Some(disp_fn), Some(seat_fn), Some(ptr_fn)) = (
        api.gdk_display_get_default,
        api.gdk_display_get_default_seat,
        api.gdk_seat_get_pointer,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let disp = disp_fn();
        if disp.is_null() {
            return ptr::null_mut();
        }
        let seat = seat_fn(disp);
        if seat.is_null() {
            return ptr::null_mut();
        }
        ptr_fn(seat)
    }
}

fn gdk_event_timestamp_ms() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    let origin = START.get_or_init(Instant::now);
    1000u32.wrapping_add(origin.elapsed().as_millis() as u32)
}

/// Translates WebKit viewport CSS `(x, y)` coordinates into exact `GdkWindow`-local
/// and root coordinates, properly accounting for GTK3 CSD shadows, HeaderBar height,
/// and notebook tab bar offsets when `WebKitWebView` shares its toplevel `GdkWindow`
/// (critical on Wayland and GTK3 CSD windows!).
fn widget_to_gdk_window_coords(
    api: &WebKitApi,
    view: *mut c_void,
    x: f64,
    y: f64,
) -> Option<(*mut c_void, f64, f64, f64, f64)> {
    let get_win = api.gtk_widget_get_window?;
    unsafe {
        let gdk_win = get_win(view);
        if gdk_win.is_null() {
            return None;
        }
        let has_window = api
            .gtk_widget_get_has_window
            .map(|f| f(view) != 0)
            .unwrap_or(false);
        let toplevel = api
            .gtk_widget_get_toplevel
            .map(|f| f(view))
            .unwrap_or(ptr::null_mut());
        let top_win = match toplevel.is_null() {
            true => ptr::null_mut(),
            false => get_win(toplevel),
        };
        let (dx, dy) = if !has_window || (!top_win.is_null() && gdk_win == top_win) {
            let mut tx: c_int = 0;
            let mut ty: c_int = 0;
            let translated = if !toplevel.is_null()
                && let Some(tr_fn) = api.gtk_widget_translate_coordinates
            {
                tr_fn(view, toplevel, 0, 0, &mut tx, &mut ty) != 0
            } else {
                false
            };
            if translated {
                (f64::from(tx), f64::from(ty))
            } else if let Some(alloc_fn) = api.gtk_widget_get_allocation {
                let mut alloc = GtkAllocation {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                };
                alloc_fn(view, &mut alloc);
                (f64::from(alloc.x), f64::from(alloc.y))
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };
        let win_x = x + dx;
        let win_y = y + dy;
        let (ox, oy) = match api.gdk_window_get_origin {
            Some(orig_fn) => {
                let mut rx: c_int = 0;
                let mut ry: c_int = 0;
                let _ = orig_fn(gdk_win, &mut rx, &mut ry);
                (f64::from(rx), f64::from(ry))
            }
            None => (0.0, 0.0),
        };
        Some((gdk_win, win_x, win_y, ox + win_x, oy + win_y))
    }
}

/// Dispatches a genuine OS-level GDK3 `GDK_MOTION_NOTIFY` event to `WebKitWebView`.
fn synthesize_gdk_motion(api: &WebKitApi, view: *mut c_void, x: f64, y: f64, state: u32) -> bool {
    let (Some(ev_new), Some(ev_free), Some(do_ev)) = (
        api.gdk_event_new,
        api.gdk_event_free,
        api.gtk_main_do_event,
    ) else {
        return false;
    };
    let Some((gdk_win, win_x, win_y, root_x, root_y)) =
        widget_to_gdk_window_coords(api, view, x, y)
    else {
        return false;
    };
    unsafe {
        let ev = ev_new(GDK_MOTION_NOTIFY);
        if ev.is_null() {
            return false;
        }
        if let Some(ref_fn) = api.g_object_ref {
            let _ = ref_fn(gdk_win);
        }
        let dev = default_pointer_device(api);
        if !dev.is_null()
            && let Some(set_dev) = api.gdk_event_set_device
        {
            set_dev(ev, dev);
        }
        let m = &mut *(ev as *mut GdkEventMotion);
        m.window = gdk_win;
        m.send_event = 1;
        m.time = gdk_event_timestamp_ms();
        m.x = win_x;
        m.y = win_y;
        m.state = state;
        m.is_hint = 0;
        m.x_root = root_x;
        m.y_root = root_y;
        do_ev(ev);
        ev_free(ev);
        true
    }
}

/// Dispatches a genuine OS-level GDK3 mouse press/release sequence (`isTrusted === true`).
fn synthesize_gdk_click(
    api: &WebKitApi,
    view: *mut c_void,
    x: f64,
    y: f64,
    button: &str,
    click_count: u8,
) -> bool {
    let (Some(ev_new), Some(ev_free), Some(do_ev)) = (
        api.gdk_event_new,
        api.gdk_event_free,
        api.gtk_main_do_event,
    ) else {
        return false;
    };
    let (gdk_btn, btn_mask) = match button.trim().to_ascii_lowercase().as_str() {
        "middle" => (2u32, GDK_BUTTON2_MASK),
        "right" => (3u32, GDK_BUTTON3_MASK),
        _ => (1u32, GDK_BUTTON1_MASK),
    };
    let Some((gdk_win, win_x, win_y, root_x, root_y)) =
        widget_to_gdk_window_coords(api, view, x, y)
    else {
        return false;
    };
    unsafe {
        if let Some(grab) = api.gtk_widget_grab_focus {
            grab(view);
        }
        let _ = synthesize_gdk_motion(api, view, x, y, 0);
        let dev = default_pointer_device(api);
        let count = click_count.clamp(1, 2);

        let emit_btn = |ev_type: c_int, state: u32| {
            let ev = ev_new(ev_type);
            if ev.is_null() {
                return;
            }
            if let Some(ref_fn) = api.g_object_ref {
                let _ = ref_fn(gdk_win);
            }
            if !dev.is_null()
                && let Some(set_dev) = api.gdk_event_set_device
            {
                set_dev(ev, dev);
            }
            let b = &mut *(ev as *mut GdkEventButton);
            b.window = gdk_win;
            b.send_event = 1;
            b.time = gdk_event_timestamp_ms();
            b.x = win_x;
            b.y = win_y;
            b.state = state;
            b.button = gdk_btn;
            b.x_root = root_x;
            b.y_root = root_y;
            do_ev(ev);
            ev_free(ev);
        };

        emit_btn(GDK_BUTTON_PRESS, 0);
        emit_btn(GDK_BUTTON_RELEASE, btn_mask);
        if count >= 2 {
            emit_btn(GDK_BUTTON_PRESS, 0);
            emit_btn(GDK_2BUTTON_PRESS, 0);
            emit_btn(GDK_BUTTON_RELEASE, btn_mask);
        }
        true
    }
}

/// Dispatches an interpolated native GDK3 drag-and-drop pointer sequence.
fn synthesize_gdk_drag(
    api: &WebKitApi,
    view: *mut c_void,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    steps: u8,
) -> bool {
    let (Some(ev_new), Some(ev_free), Some(do_ev)) = (
        api.gdk_event_new,
        api.gdk_event_free,
        api.gtk_main_do_event,
    ) else {
        return false;
    };
    let Some((gdk_win, win_x1, win_y1, root_x1, root_y1)) =
        widget_to_gdk_window_coords(api, view, x1, y1)
    else {
        return false;
    };
    let Some((_, win_x2, win_y2, root_x2, root_y2)) =
        widget_to_gdk_window_coords(api, view, x2, y2)
    else {
        return false;
    };
    unsafe {
        let dev = default_pointer_device(api);
        let emit_btn = |ev_type: c_int, wx: f64, wy: f64, rx: f64, ry: f64, state: u32| {
            let ev = ev_new(ev_type);
            if ev.is_null() {
                return;
            }
            if let Some(ref_fn) = api.g_object_ref {
                let _ = ref_fn(gdk_win);
            }
            if !dev.is_null()
                && let Some(set_dev) = api.gdk_event_set_device
            {
                set_dev(ev, dev);
            }
            let b = &mut *(ev as *mut GdkEventButton);
            b.window = gdk_win;
            b.send_event = 1;
            b.time = gdk_event_timestamp_ms();
            b.x = wx;
            b.y = wy;
            b.state = state;
            b.button = 1;
            b.x_root = rx;
            b.y_root = ry;
            do_ev(ev);
            ev_free(ev);
        };
        let _ = synthesize_gdk_motion(api, view, x1, y1, 0);
        emit_btn(GDK_BUTTON_PRESS, win_x1, win_y1, root_x1, root_y1, 0);
        let n = steps.clamp(2, 24);
        for i in 1..=n {
            let t = f64::from(i) / f64::from(n);
            let xi = x1 + (x2 - x1) * t;
            let yi = y1 + (y2 - y1) * t;
            let _ = synthesize_gdk_motion(api, view, xi, yi, GDK_BUTTON1_MASK);
        }
        emit_btn(
            GDK_BUTTON_RELEASE,
            win_x2,
            win_y2,
            root_x2,
            root_y2,
            GDK_BUTTON1_MASK,
        );
        true
    }
}

/// Dispatches native GTK key press + release into the WebView via `gtk_test_widget_send_key`.
fn synthesize_gtk_key(api: &WebKitApi, view: *mut c_void, key: &str, modifiers: u8) -> bool {
    let Some(send_key) = api.gtk_test_widget_send_key else {
        return false;
    };
    let (_, _, _, keyval) = map_key_descriptor(key);
    if keyval == 0 {
        return false;
    }
    let mut gdk_mods: c_uint = 0;
    if (modifiers & 8) != 0 {
        gdk_mods |= 1; // GDK_SHIFT_MASK
    }
    if (modifiers & 2) != 0 {
        gdk_mods |= 1 << 2; // GDK_CONTROL_MASK
    }
    if (modifiers & 1) != 0 {
        gdk_mods |= 1 << 3; // GDK_MOD1_MASK (Alt)
    }
    if (modifiers & 4) != 0 {
        gdk_mods |= 1 << 26; // GDK_SUPER_MASK
    }
    unsafe {
        if let Some(grab) = api.gtk_widget_grab_focus {
            grab(view);
        }
        let pressed = send_key(view, keyval, gdk_mods, GDK_KEY_PRESS) != 0;
        let _ = send_key(view, keyval, gdk_mods, GDK_KEY_RELEASE);
        pressed
    }
}

struct NavWaiter {
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    timeout_secs: u64,
    redirect_retries: u8,
    require_started: bool,
    saw_started: bool,
    changed_hid: c_ulong,
    failed_hid: c_ulong,
    timeout_sid: c_uint,
    done: bool,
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
                (self.api.g_source_remove)(self.timeout_sid);
                self.timeout_sid = 0;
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
            (api.g_timeout_add)(
                ZBROWSER_WEBKIT_NAV_SETTLE_MS,
                on_nav_settle_done,
                Box::into_raw(boxed) as *mut c_void,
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
    let waiter_rc = unsafe { *Box::from_raw(user_data as *mut Rc<RefCell<NavWaiter>>) };
    let (api, req_id, view, tab_id, tab_index, timeout_secs, redirect_retries) = {
        let w = waiter_rc.borrow();
        (
            w.api,
            w.req_id,
            w.view,
            w.tab_id.clone(),
            w.tab_index,
            w.timeout_secs,
            w.redirect_retries,
        )
    };
    // Client-side or HTTP redirect started during settle window (e.g. YouTube `&themeRefresh=1`):
    // wait for the redirected document to finish loading before returning refs/URL.
    let still_loading = unsafe { (api.webkit_web_view_is_loading)(view) != 0 };
    if still_loading && redirect_retries < ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES {
        attach_load_waiter_inner(
            api,
            req_id,
            view,
            timeout_secs.clamp(4, 12),
            tab_id,
            tab_index,
            false,
            redirect_retries.saturating_add(1),
        );
        return G_SOURCE_REMOVE;
    }
    let url = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_uri)(view)) };
    let title = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_title)(view)) };
    ENGINE.with(|cell| {
        if let Some(st) = cell.borrow().as_ref() {
            let lbl = make_clean_tab_title(&title, &url);
            if let Some(set_tab) = st.api.gtk_notebook_set_tab_label_text {
                let c = WebKitApi::cstring(&lbl);
                unsafe { set_tab(st.notebook, view, c.as_ptr()) };
            }
            if st.active_view() == Some(view) {
                update_header_title(&st.api, &st.chrome, &title, &url);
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
    }
    send_response(RpcResponse::ok(req_id, payload));
    G_SOURCE_REMOVE
}

extern "C" fn on_load_changed(_view: *mut c_void, load_event: c_int, user_data: *mut c_void) {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    if load_event == 0 || load_event == 2 {
        waiter_rc.borrow_mut().saw_started = true;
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
    let waiter_rc = unsafe { *Box::from_raw(user_data as *mut Rc<RefCell<NavWaiter>>) };
    {
        let mut w = waiter_rc.borrow_mut();
        w.timeout_sid = 0;
    }
    NavWaiter::finish_with_settle(waiter_rc);
    G_SOURCE_REMOVE
}

fn attach_load_waiter(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    timeout_secs: u64,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    require_started: bool,
) {
    attach_load_waiter_inner(
        api,
        req_id,
        view,
        timeout_secs,
        tab_id,
        tab_index,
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
    require_started: bool,
    redirect_retries: u8,
) {
    let waiter = Rc::new(RefCell::new(NavWaiter {
        api,
        req_id,
        view,
        tab_id,
        tab_index,
        timeout_secs,
        redirect_retries,
        require_started,
        saw_started: false,
        changed_hid: 0,
        failed_hid: 0,
        timeout_sid: 0,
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
        let timeout_ms = (timeout_secs.clamp(2, 45) * 1000) as c_uint;
        let timeout_sid = (api.g_timeout_add)(timeout_ms, on_nav_timeout, timeout_ptr);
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

struct EvalContext {
    api: WebKitApi,
    req_id: u64,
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
    send_response(RpcResponse::ok(ctx.req_id, out_val));
}

fn eval_async_js(api: WebKitApi, req_id: u64, view: *mut c_void, expr: &str) {
    let wrapped = format!(
        "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) {{\n{ZBROWSER_BRIDGE_JS}\n}}\nreturn await (\n{expr}\n);"
    );
    let c_body = WebKitApi::cstring(&wrapped);
    let ctx = Box::new(EvalContext { api, req_id });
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
    let event = unsafe { *Box::from_raw(user_data as *mut IncomingEvent) };
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match event {
            IncomingEvent::Eof => {
                unsafe { (state.api.gtk_main_quit)() };
            }
            IncomingEvent::Rpc(req) => handle_rpc(state, req),
        }
    });
    G_SOURCE_REMOVE
}

fn handle_rpc(state: &mut EngineState, req: RpcRequest) {
    let id = req.id;
    let params = req.params;
    match req.method.as_str() {
        "list_tabs" => {
            let tabs = state.list_tabs();
            send_response(RpcResponse::ok(id, json!({ "tabs": tabs })));
        }
        "open_tab" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("about:blank");
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(25);
            let idx = state.create_tab(None);
            let tab_id = state.tabs[idx].id.clone();
            let view = state.tabs[idx].view;
            attach_load_waiter(state.api, id, view, timeout, Some(tab_id), Some(idx), true);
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
                let blank = WebKitApi::cstring("about:blank");
                unsafe { (state.api.webkit_web_view_load_uri)(view, blank.as_ptr()) };
                state.sync_active_header();
                send_response(RpcResponse::ok(id, json!({ "tabs": state.list_tabs() })));
                return;
            }
            let removed = state.tabs.remove(idx);
            unsafe {
                (state.api.gtk_notebook_remove_page)(state.notebook, idx as c_int);
                (state.api.gtk_widget_destroy)(removed.view);
                if let Some(trim_fn) = state.api.malloc_trim {
                    let _ = trim_fn(0);
                }
            }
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
            attach_load_waiter(state.api, id, view, timeout, None, None, true);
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
                attach_load_waiter(state.api, id, view, 15, None, None, true);
                unsafe { (state.api.webkit_web_view_go_back)(view) };
            } else if delta > 0 {
                let can = unsafe { (state.api.webkit_web_view_can_go_forward)(view) != 0 };
                if !can {
                    send_response(RpcResponse::err(id, "no forward history entry"));
                    return;
                }
                attach_load_waiter(state.api, id, view, 15, None, None, true);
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
            attach_load_waiter(state.api, id, view, 20, None, None, true);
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
                attach_load_waiter(state.api, id, view, timeout, None, None, false);
            } else {
                let waiter = Rc::new(RefCell::new(NavWaiter {
                    api: state.api,
                    req_id: id,
                    view,
                    tab_id: None,
                    tab_index: None,
                    timeout_secs: timeout,
                    redirect_retries: 0,
                    require_started: false,
                    saw_started: true,
                    changed_hid: 0,
                    failed_hid: 0,
                    timeout_sid: 0,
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
                (state.api.gtk_window_resize)(
                    state.window,
                    state.viewport_width,
                    state.viewport_height,
                );
            }
            send_response(RpcResponse::ok(id, json!({ "width": width, "height": height })));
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
            send_response(RpcResponse::ok(id, json!({ "ok": true, "native": native, "x": x, "y": y })));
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
            let native = synthesize_gdk_click(&state.api, view, x, y, button, click_count);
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
            let native = synthesize_gdk_drag(&state.api, view, x1, y1, x2, y2, steps);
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
            let native_ok = synthesize_gtk_key(&state.api, view, key, modifiers);
            if native_ok {
                // For Enter, wait briefly (50ms) to check if native GTK Enter already triggered
                // navigation/loading so we never double-submit forms, falling back to SPA JS submit otherwise.
                if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
                    struct EnterFallbackCtx {
                        api: WebKitApi,
                        req_id: u64,
                        view: *mut c_void,
                        prev_url: String,
                        modifiers: u8,
                    }
                    extern "C" fn on_enter_check(user_data: *mut c_void) -> GBoolean {
                        let ctx = unsafe { *Box::from_raw(user_data as *mut EnterFallbackCtx) };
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
                    let ctx = Box::new(EnterFallbackCtx {
                        api: state.api,
                        req_id: id,
                        view,
                        prev_url,
                        modifiers,
                    });
                    unsafe {
                        (state.api.g_timeout_add)(
                            50,
                            on_enter_check,
                            Box::into_raw(ctx) as *mut c_void,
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
                send_response(RpcResponse::err(id, "no active JavaScript dialog"));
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
                    let blank = WebKitApi::cstring("about:blank");
                    unsafe {
                        (state.api.webkit_web_view_load_uri)(view, blank.as_ptr());
                        if let Some(trim_fn) = state.api.malloc_trim {
                            let _ = trim_fn(0);
                        }
                    }
                    true
                }
                _ => false,
            };
            send_response(RpcResponse::ok(id, json!({ "suspended": suspended })));
        }
        "shutdown" => {
            send_response(RpcResponse::ok(id, json!({ "shutdown": true })));
            unsafe { (state.api.gtk_main_quit)() };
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
                let limit_mb = match gui {
                    true => ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB,
                    false => ZBROWSER_WEBKIT_RAM_LIMIT_MB,
                };
                set_limit(mps, limit_mb);
                // WebKit asserts `conservative < strict` (default strict is 0.50), so raise strict FIRST!
                if let Some(set_strict) = api.webkit_memory_pressure_settings_set_strict_threshold {
                    set_strict(mps, 0.80);
                }
                if let Some(set_cons) = api.webkit_memory_pressure_settings_set_conservative_threshold {
                    set_cons(mps, 0.55);
                }
                if let Some(set_kill) = api.webkit_memory_pressure_settings_set_kill_threshold {
                    set_kill(mps, 0.0);
                }
                set_mgr(mps);
                free_fn(mps);
            }
        }
    }
}

/// Ensures virtual/Xvfb displays report a positive 96 DPI resolution so fonts and CSS
/// layout metrics render accurately instead of collapsing on `-1.0` unset DPI screens.
fn ensure_positive_screen_dpi(api: &WebKitApi) {
    let Some(get_screen) = api.gdk_screen_get_default else {
        return;
    };
    unsafe {
        let screen = get_screen();
        let needs_dpi = match (screen.is_null(), api.gdk_screen_get_resolution) {
            (false, Some(get_res)) => {
                let cur = get_res(screen);
                if cur <= 0.0 {
                    if let Some(set_res) = api.gdk_screen_set_resolution {
                        set_res(screen, ZBROWSER_WEBKIT_DEFAULT_DPI);
                    }
                    true
                } else {
                    false
                }
            }
            _ => true,
        };
        if needs_dpi
            && let (Some(get_settings), Some(set_int)) =
                (api.gtk_settings_get_default, api.g_object_set_int)
        {
            let gtk_settings = get_settings();
            if !gtk_settings.is_null() {
                let prop = WebKitApi::cstring("gtk-xft-dpi");
                let pango_dpi = (ZBROWSER_WEBKIT_DEFAULT_DPI as c_int) * 1024;
                set_int(gtk_settings, prop.as_ptr(), pango_dpi, ptr::null());
            }
        }
    }
}

pub fn run_sidecar(cfg: SidecarLaunchConfig) -> Result<(), String> {
    let api = WebKitApi::load()?;

    if cfg.gui {
        crate::chrome::install_xdg_app_icon_and_desktop();
    }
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
            "GTK3 display initialization failed (ensure Xvfb is installed for headless mode or DISPLAY/WAYLAND_DISPLAY is active for GUI mode)".into(),
        );
    }
    ensure_positive_screen_dpi(&api);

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

    let (window, notebook, web_context, user_content, settings, chrome) = unsafe {
        apply_webkit_memory_pressure_diet(&api, cfg.gui);
        let wdm = (api.webkit_website_data_manager_new_2props)(
            k_data.as_ptr(),
            v_data.as_ptr(),
            k_cache.as_ptr(),
            v_cache.as_ptr(),
            ptr::null(),
        );
        let cm = (api.webkit_website_data_manager_get_cookie_manager)(wdm);
        if !cm.is_null() {
            (api.webkit_cookie_manager_set_persistent_storage)(
                cm,
                v_cookies.as_ptr(),
                WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE,
            );
        }
        let web_context = (api.webkit_web_context_new_with_website_data_manager)(wdm);
        (api.webkit_web_context_set_cache_model)(
            web_context,
            match cfg.gui {
                true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
                false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
            },
        );
        let sig_dl = WebKitApi::cstring("download-started");
        (api.g_signal_connect_data)(
            web_context,
            sig_dl.as_ptr(),
            on_download_started as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );
        (api.g_object_unref)(wdm);

        let user_content = (api.webkit_user_content_manager_new)();
        let bridge_c = WebKitApi::cstring(ZBROWSER_BRIDGE_JS);
        let script = (api.webkit_user_script_new)(
            bridge_c.as_ptr(),
            WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
            WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START,
            ptr::null(),
            ptr::null(),
        );
        (api.webkit_user_content_manager_add_script)(user_content, script);
        (api.webkit_user_script_unref)(script);

        let settings = (api.webkit_settings_new)();
        (api.g_object_ref_sink)(settings);
        if cfg.block_images && !cfg.gui {
            (api.webkit_settings_set_auto_load_images)(settings, 0);
        }
        if let Some(set_media) = api.webkit_settings_set_enable_media {
            set_media(settings, 1);
        }
        if let Some(set_ms) = api.webkit_settings_set_enable_mediasource {
            set_ms(settings, 1);
        }
        if let Some(set_inline) = api.webkit_settings_set_media_playback_allows_inline {
            set_inline(settings, 1);
        }
        if let Some(set_gesture) = api.webkit_settings_set_media_playback_requires_user_gesture {
            set_gesture(settings, 0);
        }
        if let Some(set_gl) = api.webkit_settings_set_enable_webgl {
            set_gl(settings, 1);
        }
        if let Some(set_wa) = api.webkit_settings_set_enable_webaudio {
            set_wa(settings, 1);
        }
        if let Some(set_em) = api.webkit_settings_set_enable_encrypted_media {
            set_em(settings, 1);
        }
        if let Some(set_smooth) = api.webkit_settings_set_enable_smooth_scrolling {
            set_smooth(settings, 1);
        }
        if let Some(set_ua) = api.webkit_settings_set_user_agent {
            let ua_c = WebKitApi::cstring(ZBROWSER_WEBKIT_DEFAULT_USER_AGENT);
            set_ua(settings, ua_c.as_ptr());
        }
        if cfg.gui
            && let Some(set_dev) = api.webkit_settings_set_enable_developer_extras
        {
            set_dev(settings, 1);
        }

        let window = (api.gtk_window_new)(GTK_WINDOW_TOPLEVEL);
        let title_c = WebKitApi::cstring("Zenko Browser");
        (api.gtk_window_set_title)(window, title_c.as_ptr());
        (api.gtk_window_set_default_size)(window, cfg.width.max(320), cfg.height.max(320));
        (api.gtk_window_resize)(window, cfg.width.max(320), cfg.height.max(320));
        let chrome = if cfg.gui {
            if cfg.no_focus_steal {
                (api.gtk_window_set_focus_on_map)(window, 0);
            }
            attach_minimal_chrome(
                &api,
                window,
                &cfg.theme,
                send_json_event,
                on_chrome_nav_action,
            )
        } else {
            ChromeHandles::default()
        };

        let notebook = (api.gtk_notebook_new)();
        set_widget_name(&api, notebook, "zenko-notebook");
        (api.gtk_notebook_set_show_tabs)(notebook, 0);
        (api.gtk_notebook_set_show_border)(notebook, 0);
        if let Some(scroll_fn) = api.gtk_notebook_set_scrollable {
            scroll_fn(notebook, 1);
        }
        (api.gtk_container_add)(window, notebook);

        let sig_destroy = WebKitApi::cstring("destroy");
        (api.g_signal_connect_data)(
            window,
            sig_destroy.as_ptr(),
            on_window_destroy as *const c_void,
            api.gtk_main_quit as *mut c_void,
            ptr::null(),
            0,
        );

        (window, notebook, web_context, user_content, settings, chrome)
    };

    let mut state = EngineState {
        api,
        gui: cfg.gui,
        mute_audio: cfg.mute_audio,
        viewport_width: cfg.width.max(320),
        viewport_height: cfg.height.max(320),
        web_process_crash_count: 0,
        downloads_dir: cfg.downloads_dir,
        window,
        notebook,
        web_context,
        user_content,
        settings,
        chrome,
        theme: cfg.theme,
        overlay_config_json: None,
        devtools_open: false,
        tabs: Vec::new(),
        active_idx: 0,
        next_tab_seq: 0,
        next_dl_seq: 0,
        pending_dialog: None,
        downloads: Vec::new(),
    };
    state.create_tab(None);
    unsafe { (api.gtk_widget_show_all)(state.window) };

    ENGINE.with(|cell| {
        *cell.borrow_mut() = Some(state);
    });

    let idle_fn = api.g_idle_add;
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

    send_json_line(&json!({
        "ready": true,
        "backend": zenko_core::ZBROWSER_BACKEND_ID_WEBKIT,
        "gui": cfg.gui,
    }));

    unsafe { (api.gtk_main)() };

    ENGINE.with(|cell| {
        if let Some(mut st) = cell.borrow_mut().take() {
            unsafe {
                if let Some(dlg) = st.pending_dialog.take() {
                    if let Some(close_fn) = st.api.webkit_script_dialog_close {
                        close_fn(dlg.ptr);
                    }
                    if let Some(unref_fn) = st.api.webkit_script_dialog_unref {
                        unref_fn(dlg.ptr);
                    }
                }
                if !st.chrome.css_provider.is_null() {
                    (st.api.g_object_unref)(st.chrome.css_provider);
                }
                (st.api.g_object_unref)(st.settings);
                (st.api.g_object_unref)(st.user_content);
                (st.api.g_object_unref)(st.web_context);
            }
        }
    });
    Ok(())
}
