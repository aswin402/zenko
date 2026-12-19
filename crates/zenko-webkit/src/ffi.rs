//! Zero-compile-dep dynamic FFI (`dlopen`/`dlsym`) bindings to Linux GTK3, GLib,
//! GObject, Cairo, JavaScriptCore, and WebKit2GTK-4.1.
//! Compiles on every platform without requiring `-dev` headers at build time.

#![cfg(target_os = "linux")]

use libc::{
    RTLD_GLOBAL, RTLD_NOW, c_char, c_int, c_long, c_uint, c_ulong, c_void, dlerror, dlopen, dlsym,
};
use std::ffi::{CStr, CString};
use zenko_core::{
    ZBROWSER_CAIRO_SO_CANDIDATES, ZBROWSER_GDK_PIXBUF_SO_CANDIDATES, ZBROWSER_GDK_SO_CANDIDATES,
    ZBROWSER_GLIB_SO_CANDIDATES, ZBROWSER_GOBJECT_SO_CANDIDATES, ZBROWSER_GTK_SO_CANDIDATES,
    ZBROWSER_JSC_SO_CANDIDATES, ZBROWSER_WEBKIT_SO_CANDIDATES,
};

pub type GBoolean = c_int;
pub type GType = usize;
pub type GSourceFunc = extern "C" fn(*mut c_void) -> GBoolean;
pub type GDestroyNotify = extern "C" fn(*mut c_void);
pub type GAsyncReadyCallback = extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
pub type CairoWriteFunc = extern "C" fn(*mut c_void, *const u8, c_uint) -> c_int;

pub const G_SOURCE_REMOVE: GBoolean = 0;
pub const G_SOURCE_CONTINUE: GBoolean = 1;
pub const G_PRIORITY_DEFAULT: c_int = 0;
pub const GTK_WINDOW_TOPLEVEL: c_int = 0;
pub const GTK_ORIENTATION_HORIZONTAL: c_int = 0;
pub const GTK_ORIENTATION_VERTICAL: c_int = 1;
pub const GTK_STYLE_PROVIDER_PRIORITY_USER: c_uint = 800;
pub const PANGO_ELLIPSIZE_END: c_int = 3;
pub const GDK_MOTION_NOTIFY: c_int = 3;
pub const GDK_BUTTON_PRESS: c_int = 4;
pub const GDK_2BUTTON_PRESS: c_int = 5;
pub const GDK_BUTTON_RELEASE: c_int = 7;
pub const GDK_KEY_PRESS: c_int = 8;
pub const GDK_KEY_RELEASE: c_int = 9;
pub const GDK_FOCUS_CHANGE: c_int = 12;
pub const GDK_SHIFT_MASK: c_uint = 1 << 0;
pub const GDK_CONTROL_MASK: c_uint = 1 << 2;
pub const GDK_MOD1_MASK: c_uint = 1 << 3;
pub const GDK_BUTTON1_MASK: c_uint = 1 << 8;
pub const GDK_BUTTON2_MASK: c_uint = 1 << 9;
pub const GDK_BUTTON3_MASK: c_uint = 1 << 10;
pub const GDK_SUPER_MASK: c_uint = 1 << 26;
pub const GDK_WINDOW_OFFSCREEN: c_int = 5;
pub const WEBKIT_HARDWARE_ACCELERATION_POLICY_ON_DEMAND: c_int = 0;
pub const WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS: c_int = 1;
pub const WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER: c_int = 2;
pub const WEBKIT_LOAD_FINISHED: c_int = 3;
pub const WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES: c_int = 0;
pub const WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START: c_int = 0;
pub const WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE: c_int = 1;
pub const WEBKIT_COOKIE_POLICY_ACCEPT_ALWAYS: c_int = 0;
pub const WEBKIT_WEBSITE_DATA_MEMORY_CACHE: c_uint = 1;
pub const WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER: c_int = 0;
pub const WEBKIT_CACHE_MODEL_WEB_BROWSER: c_int = 1;
pub const WEBKIT_SNAPSHOT_REGION_VISIBLE: c_int = 0;
pub const WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT: c_int = 1;
pub const WEBKIT_SNAPSHOT_OPTIONS_NONE: c_int = 0;
pub const WEBKIT_SCRIPT_DIALOG_ALERT: c_int = 0;
pub const WEBKIT_SCRIPT_DIALOG_CONFIRM: c_int = 1;
pub const WEBKIT_SCRIPT_DIALOG_PROMPT: c_int = 2;
pub const WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM: c_int = 3;
pub const WEBKIT_FIND_OPTIONS_CASE_INSENSITIVE: u32 = 1 << 0;
pub const WEBKIT_FIND_OPTIONS_WRAP_AROUND: u32 = 1 << 4;
pub const CAIRO_FORMAT_ARGB32: c_int = 0;
pub const CAIRO_STATUS_SUCCESS: c_int = 0;
pub const GDK_INTERP_BILINEAR: c_int = 2;

#[repr(C)]
pub struct GdkEventMotion {
    pub event_type: c_int,
    pub _pad0: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub _pad1: [u8; 3],
    pub time: u32,
    pub x: f64,
    pub y: f64,
    pub axes: *mut f64,
    pub state: u32,
    pub is_hint: i16,
    pub _pad2: [u8; 2],
    pub device: *mut c_void,
    pub x_root: f64,
    pub y_root: f64,
}

#[repr(C)]
pub struct GdkEventButton {
    pub event_type: c_int,
    pub _pad0: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub _pad1: [u8; 3],
    pub time: u32,
    pub x: f64,
    pub y: f64,
    pub axes: *mut f64,
    pub state: u32,
    pub button: u32,
    pub device: *mut c_void,
    pub x_root: f64,
    pub y_root: f64,
}

#[repr(C)]
pub struct GdkEventFocus {
    pub event_type: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub in_focus: i16,
}

#[repr(C)]
pub struct GdkEventKey {
    pub event_type: c_int,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub state: u32,
    pub keyval: u32,
    pub length: c_int,
    pub string: *mut c_char,
    pub hardware_keycode: u16,
    pub group: u8,
    // C `<gdk/gdkevents.h>` declares `guint is_modifier : 1;` immediately after `guint8 group`.
    // On SysV x86_64/AArch64 ABI, that bitfield resides in byte 51 (before 4-byte struct tail pad),
    // NOT a 4-byte-aligned `u32` at offset 52.
    pub is_modifier: u8,
}

#[repr(C)]
pub struct GtkAllocation {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GtkTreeIter {
    pub stamp: c_int,
    pub user_data: *mut c_void,
    pub user_data2: *mut c_void,
    pub user_data3: *mut c_void,
}

impl Default for GtkTreeIter {
    fn default() -> Self {
        Self {
            stamp: 0,
            user_data: std::ptr::null_mut(),
            user_data2: std::ptr::null_mut(),
            user_data3: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
pub struct GdkRGBA {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

#[repr(C)]
pub struct GError {
    pub domain: u32,
    pub code: c_int,
    pub message: *mut c_char,
}

#[repr(C)]
pub struct GList {
    pub data: *mut c_void,
    pub next: *mut GList,
    pub prev: *mut GList,
}

#[derive(Clone, Copy)]
pub struct WebKitApi {
    // GLib
    pub g_free: unsafe extern "C" fn(*mut c_void),
    pub g_error_free: unsafe extern "C" fn(*mut GError),
    pub g_idle_add: unsafe extern "C" fn(GSourceFunc, *mut c_void) -> c_uint,
    pub g_timeout_add_full: unsafe extern "C" fn(
        c_int,
        c_uint,
        GSourceFunc,
        *mut c_void,
        Option<GDestroyNotify>,
    ) -> c_uint,
    pub g_source_remove: unsafe extern "C" fn(c_uint) -> GBoolean,
    pub g_set_prgname: Option<unsafe extern "C" fn(*const c_char)>,
    pub g_set_application_name: Option<unsafe extern "C" fn(*const c_char)>,
    pub g_bytes_new: Option<unsafe extern "C" fn(*const c_void, usize) -> *mut c_void>,
    pub g_bytes_unref: Option<unsafe extern "C" fn(*mut c_void)>,
    pub g_list_free: Option<unsafe extern "C" fn(*mut GList)>,
    pub g_list_free_full: Option<unsafe extern "C" fn(*mut GList, *const c_void)>,

    // GObject
    pub g_object_ref: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub g_object_ref_sink: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub g_object_unref: unsafe extern "C" fn(*mut c_void),
    pub g_type_from_name: Option<unsafe extern "C" fn(*const c_char) -> GType>,
    // True C-variadic function pointer signatures to obey SysV x86_64 (`%al`) & AArch64 varargs ABI.
    pub g_object_set: Option<unsafe extern "C" fn(*mut c_void, *const c_char, ...)>,
    pub g_object_new: unsafe extern "C" fn(GType, *const c_char, ...) -> *mut c_void,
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
    pub gtk_main_iteration_do: Option<unsafe extern "C" fn(GBoolean) -> GBoolean>,
    pub gtk_window_new: unsafe extern "C" fn(c_int) -> *mut c_void,
    pub gtk_offscreen_window_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gtk_window_set_title: unsafe extern "C" fn(*mut c_void, *const c_char),
    pub gtk_window_set_default_size: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    pub gtk_window_resize: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    pub gtk_window_set_focus_on_map: unsafe extern "C" fn(*mut c_void, GBoolean),
    pub gtk_window_present: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_container_add: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub gtk_container_remove: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_widget_set_size_request: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int)>,
    pub gtk_widget_queue_resize: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_widget_set_can_focus: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_widget_event: Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> GBoolean>,
    pub gtk_widget_show_all: unsafe extern "C" fn(*mut c_void),
    pub gtk_widget_show: unsafe extern "C" fn(*mut c_void),
    pub gtk_widget_hide: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_widget_set_no_show_all: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_widget_get_visible: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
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
    pub gtk_header_bar_set_show_close_button: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_header_bar_set_custom_title: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_header_bar_pack_start: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_header_bar_pack_end: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_window_set_titlebar: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_window_set_icon: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_window_set_default_icon: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_window_set_icon_name: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_image_new_from_pixbuf: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub gtk_window_iconify: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_window_maximize: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_window_unmaximize: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_window_is_maximized: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub gtk_window_close: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_toggle_button_new_with_label: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    pub gtk_toggle_button_get_active: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub gtk_button_new_with_label: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    pub gtk_button_set_label: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_box_new: Option<unsafe extern "C" fn(c_int, c_int) -> *mut c_void>,
    pub gtk_box_pack_start: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, GBoolean, GBoolean, c_uint)>,
    pub gtk_widget_set_name: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_widget_set_tooltip_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_widget_get_window: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub gtk_widget_get_has_window: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub gtk_widget_get_allocation: Option<unsafe extern "C" fn(*mut c_void, *mut GtkAllocation)>,
    pub gtk_widget_translate_coordinates: Option<
        unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, c_int, *mut c_int, *mut c_int) -> GBoolean,
    >,
    pub gtk_widget_get_toplevel: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub gtk_widget_grab_focus: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_widget_has_focus: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub gtk_widget_set_hexpand: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_widget_draw: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_widget_queue_draw: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_entry_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gtk_entry_set_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_entry_get_text: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub gtk_entry_set_placeholder_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_entry_set_progress_fraction: Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub gtk_entry_set_width_chars: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub gtk_entry_set_completion: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_entry_completion_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gtk_entry_completion_set_model: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gtk_entry_completion_set_text_column: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub gtk_entry_completion_set_minimum_key_length:
        Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub gtk_entry_completion_set_inline_completion:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_entry_completion_set_popup_completion:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_list_store_newv: Option<unsafe extern "C" fn(c_int, *mut GType) -> *mut c_void>,
    pub gtk_list_store_clear: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gtk_list_store_append: Option<unsafe extern "C" fn(*mut c_void, *mut GtkTreeIter)>,
    pub gtk_list_store_set: Option<unsafe extern "C" fn(*mut c_void, *mut GtkTreeIter, ...)>,
    pub gtk_editable_select_region: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int)>,
    pub gtk_settings_get_default: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gtk_settings_set_long_property:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char, c_long, *const c_char)>,
    pub gtk_label_set_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub gtk_label_set_ellipsize: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub gtk_notebook_set_tab_label_text: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char)>,
    pub gtk_notebook_set_scrollable: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub gtk_css_provider_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gtk_css_provider_load_from_data: Option<unsafe extern "C" fn(*mut c_void, *const c_char, isize, *mut *mut GError) -> GBoolean>,
    pub gtk_style_context_add_provider_for_screen: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, c_uint)>,
    pub gtk_main_do_event: Option<unsafe extern "C" fn(*mut c_void)>,

    // GDK3 (Theme CSS Screen + DPI Floor + Native Pointer/Keyboard Synthesis)
    pub gdk_screen_get_default: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gdk_screen_set_resolution: Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub gdk_display_get_default: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gdk_display_get_default_seat: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub gdk_seat_get_pointer: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub gdk_event_new: Option<unsafe extern "C" fn(c_int) -> *mut c_void>,
    pub gdk_event_free: Option<unsafe extern "C" fn(*mut c_void)>,
    pub gdk_event_set_device: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub gdk_window_get_origin: Option<unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_int>,
    pub gdk_window_get_window_type: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub gdk_window_get_toplevel: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,

    // Optional GdkPixbuf (embedded Zenko Browser PNG app & topbar icon)
    pub gdk_pixbuf_loader_new: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub gdk_pixbuf_loader_write: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut *mut GError) -> GBoolean>,
    pub gdk_pixbuf_loader_close: Option<unsafe extern "C" fn(*mut c_void, *mut *mut GError) -> GBoolean>,
    pub gdk_pixbuf_loader_get_pixbuf: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub gdk_pixbuf_scale_simple: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int) -> *mut c_void>,

    // Optional glibc heap trim (`flutterff-rs` RAM diet)
    pub malloc_trim: Option<unsafe extern "C" fn(usize) -> c_int>,

    // Cairo (PNG snapshots + in-memory PDF export)
    pub cairo_surface_write_to_png_stream:
        unsafe extern "C" fn(*mut c_void, CairoWriteFunc, *mut c_void) -> c_int,
    pub cairo_surface_destroy: unsafe extern "C" fn(*mut c_void),
    pub cairo_surface_finish: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cairo_surface_flush: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cairo_image_surface_create:
        Option<unsafe extern "C" fn(c_int, c_int, c_int) -> *mut c_void>,
    pub cairo_image_surface_get_width: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub cairo_image_surface_get_height: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub cairo_pdf_surface_create_for_stream:
        Option<unsafe extern "C" fn(CairoWriteFunc, *mut c_void, f64, f64) -> *mut c_void>,
    pub cairo_create: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub cairo_set_source_surface: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f64, f64)>,
    pub cairo_paint: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cairo_show_page: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cairo_destroy: Option<unsafe extern "C" fn(*mut c_void)>,

    // JavaScriptCore
    pub jsc_value_is_undefined: unsafe extern "C" fn(*mut c_void) -> GBoolean,
    pub jsc_value_to_json: unsafe extern "C" fn(*mut c_void, c_uint) -> *mut c_char,
    pub jsc_value_to_string: unsafe extern "C" fn(*mut c_void) -> *mut c_char,

    // WebKit2GTK 4.1 (true C-variadic signature for `webkit_website_data_manager_new`)
    pub webkit_website_data_manager_new:
        unsafe extern "C" fn(*const c_char, ...) -> *mut c_void,
    pub webkit_website_data_manager_new_ephemeral: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub webkit_website_data_manager_clear: Option<
        unsafe extern "C" fn(
            *mut c_void,
            c_uint,
            i64,
            *mut c_void,
            *const c_void,
            *mut c_void,
        ),
    >,
    pub webkit_website_data_manager_get_cookie_manager:
        unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub webkit_cookie_manager_set_persistent_storage:
        unsafe extern "C" fn(*mut c_void, *const c_char, c_int),
    pub webkit_cookie_manager_set_accept_policy: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub webkit_website_data_manager_set_itp_enabled:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_cookie_manager_get_cookies: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *mut c_void,
            GAsyncReadyCallback,
            *mut c_void,
        ),
    >,
    pub webkit_cookie_manager_get_cookies_finish:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut GList>,
    pub webkit_cookie_manager_get_all_cookies: Option<
        unsafe extern "C" fn(*mut c_void, *mut c_void, GAsyncReadyCallback, *mut c_void),
    >,
    pub webkit_cookie_manager_get_all_cookies_finish:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut GList>,
    pub webkit_cookie_manager_add_cookie: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            GAsyncReadyCallback,
            *mut c_void,
        ),
    >,
    pub webkit_cookie_manager_add_cookie_finish:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> GBoolean>,
    pub webkit_cookie_manager_delete_cookie: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            GAsyncReadyCallback,
            *mut c_void,
        ),
    >,
    pub webkit_cookie_manager_delete_cookie_finish:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> GBoolean>,
    pub soup_cookie_new: Option<
        unsafe extern "C" fn(
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            c_int,
        ) -> *mut c_void,
    >,
    pub soup_cookie_free: Option<unsafe extern "C" fn(*mut c_void)>,
    pub soup_cookie_get_name: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub soup_cookie_get_value: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub soup_cookie_get_domain: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub soup_cookie_get_path: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub soup_cookie_get_secure: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub soup_cookie_get_http_only: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub soup_cookie_set_secure: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub soup_cookie_set_http_only: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_web_context_new_with_website_data_manager:
        unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub webkit_web_context_set_cache_model: unsafe extern "C" fn(*mut c_void, c_int),
    pub webkit_web_context_clear_cache: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_user_content_manager_new: unsafe extern "C" fn() -> *mut c_void,
    pub webkit_user_content_manager_add_script: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub webkit_user_content_manager_register_script_message_handler:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> GBoolean>,
    pub webkit_javascript_result_get_js_value:
        Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub webkit_user_content_manager_add_filter: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub webkit_user_content_manager_remove_filter_by_id:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub webkit_user_content_filter_store_new:
        Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    pub webkit_user_content_filter_store_load: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *mut c_void,
            GAsyncReadyCallback,
            *mut c_void,
        ),
    >,
    pub webkit_user_content_filter_store_load_finish:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void>,
    pub webkit_user_content_filter_store_save: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *mut c_void,
            *mut c_void,
            GAsyncReadyCallback,
            *mut c_void,
        ),
    >,
    pub webkit_user_content_filter_store_save_finish:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void>,
    pub webkit_user_content_filter_unref: Option<unsafe extern "C" fn(*mut c_void)>,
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
    pub webkit_settings_set_enable_page_cache: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_hardware_acceleration_policy:
        Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub webkit_settings_set_enable_media_stream:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_media: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_media_playback_allows_inline:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_media_playback_requires_user_gesture:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_developer_extras:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_mediasource:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_media_capabilities:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_webgl:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_webaudio:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_smooth_scrolling:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_encrypted_media:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_dns_prefetching:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_back_forward_navigation_gestures:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_enable_offline_web_application_cache:
        Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_settings_set_user_agent:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub webkit_web_view_set_background_color:
        Option<unsafe extern "C" fn(*mut c_void, *const GdkRGBA)>,
    pub webkit_web_view_set_is_muted: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_web_view_is_playing_audio: Option<unsafe extern "C" fn(*mut c_void) -> GBoolean>,
    pub webkit_web_view_set_zoom_level: Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub webkit_web_view_get_zoom_level: Option<unsafe extern "C" fn(*mut c_void) -> f64>,
    pub webkit_web_view_get_estimated_load_progress:
        Option<unsafe extern "C" fn(*mut c_void) -> f64>,
    pub webkit_web_view_stop_loading: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_web_view_terminate_web_process: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_web_view_get_inspector: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub webkit_web_inspector_show: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_web_inspector_close: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_script_dialog_ref: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub webkit_script_dialog_unref: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_script_dialog_close: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_script_dialog_get_dialog_type: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub webkit_script_dialog_get_message: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub webkit_script_dialog_confirm_set_confirmed: Option<unsafe extern "C" fn(*mut c_void, GBoolean)>,
    pub webkit_script_dialog_prompt_set_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub webkit_download_get_request: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub webkit_uri_request_get_uri: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub webkit_download_set_destination: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub webkit_download_get_received_data_length: Option<unsafe extern "C" fn(*mut c_void) -> u64>,
    pub webkit_web_view_get_type: unsafe extern "C" fn() -> GType,
    pub webkit_web_view_load_uri: unsafe extern "C" fn(*mut c_void, *const c_char),
    pub webkit_web_view_load_html:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    pub webkit_web_view_get_find_controller:
        Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub webkit_find_controller_search:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32)>,
    pub webkit_find_controller_search_next: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_find_controller_search_previous: Option<unsafe extern "C" fn(*mut c_void)>,
    pub webkit_find_controller_search_finish: Option<unsafe extern "C" fn(*mut c_void)>,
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
    pub webkit_memory_pressure_settings_set_poll_interval:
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
            let gdk = open_lib(ZBROWSER_GDK_SO_CANDIDATES, "GDK3")?;
            let pixbuf = open_lib(ZBROWSER_GDK_PIXBUF_SO_CANDIDATES, "GdkPixbuf").ok();
            let gtk = open_lib(ZBROWSER_GTK_SO_CANDIDATES, "GTK3")?;
            let cairo = open_lib(ZBROWSER_CAIRO_SO_CANDIDATES, "Cairo")?;
            let jsc = open_lib(ZBROWSER_JSC_SO_CANDIDATES, "JavaScriptCoreGTK 4.1")?;
            let wk = open_lib(ZBROWSER_WEBKIT_SO_CANDIDATES, "WebKit2GTK 4.1")?;

            Ok(Self {
                g_free: load_sym(glib, "g_free")?,
                g_error_free: load_sym(glib, "g_error_free")?,
                g_idle_add: load_sym(glib, "g_idle_add")?,
                g_timeout_add_full: load_sym(glib, "g_timeout_add_full")?,
                g_source_remove: load_sym(glib, "g_source_remove")?,
                g_set_prgname: load_opt_sym(glib, "g_set_prgname"),
                g_set_application_name: load_opt_sym(glib, "g_set_application_name"),
                g_bytes_new: load_opt_sym(glib, "g_bytes_new"),
                g_bytes_unref: load_opt_sym(glib, "g_bytes_unref"),
                g_list_free: load_opt_sym(glib, "g_list_free"),
                g_list_free_full: load_opt_sym(glib, "g_list_free_full"),

                g_object_ref: load_opt_sym(gobj, "g_object_ref"),
                g_object_ref_sink: load_sym(gobj, "g_object_ref_sink")?,
                g_object_unref: load_sym(gobj, "g_object_unref")?,
                g_type_from_name: load_opt_sym(gobj, "g_type_from_name"),
                g_object_set: load_opt_sym(gobj, "g_object_set"),
                g_object_new: load_sym(gobj, "g_object_new")?,
                g_signal_connect_data: load_sym(gobj, "g_signal_connect_data")?,
                g_signal_handler_disconnect: load_sym(gobj, "g_signal_handler_disconnect")?,

                gtk_init_check: load_sym(gtk, "gtk_init_check")?,
                gtk_main: load_sym(gtk, "gtk_main")?,
                gtk_main_quit: load_sym(gtk, "gtk_main_quit")?,
                gtk_main_iteration_do: load_opt_sym(gtk, "gtk_main_iteration_do"),
                gtk_window_new: load_sym(gtk, "gtk_window_new")?,
                gtk_offscreen_window_new: load_opt_sym(gtk, "gtk_offscreen_window_new"),
                gtk_window_set_title: load_sym(gtk, "gtk_window_set_title")?,
                gtk_window_set_default_size: load_sym(gtk, "gtk_window_set_default_size")?,
                gtk_window_resize: load_sym(gtk, "gtk_window_resize")?,
                gtk_window_set_focus_on_map: load_sym(gtk, "gtk_window_set_focus_on_map")?,
                gtk_window_present: load_opt_sym(gtk, "gtk_window_present"),
                gtk_container_add: load_sym(gtk, "gtk_container_add")?,
                gtk_container_remove: load_opt_sym(gtk, "gtk_container_remove"),
                gtk_widget_set_size_request: load_opt_sym(gtk, "gtk_widget_set_size_request"),
                gtk_widget_queue_resize: load_opt_sym(gtk, "gtk_widget_queue_resize"),
                gtk_widget_set_can_focus: load_opt_sym(gtk, "gtk_widget_set_can_focus"),
                gtk_widget_event: load_opt_sym(gtk, "gtk_widget_event"),
                gtk_widget_show_all: load_sym(gtk, "gtk_widget_show_all")?,
                gtk_widget_show: load_sym(gtk, "gtk_widget_show")?,
                gtk_widget_hide: load_opt_sym(gtk, "gtk_widget_hide"),
                gtk_widget_set_no_show_all: load_opt_sym(gtk, "gtk_widget_set_no_show_all"),
                gtk_widget_get_visible: load_opt_sym(gtk, "gtk_widget_get_visible"),
                gtk_widget_destroy: load_sym(gtk, "gtk_widget_destroy")?,
                gtk_notebook_new: load_sym(gtk, "gtk_notebook_new")?,
                gtk_notebook_set_show_tabs: load_sym(gtk, "gtk_notebook_set_show_tabs")?,
                gtk_notebook_set_show_border: load_sym(gtk, "gtk_notebook_set_show_border")?,
                gtk_notebook_append_page: load_sym(gtk, "gtk_notebook_append_page")?,
                gtk_notebook_set_current_page: load_sym(gtk, "gtk_notebook_set_current_page")?,
                gtk_notebook_remove_page: load_sym(gtk, "gtk_notebook_remove_page")?,
                gtk_label_new: load_sym(gtk, "gtk_label_new")?,
                gtk_header_bar_new: load_opt_sym(gtk, "gtk_header_bar_new"),
                gtk_header_bar_set_show_close_button: load_opt_sym(
                    gtk,
                    "gtk_header_bar_set_show_close_button",
                ),
                gtk_header_bar_set_custom_title: load_opt_sym(
                    gtk,
                    "gtk_header_bar_set_custom_title",
                ),
                gtk_header_bar_pack_start: load_opt_sym(gtk, "gtk_header_bar_pack_start"),
                gtk_header_bar_pack_end: load_opt_sym(gtk, "gtk_header_bar_pack_end"),
                gtk_window_set_titlebar: load_opt_sym(gtk, "gtk_window_set_titlebar"),
                gtk_window_set_icon: load_opt_sym(gtk, "gtk_window_set_icon"),
                gtk_window_set_default_icon: load_opt_sym(gtk, "gtk_window_set_default_icon"),
                gtk_window_set_icon_name: load_opt_sym(gtk, "gtk_window_set_icon_name"),
                gtk_image_new_from_pixbuf: load_opt_sym(gtk, "gtk_image_new_from_pixbuf"),
                gtk_window_iconify: load_opt_sym(gtk, "gtk_window_iconify"),
                gtk_window_maximize: load_opt_sym(gtk, "gtk_window_maximize"),
                gtk_window_unmaximize: load_opt_sym(gtk, "gtk_window_unmaximize"),
                gtk_window_is_maximized: load_opt_sym(gtk, "gtk_window_is_maximized"),
                gtk_window_close: load_opt_sym(gtk, "gtk_window_close"),
                gtk_toggle_button_new_with_label: load_opt_sym(
                    gtk,
                    "gtk_toggle_button_new_with_label",
                ),
                gtk_toggle_button_get_active: load_opt_sym(gtk, "gtk_toggle_button_get_active"),
                gtk_button_new_with_label: load_opt_sym(gtk, "gtk_button_new_with_label"),
                gtk_button_set_label: load_opt_sym(gtk, "gtk_button_set_label"),
                gtk_box_new: load_opt_sym(gtk, "gtk_box_new"),
                gtk_box_pack_start: load_opt_sym(gtk, "gtk_box_pack_start"),
                gtk_widget_set_name: load_opt_sym(gtk, "gtk_widget_set_name"),
                gtk_widget_set_tooltip_text: load_opt_sym(gtk, "gtk_widget_set_tooltip_text"),
                gtk_widget_get_window: load_opt_sym(gtk, "gtk_widget_get_window"),
                gtk_widget_get_has_window: load_opt_sym(gtk, "gtk_widget_get_has_window"),
                gtk_widget_get_allocation: load_opt_sym(gtk, "gtk_widget_get_allocation"),
                gtk_widget_translate_coordinates: load_opt_sym(
                    gtk,
                    "gtk_widget_translate_coordinates",
                ),
                gtk_widget_get_toplevel: load_opt_sym(gtk, "gtk_widget_get_toplevel"),
                gtk_widget_grab_focus: load_opt_sym(gtk, "gtk_widget_grab_focus"),
                gtk_widget_has_focus: load_opt_sym(gtk, "gtk_widget_has_focus"),
                gtk_widget_set_hexpand: load_opt_sym(gtk, "gtk_widget_set_hexpand"),
                gtk_widget_draw: load_opt_sym(gtk, "gtk_widget_draw"),
                gtk_widget_queue_draw: load_opt_sym(gtk, "gtk_widget_queue_draw"),
                gtk_entry_new: load_opt_sym(gtk, "gtk_entry_new"),
                gtk_entry_set_text: load_opt_sym(gtk, "gtk_entry_set_text"),
                gtk_entry_get_text: load_opt_sym(gtk, "gtk_entry_get_text"),
                gtk_entry_set_placeholder_text: load_opt_sym(gtk, "gtk_entry_set_placeholder_text"),
                gtk_entry_set_progress_fraction: load_opt_sym(
                    gtk,
                    "gtk_entry_set_progress_fraction",
                ),
                gtk_entry_set_width_chars: load_opt_sym(gtk, "gtk_entry_set_width_chars"),
                gtk_entry_set_completion: load_opt_sym(gtk, "gtk_entry_set_completion"),
                gtk_entry_completion_new: load_opt_sym(gtk, "gtk_entry_completion_new"),
                gtk_entry_completion_set_model: load_opt_sym(gtk, "gtk_entry_completion_set_model"),
                gtk_entry_completion_set_text_column: load_opt_sym(
                    gtk,
                    "gtk_entry_completion_set_text_column",
                ),
                gtk_entry_completion_set_minimum_key_length: load_opt_sym(
                    gtk,
                    "gtk_entry_completion_set_minimum_key_length",
                ),
                gtk_entry_completion_set_inline_completion: load_opt_sym(
                    gtk,
                    "gtk_entry_completion_set_inline_completion",
                ),
                gtk_entry_completion_set_popup_completion: load_opt_sym(
                    gtk,
                    "gtk_entry_completion_set_popup_completion",
                ),
                gtk_list_store_newv: load_opt_sym(gtk, "gtk_list_store_newv"),
                gtk_list_store_clear: load_opt_sym(gtk, "gtk_list_store_clear"),
                gtk_list_store_append: load_opt_sym(gtk, "gtk_list_store_append"),
                gtk_list_store_set: load_opt_sym(gtk, "gtk_list_store_set"),
                gtk_editable_select_region: load_opt_sym(gtk, "gtk_editable_select_region"),
                gtk_settings_get_default: load_opt_sym(gtk, "gtk_settings_get_default"),
                gtk_settings_set_long_property: load_opt_sym(gtk, "gtk_settings_set_long_property"),
                gtk_label_set_text: load_opt_sym(gtk, "gtk_label_set_text"),
                gtk_label_set_ellipsize: load_opt_sym(gtk, "gtk_label_set_ellipsize"),
                gtk_notebook_set_tab_label_text: load_opt_sym(
                    gtk,
                    "gtk_notebook_set_tab_label_text",
                ),
                gtk_notebook_set_scrollable: load_opt_sym(gtk, "gtk_notebook_set_scrollable"),
                gtk_css_provider_new: load_opt_sym(gtk, "gtk_css_provider_new"),
                gtk_css_provider_load_from_data: load_opt_sym(
                    gtk,
                    "gtk_css_provider_load_from_data",
                ),
                gtk_style_context_add_provider_for_screen: load_opt_sym(
                    gtk,
                    "gtk_style_context_add_provider_for_screen",
                ),
                gtk_main_do_event: load_opt_sym(gtk, "gtk_main_do_event"),

                gdk_screen_get_default: load_opt_sym(gdk, "gdk_screen_get_default"),
                gdk_screen_set_resolution: load_opt_sym(gdk, "gdk_screen_set_resolution"),
                gdk_display_get_default: load_opt_sym(gdk, "gdk_display_get_default"),
                gdk_display_get_default_seat: load_opt_sym(gdk, "gdk_display_get_default_seat"),
                gdk_seat_get_pointer: load_opt_sym(gdk, "gdk_seat_get_pointer"),
                gdk_event_new: load_opt_sym(gdk, "gdk_event_new"),
                gdk_event_free: load_opt_sym(gdk, "gdk_event_free"),
                gdk_event_set_device: load_opt_sym(gdk, "gdk_event_set_device"),
                gdk_window_get_origin: load_opt_sym(gdk, "gdk_window_get_origin"),
                gdk_window_get_window_type: load_opt_sym(gdk, "gdk_window_get_window_type"),
                gdk_window_get_toplevel: load_opt_sym(gdk, "gdk_window_get_toplevel"),

                gdk_pixbuf_loader_new: pixbuf.and_then(|h| load_opt_sym(h, "gdk_pixbuf_loader_new")),
                gdk_pixbuf_loader_write: pixbuf.and_then(|h| load_opt_sym(h, "gdk_pixbuf_loader_write")),
                gdk_pixbuf_loader_close: pixbuf.and_then(|h| load_opt_sym(h, "gdk_pixbuf_loader_close")),
                gdk_pixbuf_loader_get_pixbuf: pixbuf.and_then(|h| load_opt_sym(h, "gdk_pixbuf_loader_get_pixbuf")),
                gdk_pixbuf_scale_simple: pixbuf.and_then(|h| load_opt_sym(h, "gdk_pixbuf_scale_simple")),

                malloc_trim: load_opt_sym(std::ptr::null_mut(), "malloc_trim"),

                cairo_surface_write_to_png_stream: load_sym(
                    cairo,
                    "cairo_surface_write_to_png_stream",
                )?,
                cairo_surface_destroy: load_sym(cairo, "cairo_surface_destroy")?,
                cairo_surface_finish: load_opt_sym(cairo, "cairo_surface_finish"),
                cairo_surface_flush: load_opt_sym(cairo, "cairo_surface_flush"),
                cairo_image_surface_create: load_opt_sym(cairo, "cairo_image_surface_create"),
                cairo_image_surface_get_width: load_opt_sym(cairo, "cairo_image_surface_get_width"),
                cairo_image_surface_get_height: load_opt_sym(
                    cairo,
                    "cairo_image_surface_get_height",
                ),
                cairo_pdf_surface_create_for_stream: load_opt_sym(
                    cairo,
                    "cairo_pdf_surface_create_for_stream",
                ),
                cairo_create: load_opt_sym(cairo, "cairo_create"),
                cairo_set_source_surface: load_opt_sym(cairo, "cairo_set_source_surface"),
                cairo_paint: load_opt_sym(cairo, "cairo_paint"),
                cairo_show_page: load_opt_sym(cairo, "cairo_show_page"),
                cairo_destroy: load_opt_sym(cairo, "cairo_destroy"),

                jsc_value_is_undefined: load_sym(jsc, "jsc_value_is_undefined")?,
                jsc_value_to_json: load_sym(jsc, "jsc_value_to_json")?,
                jsc_value_to_string: load_sym(jsc, "jsc_value_to_string")?,

                webkit_website_data_manager_new: load_sym(
                    wk,
                    "webkit_website_data_manager_new",
                )?,
                webkit_website_data_manager_new_ephemeral: load_opt_sym(
                    wk,
                    "webkit_website_data_manager_new_ephemeral",
                ),
                webkit_website_data_manager_clear: load_opt_sym(
                    wk,
                    "webkit_website_data_manager_clear",
                ),
                webkit_website_data_manager_get_cookie_manager: load_sym(
                    wk,
                    "webkit_website_data_manager_get_cookie_manager",
                )?,
                webkit_cookie_manager_set_persistent_storage: load_sym(
                    wk,
                    "webkit_cookie_manager_set_persistent_storage",
                )?,
                webkit_cookie_manager_set_accept_policy: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_set_accept_policy",
                ),
                webkit_website_data_manager_set_itp_enabled: load_opt_sym(
                    wk,
                    "webkit_website_data_manager_set_itp_enabled",
                ),
                webkit_cookie_manager_get_cookies: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_get_cookies",
                ),
                webkit_cookie_manager_get_cookies_finish: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_get_cookies_finish",
                ),
                webkit_cookie_manager_get_all_cookies: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_get_all_cookies",
                ),
                webkit_cookie_manager_get_all_cookies_finish: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_get_all_cookies_finish",
                ),
                webkit_cookie_manager_add_cookie: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_add_cookie",
                ),
                webkit_cookie_manager_add_cookie_finish: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_add_cookie_finish",
                ),
                webkit_cookie_manager_delete_cookie: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_delete_cookie",
                ),
                webkit_cookie_manager_delete_cookie_finish: load_opt_sym(
                    wk,
                    "webkit_cookie_manager_delete_cookie_finish",
                ),
                soup_cookie_new: load_opt_sym(wk, "soup_cookie_new"),
                soup_cookie_free: load_opt_sym(wk, "soup_cookie_free"),
                soup_cookie_get_name: load_opt_sym(wk, "soup_cookie_get_name"),
                soup_cookie_get_value: load_opt_sym(wk, "soup_cookie_get_value"),
                soup_cookie_get_domain: load_opt_sym(wk, "soup_cookie_get_domain"),
                soup_cookie_get_path: load_opt_sym(wk, "soup_cookie_get_path"),
                soup_cookie_get_secure: load_opt_sym(wk, "soup_cookie_get_secure"),
                soup_cookie_get_http_only: load_opt_sym(wk, "soup_cookie_get_http_only"),
                soup_cookie_set_secure: load_opt_sym(wk, "soup_cookie_set_secure"),
                soup_cookie_set_http_only: load_opt_sym(wk, "soup_cookie_set_http_only"),
                webkit_web_context_new_with_website_data_manager: load_sym(
                    wk,
                    "webkit_web_context_new_with_website_data_manager",
                )?,
                webkit_web_context_set_cache_model: load_sym(
                    wk,
                    "webkit_web_context_set_cache_model",
                )?,
                webkit_web_context_clear_cache: load_opt_sym(wk, "webkit_web_context_clear_cache"),
                webkit_user_content_manager_new: load_sym(wk, "webkit_user_content_manager_new")?,
                webkit_user_content_manager_add_script: load_sym(
                    wk,
                    "webkit_user_content_manager_add_script",
                )?,
                webkit_user_content_manager_register_script_message_handler: load_opt_sym(
                    wk,
                    "webkit_user_content_manager_register_script_message_handler",
                ),
                webkit_javascript_result_get_js_value: load_opt_sym(
                    wk,
                    "webkit_javascript_result_get_js_value",
                ),
                webkit_user_content_manager_add_filter: load_opt_sym(
                    wk,
                    "webkit_user_content_manager_add_filter",
                ),
                webkit_user_content_manager_remove_filter_by_id: load_opt_sym(
                    wk,
                    "webkit_user_content_manager_remove_filter_by_id",
                ),
                webkit_user_content_filter_store_new: load_opt_sym(
                    wk,
                    "webkit_user_content_filter_store_new",
                ),
                webkit_user_content_filter_store_load: load_opt_sym(
                    wk,
                    "webkit_user_content_filter_store_load",
                ),
                webkit_user_content_filter_store_load_finish: load_opt_sym(
                    wk,
                    "webkit_user_content_filter_store_load_finish",
                ),
                webkit_user_content_filter_store_save: load_opt_sym(
                    wk,
                    "webkit_user_content_filter_store_save",
                ),
                webkit_user_content_filter_store_save_finish: load_opt_sym(
                    wk,
                    "webkit_user_content_filter_store_save_finish",
                ),
                webkit_user_content_filter_unref: load_opt_sym(
                    wk,
                    "webkit_user_content_filter_unref",
                ),
                webkit_user_script_new: load_sym(wk, "webkit_user_script_new")?,
                webkit_user_script_unref: load_sym(wk, "webkit_user_script_unref")?,
                webkit_settings_new: load_sym(wk, "webkit_settings_new")?,
                webkit_settings_set_auto_load_images: load_sym(
                    wk,
                    "webkit_settings_set_auto_load_images",
                )?,
                webkit_settings_set_enable_page_cache: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_page_cache",
                ),
                webkit_settings_set_hardware_acceleration_policy: load_opt_sym(
                    wk,
                    "webkit_settings_set_hardware_acceleration_policy",
                ),
                webkit_settings_set_enable_media_stream: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_media_stream",
                ),
                webkit_settings_set_enable_media: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_media",
                ),
                webkit_settings_set_media_playback_allows_inline: load_opt_sym(
                    wk,
                    "webkit_settings_set_media_playback_allows_inline",
                ),
                webkit_settings_set_media_playback_requires_user_gesture: load_opt_sym(
                    wk,
                    "webkit_settings_set_media_playback_requires_user_gesture",
                ),
                webkit_settings_set_enable_developer_extras: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_developer_extras",
                ),
                webkit_settings_set_enable_mediasource: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_mediasource",
                ),
                webkit_settings_set_enable_media_capabilities: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_media_capabilities",
                ),
                webkit_settings_set_enable_webgl: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_webgl",
                ),
                webkit_settings_set_enable_webaudio: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_webaudio",
                ),
                webkit_settings_set_enable_smooth_scrolling: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_smooth_scrolling",
                ),
                webkit_settings_set_enable_encrypted_media: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_encrypted_media",
                ),
                webkit_settings_set_enable_dns_prefetching: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_dns_prefetching",
                ),
                webkit_settings_set_enable_back_forward_navigation_gestures: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_back_forward_navigation_gestures",
                ),
                webkit_settings_set_enable_offline_web_application_cache: load_opt_sym(
                    wk,
                    "webkit_settings_set_enable_offline_web_application_cache",
                ),
                webkit_settings_set_user_agent: load_opt_sym(
                    wk,
                    "webkit_settings_set_user_agent",
                ),
                webkit_web_view_set_background_color: load_opt_sym(
                    wk,
                    "webkit_web_view_set_background_color",
                ),
                webkit_web_view_set_is_muted: load_opt_sym(wk, "webkit_web_view_set_is_muted"),
                webkit_web_view_is_playing_audio: load_opt_sym(
                    wk,
                    "webkit_web_view_is_playing_audio",
                ),
                webkit_web_view_set_zoom_level: load_opt_sym(wk, "webkit_web_view_set_zoom_level"),
                webkit_web_view_get_zoom_level: load_opt_sym(wk, "webkit_web_view_get_zoom_level"),
                webkit_web_view_get_estimated_load_progress: load_opt_sym(
                    wk,
                    "webkit_web_view_get_estimated_load_progress",
                ),
                webkit_web_view_stop_loading: load_opt_sym(wk, "webkit_web_view_stop_loading"),
                webkit_web_view_terminate_web_process: load_opt_sym(
                    wk,
                    "webkit_web_view_terminate_web_process",
                ),
                webkit_web_view_get_inspector: load_opt_sym(wk, "webkit_web_view_get_inspector"),
                webkit_web_inspector_show: load_opt_sym(wk, "webkit_web_inspector_show"),
                webkit_web_inspector_close: load_opt_sym(wk, "webkit_web_inspector_close"),
                webkit_script_dialog_ref: load_opt_sym(wk, "webkit_script_dialog_ref"),
                webkit_script_dialog_unref: load_opt_sym(wk, "webkit_script_dialog_unref"),
                webkit_script_dialog_close: load_opt_sym(wk, "webkit_script_dialog_close"),
                webkit_script_dialog_get_dialog_type: load_opt_sym(
                    wk,
                    "webkit_script_dialog_get_dialog_type",
                ),
                webkit_script_dialog_get_message: load_opt_sym(
                    wk,
                    "webkit_script_dialog_get_message",
                ),
                webkit_script_dialog_confirm_set_confirmed: load_opt_sym(
                    wk,
                    "webkit_script_dialog_confirm_set_confirmed",
                ),
                webkit_script_dialog_prompt_set_text: load_opt_sym(
                    wk,
                    "webkit_script_dialog_prompt_set_text",
                ),
                webkit_download_get_request: load_opt_sym(wk, "webkit_download_get_request"),
                webkit_uri_request_get_uri: load_opt_sym(wk, "webkit_uri_request_get_uri"),
                webkit_download_set_destination: load_opt_sym(
                    wk,
                    "webkit_download_set_destination",
                ),
                webkit_download_get_received_data_length: load_opt_sym(
                    wk,
                    "webkit_download_get_received_data_length",
                ),
                webkit_web_view_get_type: load_sym(wk, "webkit_web_view_get_type")?,
                webkit_web_view_load_uri: load_sym(wk, "webkit_web_view_load_uri")?,
                webkit_web_view_load_html: load_opt_sym(wk, "webkit_web_view_load_html"),
                webkit_web_view_get_find_controller: load_opt_sym(
                    wk,
                    "webkit_web_view_get_find_controller",
                ),
                webkit_find_controller_search: load_opt_sym(wk, "webkit_find_controller_search"),
                webkit_find_controller_search_next: load_opt_sym(
                    wk,
                    "webkit_find_controller_search_next",
                ),
                webkit_find_controller_search_previous: load_opt_sym(
                    wk,
                    "webkit_find_controller_search_previous",
                ),
                webkit_find_controller_search_finish: load_opt_sym(
                    wk,
                    "webkit_find_controller_search_finish",
                ),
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
                webkit_memory_pressure_settings_set_poll_interval: load_opt_sym(
                    wk,
                    "webkit_memory_pressure_settings_set_poll_interval",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gdk_event_key_matches_gtk3_c_abi_layout() {
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(std::mem::size_of::<GdkEventKey>(), 56);
            assert_eq!(std::mem::offset_of!(GdkEventKey, window), 8);
            assert_eq!(std::mem::offset_of!(GdkEventKey, send_event), 16);
            assert_eq!(std::mem::offset_of!(GdkEventKey, time), 20);
            assert_eq!(std::mem::offset_of!(GdkEventKey, state), 24);
            assert_eq!(std::mem::offset_of!(GdkEventKey, keyval), 28);
            assert_eq!(std::mem::offset_of!(GdkEventKey, length), 32);
            assert_eq!(std::mem::offset_of!(GdkEventKey, string), 40);
            assert_eq!(std::mem::offset_of!(GdkEventKey, hardware_keycode), 48);
            assert_eq!(std::mem::offset_of!(GdkEventKey, group), 50);
            assert_eq!(std::mem::offset_of!(GdkEventKey, is_modifier), 51);
        }
    }
}
