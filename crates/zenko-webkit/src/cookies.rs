//! Native `WebKitCookieManager` + `SoupCookie` async RPC handlers for `zenko-webkit`.
//! Provides full `HttpOnly`, `Secure`, domain/path cookie read/write/clear parity
//! with Chromium CDP without relying on `document.cookie`.

#![cfg(target_os = "linux")]

use crate::ffi::{GError, GList, WebKitApi};
use crate::protocol::RpcResponse;
use libc::{c_int, c_void};
use serde_json::{Value, json};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

const SOUP_COOKIE_MAX_AGE_SESSION: c_int = -1;

struct ListCookiesCtx {
    api: WebKitApi,
    req_id: u64,
    used_all: bool,
    send_resp: fn(RpcResponse),
}

struct AddCookiesChain {
    api: WebKitApi,
    cm: *mut c_void,
    req_id: u64,
    cookies: Vec<*mut c_void>,
    cursor: usize,
    applied: usize,
    send_resp: fn(RpcResponse),
}

struct ClearCookiesFetchCtx {
    api: WebKitApi,
    cm: *mut c_void,
    req_id: u64,
    used_all: bool,
    send_resp: fn(RpcResponse),
}

struct DeleteCookiesChain {
    api: WebKitApi,
    cm: *mut c_void,
    req_id: u64,
    cookies: Vec<*mut c_void>,
    cursor: usize,
    deleted: usize,
    send_resp: fn(RpcResponse),
}

fn is_http_url(u: &str) -> bool {
    u.starts_with("http://") || u.starts_with("https://")
}

/// Extracts hostname (without `:port` or brackets) from an HTTP(S) URL without regex.
pub fn extract_http_host(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .find(']')
            .map(|end| &host_port[1..end])
            .unwrap_or("")
    } else {
        host_port
            .rsplit_once(':')
            .map(|(h, _)| h)
            .unwrap_or(host_port)
    };
    let clean = host.trim().to_ascii_lowercase();
    (!clean.is_empty()).then_some(clean)
}

fn resolve_cookie_domain(cookie: &Value, default_host: Option<&str>) -> Option<String> {
    if let Some(d) = cookie
        .get("domain")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(d.to_string());
    }
    if let Some(u) = cookie.get("url").and_then(Value::as_str)
        && let Some(h) = extract_http_host(u)
    {
        return Some(h);
    }
    default_host.map(String::from)
}

fn compute_max_age(cookie: &Value) -> c_int {
    let Some(exp) = cookie.get("expires").and_then(Value::as_f64) else {
        return SOUP_COOKIE_MAX_AGE_SESSION;
    };
    if !exp.is_finite() || exp <= 0.0 {
        return SOUP_COOKIE_MAX_AGE_SESSION;
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let delta = (exp - now_secs).round();
    if delta <= 0.0 {
        return 1;
    }
    (delta.min(c_int::MAX as f64)) as c_int
}

unsafe fn read_soup_cookie_json(api: &WebKitApi, cookie: *mut c_void) -> Option<Value> {
    if cookie.is_null() {
        return None;
    }
    let (Some(get_name), Some(get_val)) = (api.soup_cookie_get_name, api.soup_cookie_get_value)
    else {
        return None;
    };
    let name = unsafe { WebKitApi::cstr_to_string(get_name(cookie)) };
    if name.is_empty() {
        return None;
    }
    let value = unsafe { WebKitApi::cstr_to_string(get_val(cookie)) };
    let domain = api
        .soup_cookie_get_domain
        .map(|f| unsafe { WebKitApi::cstr_to_string(f(cookie)) })
        .unwrap_or_default();
    let path = api
        .soup_cookie_get_path
        .map(|f| unsafe { WebKitApi::cstr_to_string(f(cookie)) })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/".into());
    let secure = api
        .soup_cookie_get_secure
        .map(|f| unsafe { f(cookie) != 0 })
        .unwrap_or(false);
    let http_only = api
        .soup_cookie_get_http_only
        .map(|f| unsafe { f(cookie) != 0 })
        .unwrap_or(false);
    Some(json!({
        "name": name,
        "value": value,
        "domain": domain,
        "path": path,
        "secure": secure,
        "httpOnly": http_only,
    }))
}

pub fn list_cookies_async(
    api: WebKitApi,
    cm: *mut c_void,
    req_id: u64,
    url: Option<&str>,
    send_resp: fn(RpcResponse),
) {
    let has_soup_read = api.soup_cookie_get_name.is_some()
        && api.soup_cookie_get_value.is_some()
        && api.soup_cookie_free.is_some()
        && api.g_list_free_full.is_some();
    if cm.is_null() || !has_soup_read {
        send_resp(RpcResponse::ok(
            req_id,
            json!({ "supported": false, "cookies": [] }),
        ));
        return;
    }

    if let Some(target_url) = url.filter(|u| is_http_url(u))
        && let (Some(get_fn), Some(_fin_fn)) = (
            api.webkit_cookie_manager_get_cookies,
            api.webkit_cookie_manager_get_cookies_finish,
        )
    {
        let c_uri = WebKitApi::cstring(target_url);
        let ctx = Box::new(ListCookiesCtx {
            api,
            req_id,
            used_all: false,
            send_resp,
        });
        unsafe {
            get_fn(
                cm,
                c_uri.as_ptr(),
                ptr::null_mut(),
                on_list_cookies_done,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
        return;
    }

    if let (Some(get_all_fn), Some(_fin_all_fn)) = (
        api.webkit_cookie_manager_get_all_cookies,
        api.webkit_cookie_manager_get_all_cookies_finish,
    ) {
        let ctx = Box::new(ListCookiesCtx {
            api,
            req_id,
            used_all: true,
            send_resp,
        });
        unsafe {
            get_all_fn(
                cm,
                ptr::null_mut(),
                on_list_cookies_done,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
        return;
    }

    send_resp(RpcResponse::ok(
        req_id,
        json!({ "supported": true, "cookies": [] }),
    ));
}

extern "C" fn on_list_cookies_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { *Box::from_raw(user_data as *mut ListCookiesCtx) };
    let finish_fn = match ctx.used_all {
        true => ctx.api.webkit_cookie_manager_get_all_cookies_finish,
        false => ctx.api.webkit_cookie_manager_get_cookies_finish,
    };
    let Some(fin) = finish_fn else {
        (ctx.send_resp)(RpcResponse::ok(
            ctx.req_id,
            json!({ "supported": false, "cookies": [] }),
        ));
        return;
    };
    let mut err: *mut GError = ptr::null_mut();
    let list = unsafe { fin(source_obj, res, &mut err) };
    if !err.is_null() {
        let msg = unsafe { ctx.api.take_gerror(err) };
        (ctx.send_resp)(RpcResponse::err(ctx.req_id, msg));
        return;
    }
    let mut out = Vec::new();
    let mut cur: *mut GList = list;
    while !cur.is_null() {
        let cookie_ptr = unsafe { (*cur).data };
        if let Some(val) = unsafe { read_soup_cookie_json(&ctx.api, cookie_ptr) } {
            out.push(val);
        }
        cur = unsafe { (*cur).next };
    }
    if !list.is_null()
        && let (Some(free_full), Some(soup_free)) =
            (ctx.api.g_list_free_full, ctx.api.soup_cookie_free)
    {
        unsafe { free_full(list, soup_free as *const c_void) };
    }
    (ctx.send_resp)(RpcResponse::ok(
        ctx.req_id,
        json!({ "supported": true, "cookies": out }),
    ));
}

pub fn set_cookies_async(
    api: WebKitApi,
    cm: *mut c_void,
    req_id: u64,
    raw_cookies: Vec<Value>,
    default_host: Option<String>,
    send_resp: fn(RpcResponse),
) {
    let (Some(soup_new), Some(soup_free), Some(_add_fn), Some(_add_fin)) = (
        api.soup_cookie_new,
        api.soup_cookie_free,
        api.webkit_cookie_manager_add_cookie,
        api.webkit_cookie_manager_add_cookie_finish,
    ) else {
        send_resp(RpcResponse::ok(
            req_id,
            json!({ "supported": false, "applied": 0 }),
        ));
        return;
    };
    if cm.is_null() {
        send_resp(RpcResponse::ok(
            req_id,
            json!({ "supported": false, "applied": 0 }),
        ));
        return;
    }

    let mut built: Vec<*mut c_void> = Vec::with_capacity(raw_cookies.len());
    for c in &raw_cookies {
        let Some(name) = c
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let value = c.get("value").and_then(Value::as_str).unwrap_or("");
        let Some(domain) = resolve_cookie_domain(c, default_host.as_deref()) else {
            continue;
        };
        let path = c
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("/");
        let secure = c.get("secure").and_then(Value::as_bool).unwrap_or(false);
        let http_only = c
            .get("httpOnly")
            .or_else(|| c.get("http_only"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let max_age = compute_max_age(c);

        let c_name = WebKitApi::cstring(name);
        let c_val = WebKitApi::cstring(value);
        let c_dom = WebKitApi::cstring(&domain);
        let c_path = WebKitApi::cstring(path);
        let cookie_ptr = unsafe {
            soup_new(
                c_name.as_ptr(),
                c_val.as_ptr(),
                c_dom.as_ptr(),
                c_path.as_ptr(),
                max_age,
            )
        };
        if cookie_ptr.is_null() {
            continue;
        }
        unsafe {
            if let Some(set_sec) = api.soup_cookie_set_secure {
                set_sec(cookie_ptr, i32::from(secure));
            }
            if let Some(set_ho) = api.soup_cookie_set_http_only {
                set_ho(cookie_ptr, i32::from(http_only));
            }
        }
        built.push(cookie_ptr);
    }

    if built.is_empty() {
        send_resp(RpcResponse::ok(
            req_id,
            json!({ "supported": true, "applied": 0 }),
        ));
        return;
    }

    let chain = Box::new(AddCookiesChain {
        api,
        cm,
        req_id,
        cookies: built,
        cursor: 0,
        applied: 0,
        send_resp,
    });
    let _ = soup_free;
    step_add_cookie(chain);
}

fn step_add_cookie(mut chain: Box<AddCookiesChain>) {
    if chain.cursor >= chain.cookies.len() {
        (chain.send_resp)(RpcResponse::ok(
            chain.req_id,
            json!({ "supported": true, "applied": chain.applied }),
        ));
        return;
    }
    let Some(add_fn) = chain.api.webkit_cookie_manager_add_cookie else {
        if let Some(soup_free) = chain.api.soup_cookie_free {
            for ptr in chain.cookies.drain(chain.cursor..) {
                if !ptr.is_null() {
                    unsafe { soup_free(ptr) };
                }
            }
        }
        (chain.send_resp)(RpcResponse::ok(
            chain.req_id,
            json!({ "supported": false, "applied": chain.applied }),
        ));
        return;
    };
    let cm = chain.cm;
    let cookie_ptr = chain.cookies[chain.cursor];
    unsafe {
        add_fn(
            cm,
            cookie_ptr,
            ptr::null_mut(),
            on_add_cookie_step_done,
            Box::into_raw(chain) as *mut c_void,
        );
    }
}

extern "C" fn on_add_cookie_step_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let mut chain = unsafe { Box::from_raw(user_data as *mut AddCookiesChain) };
    let mut err: *mut GError = ptr::null_mut();
    let ok = chain
        .api
        .webkit_cookie_manager_add_cookie_finish
        .map(|fin| unsafe { fin(source_obj, res, &mut err) != 0 })
        .unwrap_or(false);
    if !err.is_null() {
        let _ = unsafe { chain.api.take_gerror(err) };
    }
    if ok {
        chain.applied += 1;
    }
    if let Some(cookie_ptr) = chain.cookies.get_mut(chain.cursor)
        && !cookie_ptr.is_null()
        && let Some(soup_free) = chain.api.soup_cookie_free
    {
        unsafe { soup_free(*cookie_ptr) };
        *cookie_ptr = ptr::null_mut();
    }
    chain.cursor += 1;
    step_add_cookie(chain);
}

pub fn clear_cookies_async(
    api: WebKitApi,
    cm: *mut c_void,
    req_id: u64,
    url: Option<&str>,
    send_resp: fn(RpcResponse),
) {
    let has_delete = api.webkit_cookie_manager_delete_cookie.is_some()
        && api.webkit_cookie_manager_delete_cookie_finish.is_some()
        && api.soup_cookie_free.is_some()
        && api.g_list_free.is_some();
    if cm.is_null() || !has_delete {
        send_resp(RpcResponse::ok(
            req_id,
            json!({ "supported": false, "deleted": 0 }),
        ));
        return;
    }

    if let Some(target_url) = url.filter(|u| is_http_url(u))
        && let (Some(get_fn), Some(_fin_fn)) = (
            api.webkit_cookie_manager_get_cookies,
            api.webkit_cookie_manager_get_cookies_finish,
        )
    {
        let c_uri = WebKitApi::cstring(target_url);
        let ctx = Box::new(ClearCookiesFetchCtx {
            api,
            cm,
            req_id,
            used_all: false,
            send_resp,
        });
        unsafe {
            get_fn(
                cm,
                c_uri.as_ptr(),
                ptr::null_mut(),
                on_clear_fetch_done,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
        return;
    }

    if let (Some(get_all_fn), Some(_fin_all_fn)) = (
        api.webkit_cookie_manager_get_all_cookies,
        api.webkit_cookie_manager_get_all_cookies_finish,
    ) {
        let ctx = Box::new(ClearCookiesFetchCtx {
            api,
            cm,
            req_id,
            used_all: true,
            send_resp,
        });
        unsafe {
            get_all_fn(
                cm,
                ptr::null_mut(),
                on_clear_fetch_done,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
        return;
    }

    send_resp(RpcResponse::ok(
        req_id,
        json!({ "supported": true, "deleted": 0 }),
    ));
}

extern "C" fn on_clear_fetch_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { *Box::from_raw(user_data as *mut ClearCookiesFetchCtx) };
    let finish_fn = match ctx.used_all {
        true => ctx.api.webkit_cookie_manager_get_all_cookies_finish,
        false => ctx.api.webkit_cookie_manager_get_cookies_finish,
    };
    let Some(fin) = finish_fn else {
        (ctx.send_resp)(RpcResponse::ok(
            ctx.req_id,
            json!({ "supported": false, "deleted": 0 }),
        ));
        return;
    };
    let mut err: *mut GError = ptr::null_mut();
    let list = unsafe { fin(source_obj, res, &mut err) };
    if !err.is_null() {
        let msg = unsafe { ctx.api.take_gerror(err) };
        (ctx.send_resp)(RpcResponse::err(ctx.req_id, msg));
        return;
    }
    let mut ptrs = Vec::new();
    let mut cur: *mut GList = list;
    while !cur.is_null() {
        let cookie_ptr = unsafe { (*cur).data };
        if !cookie_ptr.is_null() {
            ptrs.push(cookie_ptr);
        }
        cur = unsafe { (*cur).next };
    }
    if !list.is_null()
        && let Some(list_free) = ctx.api.g_list_free
    {
        unsafe { list_free(list) };
    }
    let chain = Box::new(DeleteCookiesChain {
        api: ctx.api,
        cm: ctx.cm,
        req_id: ctx.req_id,
        cookies: ptrs,
        cursor: 0,
        deleted: 0,
        send_resp: ctx.send_resp,
    });
    step_delete_cookie(chain);
}

fn step_delete_cookie(mut chain: Box<DeleteCookiesChain>) {
    if chain.cursor >= chain.cookies.len() {
        (chain.send_resp)(RpcResponse::ok(
            chain.req_id,
            json!({ "supported": true, "deleted": chain.deleted }),
        ));
        return;
    }
    let Some(del_fn) = chain.api.webkit_cookie_manager_delete_cookie else {
        if let Some(soup_free) = chain.api.soup_cookie_free {
            for ptr in chain.cookies.drain(chain.cursor..) {
                if !ptr.is_null() {
                    unsafe { soup_free(ptr) };
                }
            }
        }
        (chain.send_resp)(RpcResponse::ok(
            chain.req_id,
            json!({ "supported": false, "deleted": chain.deleted }),
        ));
        return;
    };
    let cm = chain.cm;
    let cookie_ptr = chain.cookies[chain.cursor];
    unsafe {
        del_fn(
            cm,
            cookie_ptr,
            ptr::null_mut(),
            on_delete_cookie_step_done,
            Box::into_raw(chain) as *mut c_void,
        );
    }
}

extern "C" fn on_delete_cookie_step_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let mut chain = unsafe { Box::from_raw(user_data as *mut DeleteCookiesChain) };
    let mut err: *mut GError = ptr::null_mut();
    let ok = chain
        .api
        .webkit_cookie_manager_delete_cookie_finish
        .map(|fin| unsafe { fin(source_obj, res, &mut err) != 0 })
        .unwrap_or(false);
    if !err.is_null() {
        let _ = unsafe { chain.api.take_gerror(err) };
    }
    if ok {
        chain.deleted += 1;
    }
    if let Some(cookie_ptr) = chain.cookies.get_mut(chain.cursor)
        && !cookie_ptr.is_null()
        && let Some(soup_free) = chain.api.soup_cookie_free
    {
        unsafe { soup_free(*cookie_ptr) };
        *cookie_ptr = ptr::null_mut();
    }
    chain.cursor += 1;
    step_delete_cookie(chain);
}
