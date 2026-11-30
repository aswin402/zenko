//! Event-driven GTK3 + WebKit2GTK-4.1 browser engine running on the GTK main thread.
//! Communicates with the parent `zenko-browser` via 1-line NDJSON over stdin/stdout.

#![cfg(target_os = "linux")]

use crate::ffi::{
    CAIRO_STATUS_SUCCESS, G_SOURCE_REMOVE, GBoolean, GError, GTK_WINDOW_TOPLEVEL,
    WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER, WEBKIT_CACHE_MODEL_WEB_BROWSER,
    WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE, WEBKIT_LOAD_FINISHED,
    WEBKIT_SNAPSHOT_OPTIONS_NONE, WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
    WEBKIT_SNAPSHOT_REGION_VISIBLE, WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
    WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START, WebKitApi,
};
use crate::protocol::{RpcRequest, RpcResponse, SidecarTab, build_key_dispatch_js};
use base64::Engine;
use libc::{c_char, c_int, c_uint, c_ulong, c_void};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::ptr;
use std::rc::Rc;
use std::sync::Mutex;

const ZBROWSER_BRIDGE_JS: &str = include_str!("../../zenko-browser/src/bridge.js");

pub struct SidecarLaunchConfig {
    pub gui: bool,
    pub profile_dir: PathBuf,
    pub width: i32,
    pub height: i32,
    pub block_images: bool,
    pub no_focus_steal: bool,
}

struct TabEntry {
    id: String,
    view: *mut c_void,
}

struct EngineState {
    api: WebKitApi,
    window: *mut c_void,
    notebook: *mut c_void,
    web_context: *mut c_void,
    user_content: *mut c_void,
    settings: *mut c_void,
    tabs: Vec<TabEntry>,
    active_idx: usize,
    next_tab_seq: u64,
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

fn send_response(resp: RpcResponse) {
    if let Ok(val) = serde_json::to_value(resp) {
        send_json_line(&val);
    }
}

thread_local! {
    static ENGINE: RefCell<Option<EngineState>> = const { RefCell::new(None) };
}

impl EngineState {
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
        let lbl_c = WebKitApi::cstring(&id);
        let label = unsafe { (self.api.gtk_label_new)(lbl_c.as_ptr()) };
        let page_idx = unsafe {
            let idx = (self.api.gtk_notebook_append_page)(self.notebook, view, label);
            (self.api.gtk_widget_show)(view);
            (self.api.gtk_notebook_set_current_page)(self.notebook, idx);
            idx.max(0) as usize
        };
        if let Some(url) = initial_url {
            let c_url = WebKitApi::cstring(url);
            unsafe { (self.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        self.tabs.push(TabEntry { id, view });
        self.active_idx = page_idx.min(self.tabs.len().saturating_sub(1));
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

struct NavWaiter {
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    tab_id: Option<String>,
    tab_index: Option<usize>,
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
        // Brief 200ms hydration settle before returning URL/title to caller (matches CDP backend).
        let api = waiter_rc.borrow().api;
        let boxed = Box::new(waiter_rc);
        unsafe {
            (api.g_timeout_add)(200, on_nav_settle_done, Box::into_raw(boxed) as *mut c_void);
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
    let (api, req_id, view, tab_id, tab_index) = {
        let w = waiter_rc.borrow();
        (w.api, w.req_id, w.view, w.tab_id.clone(), w.tab_index)
    };
    let url = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_uri)(view)) };
    let title = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_title)(view)) };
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
    // WebKitLoadEvent: 0=STARTED, 1=REDIRECTED, 2=COMMITTED, 3=FINISHED.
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
    // Ignore benign frame-load-interrupted/cancelled notices during redirects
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
    // Even if subresources are still streaming, return current loaded document cleanly.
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
    let waiter = Rc::new(RefCell::new(NavWaiter {
        api,
        req_id,
        view,
        tab_id,
        tab_index,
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
    // Ensure bridge is installed even on `about:blank` or after hard reloads, then await `expr`.
    let wrapped = format!(
        "if (!window.__zbrowser || window.__zbrowser.__v !== 1) {{\n{ZBROWSER_BRIDGE_JS}\n}}\nreturn await (\n{expr}\n);"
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

struct SnapshotContext {
    api: WebKitApi,
    req_id: u64,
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
    let surface =
        unsafe { (ctx.api.webkit_web_view_get_snapshot_finish)(source_obj, res, &mut err) };
    if !err.is_null() {
        let msg = unsafe { ctx.api.take_gerror(err) };
        if !surface.is_null() {
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
        }
        send_response(RpcResponse::err(ctx.req_id, msg));
        return;
    }
    if surface.is_null() {
        send_response(RpcResponse::err(
            ctx.req_id,
            "WebKit snapshot returned null Cairo surface",
        ));
        return;
    }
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
                // Keep one blank tab alive so the GTK window stays reusable
                let view = state.tabs[0].view;
                let blank = WebKitApi::cstring("about:blank");
                unsafe { (state.api.webkit_web_view_load_uri)(view, blank.as_ptr()) };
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
            unsafe {
                (state.api.gtk_window_resize)(state.window, width.max(320), height.max(320));
            }
            send_response(RpcResponse::ok(id, json!({ "width": width, "height": height })));
        }
        "eval_bridge" => {
            let expr = params
                .get("expr")
                .and_then(Value::as_str)
                .unwrap_or("null");
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            eval_async_js(state.api, id, view, expr);
        }
        "dispatch_key" => {
            let key = params.get("key").and_then(Value::as_str).unwrap_or("Enter");
            let modifiers = params.get("modifiers").and_then(Value::as_u64).unwrap_or(0) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let js = build_key_dispatch_js(key, modifiers);
            eval_async_js(state.api, id, view, &js);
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

struct TakeoverBarCtx {
    api: WebKitApi,
    header_bar: *mut c_void,
}

extern "C" fn on_takeover_toggled(button: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const TakeoverBarCtx) };
    let active = ctx
        .api
        .gtk_toggle_button_get_active
        .map(|f| unsafe { f(button) != 0 })
        .unwrap_or(false);
    let (btn_lbl, sub_lbl) = match active {
        true => ("Hand Back to Zenko", "Human Control Active"),
        false => ("Take Over", "Zenko Active"),
    };
    if let Some(set_lbl) = ctx.api.gtk_button_set_label {
        let c = WebKitApi::cstring(btn_lbl);
        unsafe { set_lbl(button, c.as_ptr()) };
    }
    if let Some(set_sub) = ctx.api.gtk_header_bar_set_subtitle {
        let c = WebKitApi::cstring(sub_lbl);
        unsafe { set_sub(ctx.header_bar, c.as_ptr()) };
    }
    send_json_line(&json!({
        "event": "human_takeover_toggled",
        "human_control": active,
    }));
}

extern "C" fn on_window_destroy(_widget: *mut c_void, user_data: *mut c_void) {
    let quit_fn: unsafe extern "C" fn() = unsafe { std::mem::transmute(user_data) };
    unsafe { quit_fn() };
}

fn apply_webkit_memory_pressure_diet(api: &WebKitApi) {
    if let (Some(new_fn), Some(set_limit), Some(set_mgr), Some(free_fn)) = (
        api.webkit_memory_pressure_settings_new,
        api.webkit_memory_pressure_settings_set_memory_limit,
        api.webkit_website_data_manager_set_memory_pressure_settings,
        api.webkit_memory_pressure_settings_free,
    ) {
        unsafe {
            let mps = new_fn();
            if !mps.is_null() {
                set_limit(mps, zenko_core::ZBROWSER_WEBKIT_RAM_LIMIT_MB);
                if let Some(set_cons) = api.webkit_memory_pressure_settings_set_conservative_threshold {
                    set_cons(mps, 0.50);
                }
                if let Some(set_strict) = api.webkit_memory_pressure_settings_set_strict_threshold {
                    set_strict(mps, 0.75);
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

fn attach_gui_takeover_header_bar(api: &WebKitApi, window: *mut c_void) {
    if let (
        Some(hb_new),
        Some(hb_title),
        Some(hb_sub),
        Some(hb_close),
        Some(hb_pack),
        Some(win_titlebar),
        Some(toggle_new),
    ) = (
        api.gtk_header_bar_new,
        api.gtk_header_bar_set_title,
        api.gtk_header_bar_set_subtitle,
        api.gtk_header_bar_set_show_close_button,
        api.gtk_header_bar_pack_end,
        api.gtk_window_set_titlebar,
        api.gtk_toggle_button_new_with_label,
    ) {
        unsafe {
            let hb = hb_new();
            let title_c = WebKitApi::cstring("Zenko Browser");
            let sub_c = WebKitApi::cstring("Zenko Active");
            let btn_c = WebKitApi::cstring("Take Over");
            hb_title(hb, title_c.as_ptr());
            hb_sub(hb, sub_c.as_ptr());
            hb_close(hb, 1);

            let btn = toggle_new(btn_c.as_ptr());
            let ctx = Box::new(TakeoverBarCtx {
                api: *api,
                header_bar: hb,
            });
            let sig = WebKitApi::cstring("toggled");
            (api.g_signal_connect_data)(
                btn,
                sig.as_ptr(),
                on_takeover_toggled as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            hb_pack(hb, btn);
            win_titlebar(window, hb);
        }
    }
}

pub fn run_sidecar(cfg: SidecarLaunchConfig) -> Result<(), String> {
    let api = WebKitApi::load()?;

    let ok = unsafe { (api.gtk_init_check)(ptr::null_mut(), ptr::null_mut()) };
    if ok == 0 {
        return Err(
            "GTK3 display initialization failed (ensure Xvfb is installed for headless mode or DISPLAY/WAYLAND_DISPLAY is active for GUI mode)".into(),
        );
    }

    let data_dir = cfg.profile_dir.join("webkit_data");
    let cache_dir = cfg.profile_dir.join("webkit_cache");
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = std::fs::create_dir_all(&cache_dir);
    let cookies_path = data_dir.join("cookies.sqlite");

    let k_data = WebKitApi::cstring("base-data-directory");
    let k_cache = WebKitApi::cstring("base-cache-directory");
    let v_data = WebKitApi::cstring(&data_dir.to_string_lossy());
    let v_cache = WebKitApi::cstring(&cache_dir.to_string_lossy());
    let v_cookies = WebKitApi::cstring(&cookies_path.to_string_lossy());

    let (window, notebook, web_context, user_content, settings) = unsafe {
        apply_webkit_memory_pressure_diet(&api);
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
        if cfg.gui
            && let Some(set_gesture) = api.webkit_settings_set_media_playback_requires_user_gesture
        {
            set_gesture(settings, 0);
        }

        let window = (api.gtk_window_new)(GTK_WINDOW_TOPLEVEL);
        let title_c = WebKitApi::cstring("Zenko Browser (WebKit2GTK)");
        (api.gtk_window_set_title)(window, title_c.as_ptr());
        (api.gtk_window_set_default_size)(window, cfg.width.max(320), cfg.height.max(320));
        (api.gtk_window_resize)(window, cfg.width.max(320), cfg.height.max(320));
        if cfg.gui {
            if cfg.no_focus_steal {
                (api.gtk_window_set_focus_on_map)(window, 0);
            }
            attach_gui_takeover_header_bar(&api, window);
        }

        let notebook = (api.gtk_notebook_new)();
        (api.gtk_notebook_set_show_tabs)(notebook, match cfg.gui { true => 1, false => 0 });
        (api.gtk_notebook_set_show_border)(notebook, 0);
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

        (window, notebook, web_context, user_content, settings)
    };

    let mut state = EngineState {
        api,
        window,
        notebook,
        web_context,
        user_content,
        settings,
        tabs: Vec::new(),
        active_idx: 0,
        next_tab_seq: 0,
    };
    state.create_tab(None);
    unsafe { (api.gtk_widget_show_all)(state.window) };

    ENGINE.with(|cell| {
        *cell.borrow_mut() = Some(state);
    });

    // Spawn event-driven stdin reader thread; posts parsed RPC frames into GTK main loop via `g_idle_add`.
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

    // Signal readiness to parent `WebKitBackend`.
    send_json_line(&json!({
        "ready": true,
        "backend": zenko_core::ZBROWSER_BACKEND_ID_WEBKIT,
        "gui": cfg.gui,
    }));

    unsafe { (api.gtk_main)() };

    // Release GObject references cleanly on exit.
    ENGINE.with(|cell| {
        if let Some(st) = cell.borrow_mut().take() {
            unsafe {
                (st.api.g_object_unref)(st.settings);
                (st.api.g_object_unref)(st.user_content);
                (st.api.g_object_unref)(st.web_context);
            }
        }
    });
    Ok(())
}
