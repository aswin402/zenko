//! Native GTK3 / GDK3 focus, pointer, drag, and keyboard event synthesis for `zenko-webkit`.
//! Ensures `document.hasFocus()` is true even inside offscreen/headless containers by emitting
//! authentic `GDK_FOCUS_CHANGE` + `GdkEventKey` / `GdkEventButton` events.

#![cfg(target_os = "linux")]

use crate::ffi::{
    GDK_2BUTTON_PRESS, GDK_BUTTON_PRESS, GDK_BUTTON_RELEASE, GDK_BUTTON1_MASK, GDK_BUTTON2_MASK,
    GDK_BUTTON3_MASK, GDK_CONTROL_MASK, GDK_FOCUS_CHANGE, GDK_KEY_PRESS, GDK_KEY_RELEASE,
    GDK_MOD1_MASK, GDK_MOTION_NOTIFY, GDK_SHIFT_MASK, GDK_SUPER_MASK, GDK_WINDOW_OFFSCREEN,
    GdkEventButton, GdkEventFocus, GdkEventKey, GdkEventMotion, GtkAllocation, WebKitApi,
};
use crate::protocol::map_key_descriptor;
use libc::{c_char, c_int, c_void};
use std::ptr;
use std::sync::OnceLock;
use std::time::Instant;

fn gdk_event_timestamp_ms() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    let origin = START.get_or_init(Instant::now);
    1000u32.wrapping_add(origin.elapsed().as_millis() as u32)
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

/// Returns `true` when `gdk_win` (or its GDK toplevel) is an offscreen `GdkWindow`.
/// Avoids calling X11-only origin queries on offscreen drawables, preventing GDK stderr warnings.
unsafe fn is_offscreen_gdk_window(api: &WebKitApi, gdk_win: *mut c_void) -> bool {
    if gdk_win.is_null() {
        return false;
    }
    let Some(get_type) = api.gdk_window_get_window_type else {
        return false;
    };
    if unsafe { get_type(gdk_win) } == GDK_WINDOW_OFFSCREEN {
        return true;
    }
    if let Some(get_top) = api.gdk_window_get_toplevel {
        let top = unsafe { get_top(gdk_win) };
        if !top.is_null() && unsafe { get_type(top) } == GDK_WINDOW_OFFSCREEN {
            return true;
        }
    }
    false
}

/// Activates or clears GTK/GDK window focus on a `WebKitWebView`.
/// Essential in `GtkOffscreenWindow` / Xvfb headless modes where no window manager sends
/// `GDK_FOCUS_CHANGE`, otherwise `document.hasFocus()` stays `false` and keyboard input drops.
pub fn apply_webkit_focus_state(
    api: &WebKitApi,
    _window: *mut c_void,
    view: *mut c_void,
    focused: bool,
) {
    if view.is_null() {
        return;
    }
    unsafe {
        if let Some(set_can_focus) = api.gtk_widget_set_can_focus {
            set_can_focus(view, 1);
        }
        if focused
            && let Some(grab) = api.gtk_widget_grab_focus
        {
            grab(view);
        }
        // Only emit synthetic `GDK_FOCUS_CHANGE` once `view` itself is realized with its own
        // `GdkWindow`; sending focus to an unrealized view triggers `gdk_window_get_origin` criticals.
        let gdk_win = api
            .gtk_widget_get_window
            .map(|get_win| get_win(view))
            .unwrap_or(ptr::null_mut());
        if gdk_win.is_null() {
            return;
        }
        let (Some(ev_new), Some(ev_free), Some(widget_event)) =
            (api.gdk_event_new, api.gdk_event_free, api.gtk_widget_event)
        else {
            return;
        };
        let raw = ev_new(GDK_FOCUS_CHANGE);
        if raw.is_null() {
            return;
        }
        if let Some(ref_fn) = api.g_object_ref {
            let _ = ref_fn(gdk_win);
        }
        let ev = raw as *mut GdkEventFocus;
        (*ev).window = gdk_win;
        (*ev).send_event = 1;
        (*ev).in_focus = i16::from(focused);
        let _ = widget_event(view, raw);
        ev_free(raw);
    }
}

/// Translates WebKit viewport CSS `(x, y)` coordinates into exact `GdkWindow`-local
/// and root coordinates, accounting for GTK3 CSD shadows, HeaderBar height, and notebook tabs.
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
        let (ox, oy) = match (is_offscreen_gdk_window(api, gdk_win), api.gdk_window_get_origin) {
            (false, Some(orig_fn)) => {
                let mut rx: c_int = 0;
                let mut ry: c_int = 0;
                let _ = orig_fn(gdk_win, &mut rx, &mut ry);
                (f64::from(rx), f64::from(ry))
            }
            _ => (0.0, 0.0),
        };
        Some((gdk_win, win_x, win_y, ox + win_x, oy + win_y))
    }
}

/// Dispatches a genuine OS-level GDK3 `GDK_MOTION_NOTIFY` event to `WebKitWebView`.
pub fn synthesize_gdk_motion(api: &WebKitApi, view: *mut c_void, x: f64, y: f64, state: u32) -> bool {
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
pub fn synthesize_gdk_click(
    api: &WebKitApi,
    window: *mut c_void,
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
    apply_webkit_focus_state(api, window, view, true);
    unsafe {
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
pub fn synthesize_gdk_drag(
    api: &WebKitApi,
    window: *mut c_void,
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
    apply_webkit_focus_state(api, window, view, true);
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

/// Dispatches authentic native `GdkEventKey` press + release directly into `WebKitWebView`
/// via `gtk_widget_event`, after guaranteeing GTK focus (`GDK_FOCUS_CHANGE`).
pub fn synthesize_gdk_key(
    api: &WebKitApi,
    window: *mut c_void,
    view: *mut c_void,
    key: &str,
    modifiers: u8,
) -> bool {
    if view.is_null() {
        return false;
    }
    let (logical_key, _, _, mut keyval, hw_keycode) = map_key_descriptor(key);
    if keyval == 0 {
        return false;
    }
    let mut gdk_state: u32 = 0;
    if (modifiers & 8) != 0 {
        gdk_state |= GDK_SHIFT_MASK;
        if keyval == 0xff09 {
            keyval = 0xfe20; // ISO_Left_Tab
        }
    }
    if (modifiers & 2) != 0 {
        gdk_state |= GDK_CONTROL_MASK;
    }
    if (modifiers & 1) != 0 {
        gdk_state |= GDK_MOD1_MASK;
    }
    if (modifiers & 4) != 0 {
        gdk_state |= GDK_SUPER_MASK;
    }

    apply_webkit_focus_state(api, window, view, true);

    let (Some(ev_new), Some(ev_free), Some(widget_event), Some(get_win)) = (
        api.gdk_event_new,
        api.gdk_event_free,
        api.gtk_widget_event,
        api.gtk_widget_get_window,
    ) else {
        return false;
    };

    unsafe {
        let gdk_win = get_win(view);
        if gdk_win.is_null() {
            return false;
        }
        let printable_str = (logical_key.len() == 1 && logical_key.is_ascii())
            .then(|| WebKitApi::cstring(logical_key));

        let emit = |kind: c_int| -> bool {
            let raw = ev_new(kind);
            if raw.is_null() {
                return false;
            }
            if let Some(ref_fn) = api.g_object_ref {
                let _ = ref_fn(gdk_win);
            }
            let ev = &mut *(raw as *mut GdkEventKey);
            ev.window = gdk_win;
            ev.send_event = 1;
            ev.time = gdk_event_timestamp_ms();
            ev.state = gdk_state;
            ev.keyval = keyval;
            if let Some(ref cstr) = printable_str {
                ev.length = cstr.as_bytes().len() as c_int;
                ev.string = cstr.as_ptr() as *mut c_char;
            } else {
                ev.length = 0;
                ev.string = ptr::null_mut();
            }
            ev.hardware_keycode = hw_keycode;
            ev.group = 0;
            ev.is_modifier = 0;
            let handled = widget_event(view, raw) != 0;
            // Clear borrowed CString pointer before gdk_event_free calls g_free(ev->string).
            ev.string = ptr::null_mut();
            ev.length = 0;
            ev_free(raw);
            handled
        };

        let pressed = emit(GDK_KEY_PRESS);
        let _ = emit(GDK_KEY_RELEASE);
        pressed
    }
}
