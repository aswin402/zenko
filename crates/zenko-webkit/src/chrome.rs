//! Minimal theme-matched GTK3 window chrome for Zenko Browser (`zenko-webkit`).
//! Strictly inherits Zenko's active 60/30/10 theme (`bg` / `surface` / `accent`) via `GtkCssProvider`
//! with sleek minimal navigation, live page title, Take-Over pill, DevTools toggle, and custom
//! minimize (`—`), maximize/restore (`□`), and close (`×`) controls.

#![cfg(target_os = "linux")]

use crate::ffi::{
    GTK_ORIENTATION_HORIZONTAL, GTK_STYLE_PROVIDER_PRIORITY_USER, PANGO_ELLIPSIZE_END, WebKitApi,
};
use libc::c_void;
use serde_json::json;
use std::ptr;
use zenko_core::BrowserThemeColors;

pub struct ChromeHandles {
    pub css_provider: *mut c_void,
    pub title_label: *mut c_void,
}

impl Default for ChromeHandles {
    fn default() -> Self {
        Self {
            css_provider: ptr::null_mut(),
            title_label: ptr::null_mut(),
        }
    }
}

fn sanitize_css_color(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 48
        || trimmed.contains(';')
        || trimmed.contains('{')
        || trimmed.contains('}')
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

pub fn build_zenko_gtk_css(theme: &BrowserThemeColors) -> String {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_color(&theme.surface, "#141417");
    let border = sanitize_css_color(&theme.border, "#26262b");
    let text = sanitize_css_color(&theme.text, "#f5f5f6");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");

    let (bar_min_h, bar_pad, bar_border, btn_min_h) = match theme.chrome_style.trim() {
        "compact" => ("26px", "1px 6px", format!("1px solid {border}"), "20px"),
        "stealth" => ("24px", "0px 6px", "none".to_string(), "18px"),
        _ => ("32px", "2px 8px", format!("1px solid {border}"), "22px"),
    };

    let win_ctrl_css = match theme.window_controls.trim() {
        "macos_dots" => format!(
            r#"
headerbar#zenko-topbar button#zenko-win-min,
headerbar#zenko-topbar button#zenko-win-max,
headerbar#zenko-topbar button#zenko-win-close {{
    min-width: 14px;
    min-height: 14px;
    padding: 0;
    margin: 0 3px;
    border-radius: 999px;
    background-color: {surface};
    border: 1px solid {border};
    color: transparent;
    font-size: 1px;
}}
headerbar#zenko-topbar button#zenko-win-min:hover,
headerbar#zenko-topbar button#zenko-win-max:hover {{
    background-color: {muted};
    border-color: {muted};
    color: {bg};
    font-size: 9px;
}}
headerbar#zenko-topbar button#zenko-win-close {{
    background-color: {accent};
    border-color: {accent};
    opacity: 0.78;
}}
headerbar#zenko-topbar button#zenko-win-close:hover {{
    opacity: 1.0;
    background-color: {accent};
    color: {bg};
    font-size: 10px;
}}
"#
        ),
        "pill_icons" => format!(
            r#"
headerbar#zenko-topbar button#zenko-win-min,
headerbar#zenko-topbar button#zenko-win-max,
headerbar#zenko-topbar button#zenko-win-close {{
    min-width: 24px;
    min-height: {btn_min_h};
    padding: 0 7px;
    margin: 0 2px;
    border-radius: 999px;
    background-color: {surface};
    border: 1px solid {border};
    color: {text};
}}
headerbar#zenko-topbar button#zenko-win-close:hover {{
    background-color: {accent};
    color: {bg};
    border-color: {accent};
}}
"#
        ),
        _ => format!(
            r#"
headerbar#zenko-topbar button#zenko-win-close:hover {{
    background-color: {accent};
    color: {bg};
    border-color: {accent};
}}
"#
        ),
    };

    format!(
        r#"
window#zenko-window {{
    background-color: {bg};
    color: {text};
}}
headerbar#zenko-topbar {{
    min-height: {bar_min_h};
    padding: {bar_pad};
    background-color: {bg};
    background-image: none;
    color: {text};
    border-bottom: {bar_border};
    box-shadow: none;
}}
headerbar#zenko-topbar button,
headerbar#zenko-topbar togglebutton {{
    min-height: {btn_min_h};
    min-width: 24px;
    padding: 0 7px;
    margin: 0 1px;
    border-radius: 6px;
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    font-size: 12px;
    font-weight: 500;
}}
headerbar#zenko-topbar button:hover,
headerbar#zenko-topbar togglebutton:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
{win_ctrl_css}
headerbar#zenko-topbar togglebutton#zenko-takeover {{
    padding: 0 9px;
    border-radius: 999px;
    border: 1px solid {border};
    background-color: {surface};
    color: {text};
    font-size: 11px;
}}
headerbar#zenko-topbar togglebutton#zenko-takeover:checked {{
    background-color: {accent};
    color: {bg};
    border-color: {accent};
}}
label#zenko-accent-dot {{
    color: {accent};
    font-size: 10px;
    margin-right: 4px;
}}
label#zenko-title {{
    color: {text};
    font-size: 12px;
    font-weight: 600;
}}
label#zenko-status {{
    color: {muted};
    font-size: 10.5px;
    margin-left: 6px;
}}
notebook#zenko-notebook {{
    background-color: {bg};
    border: none;
}}
notebook#zenko-notebook > header {{
    background-color: {bg};
    background-image: none;
    border-bottom: 1px solid {border};
    padding: 0 6px;
}}
notebook#zenko-notebook > header > tabs > tab {{
    background-color: transparent;
    background-image: none;
    color: {muted};
    padding: 4px 12px;
    margin: 2px 2px 0 2px;
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 6px 6px 0 0;
    box-shadow: none;
    font-size: 11.5px;
}}
notebook#zenko-notebook > header > tabs > tab:hover {{
    background-color: {surface};
    color: {text};
}}
notebook#zenko-notebook > header > tabs > tab:checked {{
    background-color: {surface};
    color: {text};
    border-bottom: 2px solid {accent};
}}
"#
    )
}

pub fn apply_theme_css(api: &WebKitApi, provider: *mut c_void, theme: &BrowserThemeColors) {
    if provider.is_null() {
        return;
    }
    if let Some(load_fn) = api.gtk_css_provider_load_from_data {
        let css = build_zenko_gtk_css(theme);
        let c_css = WebKitApi::cstring(&css);
        unsafe {
            let _ = load_fn(provider, c_css.as_ptr(), -1, ptr::null_mut());
        }
    }
}

pub fn install_global_css_provider(api: &WebKitApi, theme: &BrowserThemeColors) -> *mut c_void {
    let (Some(new_fn), Some(add_fn), Some(screen_fn)) = (
        api.gtk_css_provider_new,
        api.gtk_style_context_add_provider_for_screen,
        api.gdk_screen_get_default,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let provider = new_fn();
        if provider.is_null() {
            return ptr::null_mut();
        }
        apply_theme_css(api, provider, theme);
        let screen = screen_fn();
        if !screen.is_null() {
            add_fn(screen, provider, GTK_STYLE_PROVIDER_PRIORITY_USER);
        }
        provider
    }
}

pub fn set_widget_name(api: &WebKitApi, widget: *mut c_void, name: &str) {
    if !widget.is_null()
        && let Some(set_name) = api.gtk_widget_set_name
    {
        let c = WebKitApi::cstring(name);
        unsafe { set_name(widget, c.as_ptr()) };
    }
}

fn set_tooltip(api: &WebKitApi, widget: *mut c_void, tip: &str) {
    if !widget.is_null()
        && let Some(set_tip) = api.gtk_widget_set_tooltip_text
    {
        let c = WebKitApi::cstring(tip);
        unsafe { set_tip(widget, c.as_ptr()) };
    }
}

pub fn make_clean_tab_title(title: &str, url: &str) -> String {
    let t = title.trim();
    if !t.is_empty() {
        let cut = t.floor_char_boundary(28.min(t.len()));
        return match cut < t.len() {
            true => format!("{}...", &t[..cut]),
            false => t.to_string(),
        };
    }
    let clean_u = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim());
    let host = clean_u.split('/').next().unwrap_or("");
    if !host.is_empty() && host != "about:blank" {
        return host.to_string();
    }
    "New Tab".to_string()
}

pub fn update_header_title(api: &WebKitApi, handles: &ChromeHandles, title: &str, url: &str) {
    if !handles.title_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let clean = make_clean_tab_title(title, url);
        let display = match clean.as_str() {
            "New Tab" => "Zenko Browser".to_string(),
            other => other.to_string(),
        };
        let c = WebKitApi::cstring(&display);
        unsafe { set_txt(handles.title_label, c.as_ptr()) };
    }
}

pub struct WindowActionCtx {
    pub api: WebKitApi,
    pub window: *mut c_void,
}

pub struct TakeoverCtx {
    pub api: WebKitApi,
    pub status_label: *mut c_void,
    pub emit_event: fn(serde_json::Value),
}

pub struct NavActionCtx {
    pub on_action: fn(&'static str),
    pub action: &'static str,
}

extern "C" fn on_minimize_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    if let Some(f) = ctx.api.gtk_window_iconify {
        unsafe { f(ctx.window) };
    }
}

extern "C" fn on_maximize_clicked(btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    let is_max = ctx
        .api
        .gtk_window_is_maximized
        .map(|f| unsafe { f(ctx.window) != 0 })
        .unwrap_or(false);
    if is_max {
        if let Some(f) = ctx.api.gtk_window_unmaximize {
            unsafe { f(ctx.window) };
        }
        if let Some(set_lbl) = ctx.api.gtk_button_set_label {
            let c = WebKitApi::cstring("□");
            unsafe { set_lbl(btn, c.as_ptr()) };
        }
    } else {
        if let Some(f) = ctx.api.gtk_window_maximize {
            unsafe { f(ctx.window) };
        }
        if let Some(set_lbl) = ctx.api.gtk_button_set_label {
            let c = WebKitApi::cstring("❐");
            unsafe { set_lbl(btn, c.as_ptr()) };
        }
    }
}

extern "C" fn on_close_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    if let Some(f) = ctx.api.gtk_window_close {
        unsafe { f(ctx.window) };
    }
}

extern "C" fn on_takeover_toggled(button: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const TakeoverCtx) };
    let active = ctx
        .api
        .gtk_toggle_button_get_active
        .map(|f| unsafe { f(button) != 0 })
        .unwrap_or(false);
    let (btn_lbl, status_lbl) = match active {
        true => ("Resume Zenko", "· Human Control"),
        false => ("Take Over", "· Zenko Active"),
    };
    if let Some(set_lbl) = ctx.api.gtk_button_set_label {
        let c = WebKitApi::cstring(btn_lbl);
        unsafe { set_lbl(button, c.as_ptr()) };
    }
    if !ctx.status_label.is_null()
        && let Some(set_txt) = ctx.api.gtk_label_set_text
    {
        let c = WebKitApi::cstring(status_lbl);
        unsafe { set_txt(ctx.status_label, c.as_ptr()) };
    }
    (ctx.emit_event)(json!({
        "event": "human_takeover_toggled",
        "human_control": active,
    }));
}

extern "C" fn on_nav_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const NavActionCtx) };
    (ctx.on_action)(ctx.action);
}

pub fn attach_minimal_chrome(
    api: &WebKitApi,
    window: *mut c_void,
    theme: &BrowserThemeColors,
    emit_event: fn(serde_json::Value),
    on_nav_action: fn(&'static str),
) -> ChromeHandles {
    set_widget_name(api, window, "zenko-window");
    let css_provider = install_global_css_provider(api, theme);

    let (
        Some(hb_new),
        Some(hb_close),
        Some(hb_pack_start),
        Some(hb_pack_end),
        Some(win_titlebar),
        Some(box_new),
        Some(box_pack_start),
        Some(btn_new),
        Some(toggle_new),
    ) = (
        api.gtk_header_bar_new,
        api.gtk_header_bar_set_show_close_button,
        api.gtk_header_bar_pack_start,
        api.gtk_header_bar_pack_end,
        api.gtk_window_set_titlebar,
        api.gtk_box_new,
        api.gtk_box_pack_start,
        api.gtk_button_new_with_label,
        api.gtk_toggle_button_new_with_label,
    )
    else {
        return ChromeHandles {
            css_provider,
            ..ChromeHandles::default()
        };
    };

    unsafe {
        let hb = hb_new();
        set_widget_name(api, hb, "zenko-topbar");
        // Disable chunky default Adwaita buttons; use minimal themed controls below.
        hb_close(hb, 0);

        // Left: accent indicator + minimal nav & DevTools buttons
        let left_box = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        let dot_c = WebKitApi::cstring("●");
        let dot = (api.gtk_label_new)(dot_c.as_ptr());
        set_widget_name(api, dot, "zenko-accent-dot");
        box_pack_start(left_box, dot, 0, 0, 2);

        let nav_specs: [(&str, &'static str, &str); 4] = [
            ("‹", "back", "Back"),
            ("›", "forward", "Forward"),
            ("↻", "reload", "Reload"),
            ("</>", "devtools", "Toggle WebKit DevTools"),
        ];
        let sig_clicked = WebKitApi::cstring("clicked");
        for (glyph, act, tip) in nav_specs {
            let lbl = WebKitApi::cstring(glyph);
            let b = btn_new(lbl.as_ptr());
            set_widget_name(api, b, "zenko-nav");
            set_tooltip(api, b, tip);
            let nctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(nctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(left_box, b, 0, 0, 0);
        }
        hb_pack_start(hb, left_box);

        // Center: crisp single-line page title + subtle status
        let center_box = box_new(GTK_ORIENTATION_HORIZONTAL, 4);
        let t_c = WebKitApi::cstring("Zenko Browser");
        let title_label = (api.gtk_label_new)(t_c.as_ptr());
        set_widget_name(api, title_label, "zenko-title");
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(title_label, PANGO_ELLIPSIZE_END);
        }
        let s_c = WebKitApi::cstring("· Zenko Active");
        let status_label = (api.gtk_label_new)(s_c.as_ptr());
        set_widget_name(api, status_label, "zenko-status");
        box_pack_start(center_box, title_label, 0, 0, 0);
        box_pack_start(center_box, status_label, 0, 0, 0);
        if let Some(set_custom) = api.gtk_header_bar_set_custom_title {
            set_custom(hb, center_box);
        }

        // Right: minimal custom Close / Maximize / Minimize + Take Over pill
        let win_box = box_new(GTK_ORIENTATION_HORIZONTAL, 2);

        let min_c = WebKitApi::cstring("—");
        let min_btn = btn_new(min_c.as_ptr());
        set_widget_name(api, min_btn, "zenko-win-min");
        set_tooltip(api, min_btn, "Minimize");
        let min_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            min_btn,
            sig_clicked.as_ptr(),
            on_minimize_clicked as *const c_void,
            Box::into_raw(min_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let max_c = WebKitApi::cstring("□");
        let max_btn = btn_new(max_c.as_ptr());
        set_widget_name(api, max_btn, "zenko-win-max");
        set_tooltip(api, max_btn, "Maximize / Restore");
        let max_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            max_btn,
            sig_clicked.as_ptr(),
            on_maximize_clicked as *const c_void,
            Box::into_raw(max_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let close_c = WebKitApi::cstring("×");
        let close_btn = btn_new(close_c.as_ptr());
        set_widget_name(api, close_btn, "zenko-win-close");
        set_tooltip(api, close_btn, "Close Zenko Browser");
        let close_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            close_btn,
            sig_clicked.as_ptr(),
            on_close_clicked as *const c_void,
            Box::into_raw(close_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let take_c = WebKitApi::cstring("Take Over");
        let takeover_btn = toggle_new(take_c.as_ptr());
        set_widget_name(api, takeover_btn, "zenko-takeover");
        set_tooltip(api, takeover_btn, "Pause agent and take human control");
        let tctx = Box::new(TakeoverCtx {
            api: *api,
            status_label,
            emit_event,
        });
        let sig_toggled = WebKitApi::cstring("toggled");
        (api.g_signal_connect_data)(
            takeover_btn,
            sig_toggled.as_ptr(),
            on_takeover_toggled as *const c_void,
            Box::into_raw(tctx) as *mut c_void,
            ptr::null(),
            0,
        );

        box_pack_start(win_box, takeover_btn, 0, 0, 4);
        box_pack_start(win_box, min_btn, 0, 0, 0);
        box_pack_start(win_box, max_btn, 0, 0, 0);
        box_pack_start(win_box, close_btn, 0, 0, 0);
        hb_pack_end(hb, win_box);
        win_titlebar(window, hb);

        ChromeHandles {
            css_provider,
            title_label,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_css_inherits_zenko_theme_colors_and_sanitizes_input() {
        let mut theme = BrowserThemeColors::default();
        theme.bg = "#101216".into();
        theme.accent = "#ea5829".into();
        let css = build_zenko_gtk_css(&theme);
        assert!(css.contains("headerbar#zenko-topbar"));
        assert!(css.contains("background-color: #101216;"));
        assert!(css.contains("#ea5829"));
        assert!(css.contains("button#zenko-win-close:hover"));
        assert_eq!(make_clean_tab_title("", "https://www.youtube.com/watch?v=1"), "www.youtube.com");
        assert_eq!(make_clean_tab_title("YouTube", "https://www.youtube.com"), "YouTube");
    }
}
