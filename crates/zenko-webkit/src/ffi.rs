//! Zero-compile-dep dynamic FFI (`dlopen`/`dlsym`) bindings to Linux GTK3, GLib,
//! GObject, Cairo, JavaScriptCore, and WebKit2GTK-4.1.
//! Compiles on every platform without requiring `-dev` headers at build time.

#![cfg(target_os = "linux")]

use libc::{RTLD_GLOBAL, RTLD_NOW, c_char, c_int, c_uint, c_ulong, c_void, dlerror, dlopen, dlsym};
use std::ffi::{CStr, CString};
use zenko_core::{
    ZBROWSER_CAIRO_SO_CANDIDATES, ZBROWSER_GDK_SO_CANDIDATES, ZBROWSER_GLIB_SO_CANDIDATES,
    ZBROWSER_GOBJECT_SO_CANDIDATES, ZBROWSER_GTK_SO_CANDIDATES, ZBROWSER_JSC_SO_CANDIDATES,
    ZBROWSER_WEBKIT_SO_CANDIDATES,
};

pub type GBoolean = c_int;
pub type GType = usize;
pub type GSourceFunc = extern "C" fn(*mut c_void) -> GBoolean;
pub type GAsyncReadyCallback = extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
pub type CairoWriteFunc = extern "C" fn(*mut c_void, *const u8, c_uint) -> c_int;

pub const G_SOURCE_REMOVE: GBoolean = 0;
pub const GTK_WINDOW_TOPLEVEL: c_int = 0;
pub const WEBKIT_LOAD_FINISHED: c_int = 3;
pub const WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES: c_int = 0;
pub const WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START: c_int = 0;
pub const WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE: c_int = 1;
pub const WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER: c_int = 0;
pub const WEBKIT_CACHE_MODEL_WEB_BROWSER: c_int = 1;
pub const WEBKIT_SNAPSHOT_REGION_VISIBLE: c_int = 0;
pub const WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT: c_int = 1;
pub const WEBKIT_SNAPSHOT_OPTIONS_NONE: c_int = 0;
pub const CAIRO_STATUS_SUCCESS: c_int = 0;

#[repr(C)]
pub struct GError {
    pub domain: u32,
    pub code: c_int,
    pub message: *mut c_char,
}

#[derive(Clone, Copy)]
pub struct WebKitApi {
    // GLib
    pub g_free: unsafe extern "C" fn(*mut c_void),
    pub g_error_free: unsafe extern "C" fn(*mut GError),
    pub g_idle_add: unsafe extern "C" fn(GSourceFunc, *mut c_void) -> c_uint,
    pub g_timeout_add: unsafe extern "C" fn(c_uint, GSourceFunc, *mut c_void) -> c_uint,
    pub g_source_remove: unsafe extern "C" fn(c_uint) -> GBoolean,

    // GObject
    pub g_object_ref_sink: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_object_unref: unsafe extern "C" fn(*mut c_void),
    pub g_object_new_3props: unsafe extern "C" fn(
        GType,
        *const c_char,
        *mut c_void,
        *const c_char,
        *mut c_void,
        *const c_char,
        *mut c_void,
        *const c_void,
    ) -> *mut c_void,
    pub g_signal_connect_data: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_void,
        *mut c_void,
        *const c_void,
        c_int,
    ) -> c_ulong,
    pub g_signal_handler_disconnect: unsafe extern "C" fn(*mut c_void, c_ulong),

    // GTK3
    pub gtk_init_check: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char) -> GBoolean,
    pub gtk_main: unsafe extern "C" fn(),
    pub gtk_main_quit: unsafe extern "C" fn(),
    pub gtk_window_new: unsafe extern "C" fn(c_int) -> *mut c_void,
    pub gtk_window_set_title: unsafe extern "C" fn(*mut c_void, *const c_char),
    pub gtk_window_set_default_size: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    pub gtk_window_resize: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    pub gtk_window_set_focus_on_map: unsafe extern "C" fn(*mut c_void, GBoolean),
    pub gtk_container_add: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub gtk_widget_show_all: unsafe extern "C" fn(*mut c_void),
    pub gtk_widget_show: unsafe extern "C" fn(*mut c_void),
    pub gtk_widget_destroy: unsafe extern "C" fn(*mut c_void),
    pub gtk_notebook_new: unsafe extern "C" fn() -> *mut c_void,
    pub gtk_notebook_set_show_tabs: unsafe extern "C" fn(*mut c_void, GBoolean),
    pub gtk_notebook_set_show_border: unsafe extern "C" fn(*mut c_void, GBoolean),
    pub gtk_notebook_append_page:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> c_int,
    pub gtk_notebook_set_current_page: unsafe extern "C" fn(*mut c_void, c_int),
    pub gtk_notebook_remove_page: unsafe extern "C" fn(*mut c_void, c_int),
    pub gtk_label_new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub gtk_header_bar_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gtk_header_bar_set_title: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_header_bar_set_subtitle: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_header_bar_set_show_close_button: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_header_bar_pack_end: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_window_set_titlebar: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_toggle_button_new_with_label: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    pub gtk_toggle_button_get_active: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub gtk_button_set_label: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,

    // Optional glibc heap trim (`flutterff-rs` RAM diet)
    pub malloc_trim: Option<unsafe extern "C" fn(usize) -> c_int>,

    // Cairo
    pub cairo_surface_write_to_png_stream:
        unsafe extern "C" fn(*mut c_void, CairoWriteFunc, *mut c_void) -> c_int,
    pub cairo_surface_destroy: unsafe extern "C" fn(*mut c_void),

    // JavaScriptCore
    pub jsc_value_is_undefined: unsafe extern "C" fn(*mut c_void) -> GBoolean,
    pub jsc_value_to_json: unsafe extern "C" fn(*mut c_void, c_uint) -> *mut c_char,
    pub jsc_value_to_string: unsafe extern "C" fn(*mut c_void) -> *mut c_char,

    // WebKit2GTK 4.1
    pub webkit_website_data_manager_new_2props: unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_void,
    ) -> *mut c_void,
    pub webkit_website_data_manager_get_cookie_manager:
        unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub webkit_cookie_manager_set_persistent_storage:
        unsafe extern "C" fn(*mut c_void, *const c_char, c_int),
    pub webkit_web_context_new_with_website_data_manager:
        unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub webkit_web_context_set_cache_model: unsafe extern "C" fn(*mut c_void, c_int),
    pub webkit_user_content_manager_new: unsafe extern "C" fn() -> *mut c_void,
    pub webkit_user_content_manager_add_script: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub webkit_user_script_new: unsafe extern "C" fn(
        *const c_char,
        c_int,
        c_int,
        *const *const c_char,
        *const *const c_char,
    ) -> *mut c_void,
    pub webkit_user_script_unref: unsafe extern "C" fn(*mut c_void),
    pub webkit_settings_new: unsafe extern "C" fn() -> *mut c_void,
    pub webkit_settings_set_auto_load_images: unsafe extern "C" fn(*mut c_void, GBoolean),
    pub webkit_settings_set_media_playback_requires_user_gesture:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_web_view_get_type: unsafe extern "C" fn() -> GType,
    pub webkit_web_view_load_uri: unsafe extern "C" fn(*mut c_void, *const c_char),
    pub webkit_web_view_is_loading: unsafe extern "C" fn(*mut c_void) -> GBoolean,
    pub webkit_web_view_get_uri: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    pub webkit_web_view_get_title: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    pub webkit_web_view_can_go_back: unsafe extern "C" fn(*mut c_void) -> GBoolean,
    pub webkit_web_view_can_go_forward: unsafe extern "C" fn(*mut c_void) -> GBoolean,
    pub webkit_web_view_go_back: unsafe extern "C" fn(*mut c_void),
    pub webkit_web_view_go_forward: unsafe extern "C" fn(*mut c_void),
    pub webkit_web_view_reload: unsafe extern "C" fn(*mut c_void),
    pub webkit_web_view_call_async_javascript_function: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        isize,
        *mut c_void,
        *const c_char,
        *const c_char,
        *mut c_void,
        GAsyncReadyCallback,
        *mut c_void,
    ),
    pub webkit_web_view_call_async_javascript_function_finish:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void,
    pub webkit_web_view_get_snapshot: unsafe extern "C" fn(
        *mut c_void,
        c_int,
        c_int,
        *mut c_void,
        GAsyncReadyCallback,
        *mut c_void,
    ),
    pub webkit_web_view_get_snapshot_finish:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void,

    // Optional WebKit2GTK MemoryPressureSettings (`flutterff-rs` RAM diet)
    pub webkit_memory_pressure_settings_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub webkit_memory_pressure_settings_set_memory_limit:
        Option<unsafe extern "C" fn(*mut c_void, c_uint)>,
    pub webkit_memory_pressure_settings_set_conservative_threshold:
        Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub webkit_memory_pressure_settings_set_strict_threshold:
        Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub webkit_memory_pressure_settings_set_kill_threshold:
        Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub webkit_memory_pressure_settings_free: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_website_data_manager_set_memory_pressure_settings:
        Option<unsafe extern "C" fn(*mut c_void)>,
}

unsafe fn load_opt_sym<T: Copy>(handle: *mut c_void, sym: &str) -> Option<T> {
    let cstr = CString::new(sym).ok()?;
    let ptr = unsafe { dlsym(handle, cstr.as_ptr()) };
    match ptr.is_null() {
        true => None,
        false => Some(unsafe { std::mem::transmute_copy(&ptr) }),
    }
}

unsafe fn open_lib(candidates: &[&str], label: &str) -> Result<*mut c_void, String> {
    let mut last_err = String::new();
    for name in candidates {
        let Ok(cstr) = CString::new(*name) else {
            continue;
        };
        let handle = unsafe { dlopen(cstr.as_ptr(), RTLD_NOW | RTLD_GLOBAL) };
        if !handle.is_null() {
            return Ok(handle);
        }
        let err_ptr = unsafe { dlerror() };
        if !err_ptr.is_null() {
            last_err = unsafe { CStr::from_ptr(err_ptr) }.to_string_lossy().into_owned();
        }
    }
    Err(format!(
        "failed to load {label} ({candidates:?}): {last_err}"
    ))
}

unsafe fn load_sym<T: Copy>(handle: *mut c_void, sym: &str) -> Result<T, String> {
    let cstr = CString::new(sym).map_err(|e| format!("invalid symbol name `{sym}`: {e}"))?;
    let ptr = unsafe { dlsym(handle, cstr.as_ptr()) };
    if ptr.is_null() {
        return Err(format!("missing symbol `{sym}`"));
    }
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

impl WebKitApi {
    pub fn load() -> Result<Self, String> {
        unsafe {
            let glib = open_lib(ZBROWSER_GLIB_SO_CANDIDATES, "GLib")?;
            let gobj = open_lib(ZBROWSER_GOBJECT_SO_CANDIDATES, "GObject")?;
            let _gdk = open_lib(ZBROWSER_GDK_SO_CANDIDATES, "GDK3")?;
            let gtk = open_lib(ZBROWSER_GTK_SO_CANDIDATES, "GTK3")?;
            let cairo = open_lib(ZBROWSER_CAIRO_SO_CANDIDATES, "Cairo")?;
            let jsc = open_lib(ZBROWSER_JSC_SO_CANDIDATES, "JavaScriptCoreGTK 4.1")?;
            let wk = open_lib(ZBROWSER_WEBKIT_SO_CANDIDATES, "WebKit2GTK 4.1")?;

            Ok(Self {
                g_free: load_sym(glib, "g_free")?,
                g_error_free: load_sym(glib, "g_error_free")?,
                g_idle_add: load_sym(glib, "g_idle_add")?,
                g_timeout_add: load_sym(glib, "g_timeout_add")?,
                g_source_remove: load_sym(glib, "g_source_remove")?,

                g_object_ref_sink: load_sym(gobj, "g_object_ref_sink")?,
                g_object_unref: load_sym(gobj, "g_object_unref")?,
                g_object_new_3props: load_sym(gobj, "g_object_new")?,
                g_signal_connect_data: load_sym(gobj, "g_signal_connect_data")?,
                g_signal_handler_disconnect: load_sym(gobj, "g_signal_handler_disconnect")?,

                gtk_init_check: load_sym(gtk, "gtk_init_check")?,
                gtk_main: load_sym(gtk, "gtk_main")?,
                gtk_main_quit: load_sym(gtk, "gtk_main_quit")?,
                gtk_window_new: load_sym(gtk, "gtk_window_new")?,
                gtk_window_set_title: load_sym(gtk, "gtk_window_set_title")?,
                gtk_window_set_default_size: load_sym(gtk, "gtk_window_set_default_size")?,
                gtk_window_resize: load_sym(gtk, "gtk_window_resize")?,
                gtk_window_set_focus_on_map: load_sym(gtk, "gtk_window_set_focus_on_map")?,
                gtk_container_add: load_sym(gtk, "gtk_container_add")?,
                gtk_widget_show_all: load_sym(gtk, "gtk_widget_show_all")?,
                gtk_widget_show: load_sym(gtk, "gtk_widget_show")?,
                gtk_widget_destroy: load_sym(gtk, "gtk_widget_destroy")?,
                gtk_notebook_new: load_sym(gtk, "gtk_notebook_new")?,
                gtk_notebook_set_show_tabs: load_sym(gtk, "gtk_notebook_set_show_tabs")?,
                gtk_notebook_set_show_border: load_sym(gtk, "gtk_notebook_set_show_border")?,
                gtk_notebook_append_page: load_sym(gtk, "gtk_notebook_append_page")?,
                gtk_notebook_set_current_page: load_sym(gtk, "gtk_notebook_set_current_page")?,
                gtk_notebook_remove_page: load_sym(gtk, "gtk_notebook_remove_page")?,
                gtk_label_new: load_sym(gtk, "gtk_label_new")?,
                gtk_header_bar_new: load_opt_sym(gtk, "gtk_header_bar_new"),
                gtk_header_bar_set_title: load_opt_sym(gtk, "gtk_header_bar_set_title"),
                gtk_header_bar_set_subtitle: load_opt_sym(gtk, "gtk_header_bar_set_subtitle"),
                gtk_header_bar_set_show_close_button: load_opt_sym(
                    gtk,
                    "gtk_header_bar_set_show_close_button",
                ),
                gtk_header_bar_pack_end: load_opt_sym(gtk, "gtk_header_bar_pack_end"),
                gtk_window_set_titlebar: load_opt_sym(gtk, "gtk_window_set_titlebar"),
                gtk_toggle_button_new_with_label: load_opt_sym(
                    gtk,
                    "gtk_toggle_button_new_with_label",
                ),
                gtk_toggle_button_get_active: load_opt_sym(gtk, "gtk_toggle_button_get_active"),
                gtk_button_set_label: load_opt_sym(gtk, "gtk_button_set_label"),
                malloc_trim: load_opt_sym(std::ptr::null_mut(), "malloc_trim"),

                cairo_surface_write_to_png_stream: load_sym(
                    cairo,
                    "cairo_surface_write_to_png_stream",
                )?,
                cairo_surface_destroy: load_sym(cairo, "cairo_surface_destroy")?,

                jsc_value_is_undefined: load_sym(jsc, "jsc_value_is_undefined")?,
                jsc_value_to_json: load_sym(jsc, "jsc_value_to_json")?,
                jsc_value_to_string: load_sym(jsc, "jsc_value_to_string")?,

                webkit_website_data_manager_new_2props: load_sym(
                    wk,
                    "webkit_website_data_manager_new",
                )?,
                webkit_website_data_manager_get_cookie_manager: load_sym(
                    wk,
                    "webkit_website_data_manager_get_cookie_manager",
                )?,
                webkit_cookie_manager_set_persistent_storage: load_sym(
                    wk,
                    "webkit_cookie_manager_set_persistent_storage",
                )?,
                webkit_web_context_new_with_website_data_manager: load_sym(
                    wk,
                    "webkit_web_context_new_with_website_data_manager",
                )?,
                webkit_web_context_set_cache_model: load_sym(
                    wk,
                    "webkit_web_context_set_cache_model",
                )?,
                webkit_user_content_manager_new: load_sym(wk, "webkit_user_content_manager_new")?,
                webkit_user_content_manager_add_script: load_sym(
                    wk,
                    "webkit_user_content_manager_add_script",
                )?,
                webkit_user_script_new: load_sym(wk, "webkit_user_script_new")?,
                webkit_user_script_unref: load_sym(wk, "webkit_user_script_unref")?,
                webkit_settings_new: load_sym(wk, "webkit_settings_new")?,
                webkit_settings_set_auto_load_images: load_sym(
                    wk,
                    "webkit_settings_set_auto_load_images",
                )?,
                webkit_settings_set_media_playback_requires_user_gesture: load_opt_sym(
                    wk,
                    "webkit_settings_set_media_playback_requires_user_gesture",
                ),
                webkit_web_view_get_type: load_sym(wk, "webkit_web_view_get_type")?,
                webkit_web_view_load_uri: load_sym(wk, "webkit_web_view_load_uri")?,
                webkit_web_view_is_loading: load_sym(wk, "webkit_web_view_is_loading")?,
                webkit_web_view_get_uri: load_sym(wk, "webkit_web_view_get_uri")?,
                webkit_web_view_get_title: load_sym(wk, "webkit_web_view_get_title")?,
                webkit_web_view_can_go_back: load_sym(wk, "webkit_web_view_can_go_back")?,
                webkit_web_view_can_go_forward: load_sym(wk, "webkit_web_view_can_go_forward")?,
                webkit_web_view_go_back: load_sym(wk, "webkit_web_view_go_back")?,
                webkit_web_view_go_forward: load_sym(wk, "webkit_web_view_go_forward")?,
                webkit_web_view_reload: load_sym(wk, "webkit_web_view_reload")?,
                webkit_web_view_call_async_javascript_function: load_sym(
                    wk,
                    "webkit_web_view_call_async_javascript_function",
                )?,
                webkit_web_view_call_async_javascript_function_finish: load_sym(
                    wk,
                    "webkit_web_view_call_async_javascript_function_finish",
                )?,
                webkit_web_view_get_snapshot: load_sym(wk, "webkit_web_view_get_snapshot")?,
                webkit_web_view_get_snapshot_finish: load_sym(
                    wk,
                    "webkit_web_view_get_snapshot_finish",
                )?,
                webkit_memory_pressure_settings_new: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_new",
                ),
                webkit_memory_pressure_settings_set_memory_limit: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_set_memory_limit",
                ),
                webkit_memory_pressure_settings_set_conservative_threshold: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_set_conservative_threshold",
                ),
                webkit_memory_pressure_settings_set_strict_threshold: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_set_strict_threshold",
                ),
                webkit_memory_pressure_settings_set_kill_threshold: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_set_kill_threshold",
                ),
                webkit_memory_pressure_settings_free: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_free",
                ),
                webkit_website_data_manager_set_memory_pressure_settings: load_opt_sym(
                    wk,
                    "webkit_website_data_manager_set_memory_pressure_settings",
                ),
            })
        }
    }

    pub unsafe fn cstr_to_string(ptr: *const c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
    }

    pub unsafe fn take_gerror(&self, err: *mut GError) -> String {
        if err.is_null() {
            return "unknown WebKit error".into();
        }
        let msg = unsafe { Self::cstr_to_string((*err).message) };
        unsafe { (self.g_error_free)(err) };
        msg
    }

    pub fn cstring(s: &str) -> CString {
        CString::new(s).unwrap_or_else(|_| {
            let clean: String = s.chars().filter(|&c| c != '\0').collect();
            CString::new(clean).unwrap_or_else(|_| CString::default())
        })
    }
}
