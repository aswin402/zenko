//! Minimal theme-matched GTK3 window chrome for Zenko Browser (`zenko-webkit`).
//! Strictly inherits Zenko's active 60/30/10 theme (`bg` / `surface` / `accent`) via `GtkCssProvider`
//! with sleek minimal navigation, live page title, Take-Over pill, DevTools toggle, and custom
//! minimize (`—`), maximize/restore (`□`), and close (`×`) controls.

#![cfg(target_os = "linux")]

use crate::ffi::{
    GDK_INTERP_BILINEAR, GTK_ORIENTATION_HORIZONTAL, GTK_ORIENTATION_VERTICAL,
    GTK_STYLE_PROVIDER_PRIORITY_USER, GtkTreeIter, PANGO_ELLIPSIZE_END, WebKitApi,
};
use libc::{c_int, c_void};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::ptr;
use zenko_core::{
    BrowserThemeColors, ZBROWSER_APP_ID, ZBROWSER_APP_NAME, ZBROWSER_DESKTOP_BINARY,
    ZBROWSER_DESKTOP_CATEGORIES, ZBROWSER_DESKTOP_COMMENT, ZBROWSER_DESKTOP_GENERIC_NAME,
    ZBROWSER_DESKTOP_MIME_TYPES, ZBROWSER_START_PAGE_URI, find_browser_bang,
    find_browser_search_engine,
};
#[cfg(test)]
use zenko_core::ZBROWSER_DEFAULT_SEARCH_ENGINE;

pub const ZENKO_BROWSER_ICON_PNG: &[u8] = include_bytes!("../../../assets/zenko-browser-icon.png");

fn xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        })
}

fn user_local_bin_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join(".local").join("bin"))
}

/// Builds a freedesktop.org `.desktop` entry for standalone desktop Zenko Browser.
pub fn build_standalone_desktop_entry(exec_bin: &Path, icon_path: &Path) -> String {
    let exec_str = exec_bin.display();
    let icon_str = icon_path.display();
    format!(
        "[Desktop Entry]\n\
Version=1.0\n\
Type=Application\n\
Name={ZBROWSER_APP_NAME}\n\
GenericName={ZBROWSER_DESKTOP_GENERIC_NAME}\n\
Comment={ZBROWSER_DESKTOP_COMMENT}\n\
Exec=\"{exec_str}\" %U\n\
Icon={icon_str}\n\
Terminal=false\n\
StartupNotify=true\n\
StartupWMClass={ZBROWSER_APP_ID}\n\
Categories={ZBROWSER_DESKTOP_CATEGORIES}\n\
MimeType={ZBROWSER_DESKTOP_MIME_TYPES}\n\
Actions=new-window;private-window;\n\
\n\
[Desktop Action new-window]\n\
Name=New Window\n\
Exec=\"{exec_str}\" --new-window\n\
\n\
[Desktop Action private-window]\n\
Name=New Private Window\n\
Exec=\"{exec_str}\" --private\n"
    )
}

/// Writes the embedded Zenko Browser icon & `.desktop` entry into the user's XDG data dir
/// (`~/.local/share/{icons/hicolor/256x256/apps,applications}/`) so Wayland compositors
/// (KDE/GNOME/Hyprland) and X11 docks display the Zenko Fox-Z app icon automatically.
/// Non-destructive: preserves an already-installed visible standalone `.desktop` entry.
pub fn install_xdg_app_icon_and_desktop() {
    let Some(xdg_data) = xdg_data_home() else {
        return;
    };
    let icon_dir = xdg_data.join("icons").join("hicolor").join("256x256").join("apps");
    let icon_path = icon_dir.join(format!("{ZBROWSER_APP_ID}.png"));
    let needs_icon = std::fs::metadata(&icon_path)
        .map(|m| m.len() != ZENKO_BROWSER_ICON_PNG.len() as u64)
        .unwrap_or(true);
    if needs_icon && std::fs::create_dir_all(&icon_dir).is_ok() {
        let _ = std::fs::write(&icon_path, ZENKO_BROWSER_ICON_PNG);
    }

    let apps_dir = xdg_data.join("applications");
    let desktop_path = apps_dir.join(format!("{ZBROWSER_APP_ID}.desktop"));
    // Never downgrade a full launcher-visible standalone desktop installation back to NoDisplay.
    if let Ok(existing) = std::fs::read_to_string(&desktop_path)
        && existing.contains("Exec=")
        && !existing.contains("NoDisplay=true")
    {
        return;
    }
    let desktop_body = format!(
        "[Desktop Entry]\nType=Application\nName={ZBROWSER_APP_NAME}\nIcon={icon_path}\nStartupWMClass={ZBROWSER_APP_ID}\nCategories={ZBROWSER_DESKTOP_CATEGORIES}\nNoDisplay=true\n",
        icon_path = icon_path.display()
    );
    let needs_desktop = std::fs::read_to_string(&desktop_path)
        .map(|cur| cur != desktop_body)
        .unwrap_or(true);
    if needs_desktop && std::fs::create_dir_all(&apps_dir).is_ok() {
        let _ = std::fs::write(&desktop_path, desktop_body);
    }
}

/// Installs `zenko-browser` as a first-class standalone desktop browser for the current user:
/// copies/links the binary to `~/.local/bin/zenko-browser`, installs the 256×256 hicolor icon,
/// registers `~/.local/share/applications/zenko-browser.desktop` with `http`/`https` MIME types,
/// and optionally sets Zenko Browser as the system default browser (`--set-default`).
pub fn install_standalone_desktop_app(
    source_bin: &Path,
    set_default: bool,
) -> Result<Value, String> {
    let xdg_data = xdg_data_home()
        .ok_or_else(|| "cannot resolve XDG_DATA_HOME / HOME for desktop install".to_string())?;
    let bin_dir = user_local_bin_dir()
        .ok_or_else(|| "cannot resolve ~/.local/bin for binary install".to_string())?;
    std::fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("failed to create {}: {e}", bin_dir.display()))?;

    let installed_bin = bin_dir.join(ZBROWSER_DESKTOP_BINARY);
    let src_canon = std::fs::canonicalize(source_bin).unwrap_or_else(|_| source_bin.to_path_buf());
    let dst_canon = std::fs::canonicalize(&installed_bin).ok();
    if dst_canon.as_ref() != Some(&src_canon) {
        let tmp_bin = bin_dir.join(format!(".{ZBROWSER_DESKTOP_BINARY}.tmp.{}", std::process::id()));
        std::fs::copy(&src_canon, &tmp_bin)
            .map_err(|e| format!("failed to copy {}: {e}", src_canon.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp_bin, std::fs::Permissions::from_mode(0o755));
        }
        std::fs::rename(&tmp_bin, &installed_bin)
            .map_err(|e| format!("failed to install {}: {e}", installed_bin.display()))?;
    }

    let icon_dir = xdg_data.join("icons").join("hicolor").join("256x256").join("apps");
    std::fs::create_dir_all(&icon_dir)
        .map_err(|e| format!("failed to create {}: {e}", icon_dir.display()))?;
    let icon_path = icon_dir.join(format!("{ZBROWSER_APP_ID}.png"));
    std::fs::write(&icon_path, ZENKO_BROWSER_ICON_PNG)
        .map_err(|e| format!("failed to write {}: {e}", icon_path.display()))?;

    let apps_dir = xdg_data.join("applications");
    std::fs::create_dir_all(&apps_dir)
        .map_err(|e| format!("failed to create {}: {e}", apps_dir.display()))?;
    let desktop_path = apps_dir.join(format!("{ZBROWSER_APP_ID}.desktop"));
    let desktop_body = build_standalone_desktop_entry(&installed_bin, &icon_path);
    std::fs::write(&desktop_path, desktop_body)
        .map_err(|e| format!("failed to write {}: {e}", desktop_path.display()))?;

    // Best-effort refresh of XDG desktop & icon caches (ignore if tools absent).
    let _ = std::process::Command::new("update-desktop-database")
        .arg(&apps_dir)
        .output();
    let _ = std::process::Command::new("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(xdg_data.join("icons").join("hicolor"))
        .output();

    let default_set = if set_default {
        let desktop_id = format!("{ZBROWSER_APP_ID}.desktop");
        std::process::Command::new("xdg-settings")
            .args(["set", "default-web-browser", &desktop_id])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        false
    };

    Ok(json!({
        "ok": true,
        "binary_path": installed_bin.display().to_string(),
        "desktop_file": desktop_path.display().to_string(),
        "icon_path": icon_path.display().to_string(),
        "set_default_requested": set_default,
        "set_default_applied": default_set,
    }))
}

/// Removes the user's standalone desktop installation (`zenko-browser` binary, icon, `.desktop`)
/// without deleting any bookmarks, history, cookies, or SecretVault credentials.
pub fn uninstall_standalone_desktop_app() -> Result<Value, String> {
    let mut removed = Vec::new();
    if let Some(bin_dir) = user_local_bin_dir() {
        let bin_path = bin_dir.join(ZBROWSER_DESKTOP_BINARY);
        if bin_path.exists() && std::fs::remove_file(&bin_path).is_ok() {
            removed.push(bin_path.display().to_string());
        }
    }
    if let Some(xdg_data) = xdg_data_home() {
        let apps_dir = xdg_data.join("applications");
        let desktop_path = apps_dir.join(format!("{ZBROWSER_APP_ID}.desktop"));
        if desktop_path.exists() && std::fs::remove_file(&desktop_path).is_ok() {
            removed.push(desktop_path.display().to_string());
        }
        let icon_path = xdg_data
            .join("icons")
            .join("hicolor")
            .join("256x256")
            .join("apps")
            .join(format!("{ZBROWSER_APP_ID}.png"));
        if icon_path.exists() && std::fs::remove_file(&icon_path).is_ok() {
            removed.push(icon_path.display().to_string());
        }
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .output();
    }
    Ok(json!({
        "ok": true,
        "removed": removed,
    }))
}

/// Decodes the embedded PNG into a newly-referenced `GdkPixbuf*` (caller must `g_object_unref`).
fn decode_embedded_icon_pixbuf(api: &WebKitApi) -> *mut c_void {
    let (Some(new_fn), Some(write_fn), Some(close_fn), Some(get_fn)) = (
        api.gdk_pixbuf_loader_new,
        api.gdk_pixbuf_loader_write,
        api.gdk_pixbuf_loader_close,
        api.gdk_pixbuf_loader_get_pixbuf,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let loader = new_fn();
        if loader.is_null() {
            return ptr::null_mut();
        }
        let mut err: *mut crate::ffi::GError = ptr::null_mut();
        let wrote = write_fn(
            loader,
            ZENKO_BROWSER_ICON_PNG.as_ptr(),
            ZENKO_BROWSER_ICON_PNG.len(),
            &mut err,
        );
        if !err.is_null() {
            let _ = api.take_gerror(err);
            err = ptr::null_mut();
        }
        let closed = close_fn(loader, &mut err);
        if !err.is_null() {
            let _ = api.take_gerror(err);
        }
        let mut out = ptr::null_mut();
        if wrote != 0 && closed != 0 {
            let pb = get_fn(loader);
            if !pb.is_null() {
                if let Some(ref_fn) = api.g_object_ref {
                    let _ = ref_fn(pb);
                }
                out = pb;
            }
        }
        (api.g_object_unref)(loader);
        out
    }
}

/// Applies the embedded Zenko Fox-Z icon to the GTK window & default icon list, returning
/// an optional crisp 18x18 `GtkImage*` widget for the minimal top bar.
fn apply_window_app_icon(api: &WebKitApi, window: *mut c_void) -> *mut c_void {
    if let Some(set_name) = api.gtk_window_set_icon_name {
        let c = WebKitApi::cstring(ZBROWSER_APP_ID);
        unsafe { set_name(window, c.as_ptr()) };
    }
    let pixbuf = decode_embedded_icon_pixbuf(api);
    if pixbuf.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        if let Some(set_def) = api.gtk_window_set_default_icon {
            set_def(pixbuf);
        }
        if let Some(set_win) = api.gtk_window_set_icon {
            set_win(window, pixbuf);
        }
        let topbar_img = match (api.gdk_pixbuf_scale_simple, api.gtk_image_new_from_pixbuf) {
            (Some(scale_fn), Some(img_fn)) => {
                let small = scale_fn(pixbuf, 18, 18, GDK_INTERP_BILINEAR);
                if !small.is_null() {
                    let widget = img_fn(small);
                    (api.g_object_unref)(small);
                    widget
                } else {
                    ptr::null_mut()
                }
            }
            _ => ptr::null_mut(),
        };
        (api.g_object_unref)(pixbuf);
        topbar_img
    }
}

pub struct ChromeHandles {
    pub css_provider: *mut c_void,
    pub window: *mut c_void,
    pub content_box: *mut c_void,
    pub title_label: *mut c_void,
    pub url_entry: *mut c_void,
    pub url_completion_store: *mut c_void,
    pub bookmark_btn: *mut c_void,
    pub download_pill: *mut c_void,
    pub find_bar: *mut c_void,
    pub find_entry: *mut c_void,
    pub vault_bar: *mut c_void,
    pub vault_label: *mut c_void,
}

impl Default for ChromeHandles {
    fn default() -> Self {
        Self {
            css_provider: ptr::null_mut(),
            window: ptr::null_mut(),
            content_box: ptr::null_mut(),
            title_label: ptr::null_mut(),
            url_entry: ptr::null_mut(),
            url_completion_store: ptr::null_mut(),
            bookmark_btn: ptr::null_mut(),
            download_pill: ptr::null_mut(),
            find_bar: ptr::null_mut(),
            find_entry: ptr::null_mut(),
            vault_bar: ptr::null_mut(),
            vault_label: ptr::null_mut(),
        }
    }
}

/// Normalizes human-typed address bar input using the default free search engine.
#[cfg(test)]
pub fn normalize_human_url_input(raw: &str) -> Option<String> {
    normalize_human_url_input_with_engine(raw, ZBROWSER_DEFAULT_SEARCH_ENGINE)
}

fn percent_encode_query(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len() + 16);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*b as char);
            }
            b' ' => encoded.push('+'),
            other => {
                encoded.push_str(&format!("%{other:02X}"));
            }
        }
    }
    encoded
}

/// Helium-inspired zero-regex `!bang` parser supporting leading (`!yt lo-fi`), trailing
/// (`lo-fi !yt`), and bare (`!gh` -> `https://github.com/`) quick-jump shortcuts.
fn resolve_bang_shortcut(trimmed: &str) -> Option<String> {
    if !trimmed.contains('!') {
        return None;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    if let Some(first) = parts.first().copied().filter(|s| s.starts_with('!') && s.len() > 1)
        && let Some(bang) = find_browser_bang(first)
    {
        let rest = parts[1..].join(" ");
        return Some(match rest.is_empty() {
            true => bang.home_url.to_string(),
            false => bang.query_template.replace("{query}", &percent_encode_query(&rest)),
        });
    }
    if parts.len() >= 2
        && let Some(last) = parts.last().copied().filter(|s| s.starts_with('!') && s.len() > 1)
        && let Some(bang) = find_browser_bang(last)
    {
        let rest = parts[..parts.len() - 1].join(" ");
        return Some(match rest.is_empty() {
            true => bang.home_url.to_string(),
            false => bang.query_template.replace("{query}", &percent_encode_query(&rest)),
        });
    }
    None
}

/// Normalizes human-typed address bar input into a navigable URL (zero regex).
/// Accepts full URLs, `about:` pages, `localhost:PORT`, IP/domain shortcuts, Helium-style `!bang`
/// quick-jumps (`!yt`, `!gh`, `!w`, `!rs`, etc.), or search queries routed to the configured
/// free search engine (`duckduckgo`, `brave`, `startpage`, etc.).
pub fn normalize_human_url_input_with_engine(raw: &str, search_engine_id: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(bang_url) = resolve_bang_shortcut(trimmed) {
        return Some(bang_url);
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == ZBROWSER_START_PAGE_URI || lower == "about:home" {
        return Some(ZBROWSER_START_PAGE_URI.to_string());
    }
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("about:")
    {
        return Some(trimmed.to_string());
    }
    let has_ws = trimmed.chars().any(char::is_whitespace);
    if !has_ws {
        let host_part = trimmed.split(['/', '?', '#']).next().unwrap_or("");
        let is_local = host_part.eq_ignore_ascii_case("localhost")
            || host_part.to_ascii_lowercase().starts_with("localhost:")
            || host_part.starts_with("127.")
            || host_part.starts_with("[::1]");
        if is_local {
            return Some(format!("http://{trimmed}"));
        }
        if let Some((left, right)) = host_part.rsplit_once('.')
            && !left.is_empty()
            && right.len() >= 2
            && right.chars().all(|c| c.is_ascii_alphanumeric() || c == ':')
        {
            return Some(format!("https://{trimmed}"));
        }
    }
    let encoded = percent_encode_query(trimmed);
    let eng = find_browser_search_engine(search_engine_id);
    Some(eng.query_template.replace("{query}", &encoded))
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
entry#zenko-url-bar {{
    min-height: {btn_min_h};
    min-width: 240px;
    padding: 0 10px;
    margin: 0 4px;
    border-radius: 7px;
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    box-shadow: none;
    caret-color: {accent};
    font-size: 11.5px;
}}
entry#zenko-url-bar:focus {{
    border-color: {accent};
    box-shadow: none;
}}
entry#zenko-url-bar selection {{
    background-color: {accent};
    color: {bg};
}}
entry#zenko-url-bar progress {{
    background-color: transparent;
    border-bottom: 2px solid {accent};
    border-radius: 0;
    margin: 0 -8px -1px -8px;
}}
headerbar#zenko-topbar button#zenko-bookmark-active {{
    color: {accent};
}}
headerbar#zenko-topbar button#zenko-download-pill {{
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    border-radius: 999px;
    padding: 2px 9px;
    min-height: 20px;
    font-size: 10.5px;
    margin-right: 4px;
}}
headerbar#zenko-topbar button#zenko-download-pill:hover {{
    border-color: {accent};
    color: {accent};
}}
box#zenko-findbar {{
    background-color: {bg};
    border-bottom: 1px solid {border};
    padding: 4px 10px;
}}
entry#zenko-find-entry {{
    min-height: 24px;
    padding: 0 8px;
    border-radius: 6px;
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    caret-color: {accent};
    font-size: 11.5px;
}}
entry#zenko-find-entry:focus {{
    border-color: {accent};
}}
box#zenko-findbar button#zenko-find-btn {{
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: none;
    border-radius: 5px;
    padding: 2px 7px;
    min-height: 22px;
    min-width: 24px;
}}
box#zenko-findbar button#zenko-find-btn:hover {{
    background-color: {surface};
    color: {text};
}}
box#zenko-vaultbar {{
    background-color: {surface};
    border-bottom: 1px solid {border};
    padding: 5px 12px;
}}
label#zenko-vault-label {{
    color: {text};
    font-size: 11.5px;
}}
box#zenko-vaultbar button#zenko-vault-save {{
    background-color: {accent};
    background-image: none;
    color: #ffffff;
    border: none;
    border-radius: 6px;
    padding: 3px 11px;
    min-height: 22px;
    font-size: 11px;
    font-weight: 600;
}}
box#zenko-vaultbar button#zenko-vault-muted {{
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid {border};
    border-radius: 6px;
    padding: 3px 9px;
    min-height: 22px;
    font-size: 11px;
}}
box#zenko-vaultbar button#zenko-vault-muted:hover {{
    color: {text};
    border-color: {accent};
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
    let clean = make_clean_tab_title(title, url);
    if !handles.window.is_null() {
        let win_title = match clean.as_str() {
            "New Tab" => ZBROWSER_APP_NAME.to_string(),
            other => format!("{other} — {ZBROWSER_APP_NAME}"),
        };
        let c = WebKitApi::cstring(&win_title);
        unsafe { (api.gtk_window_set_title)(handles.window, c.as_ptr()) };
    }
    if !handles.url_entry.is_null()
        && let Some(set_txt) = api.gtk_entry_set_text
    {
        let focused = api
            .gtk_widget_has_focus
            .map(|f| unsafe { f(handles.url_entry) != 0 })
            .unwrap_or(false);
        if !focused {
            let display = match url.trim() {
                "" | "about:blank" | "about:home" | ZBROWSER_START_PAGE_URI => "",
                other => other,
            };
            let c = WebKitApi::cstring(display);
            unsafe { set_txt(handles.url_entry, c.as_ptr()) };
        }
    }
    if !handles.title_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let display = match clean.as_str() {
            "New Tab" => ZBROWSER_APP_NAME.to_string(),
            other => other.to_string(),
        };
        let c = WebKitApi::cstring(&display);
        unsafe { set_txt(handles.title_label, c.as_ptr()) };
    }
}

pub fn update_header_progress(api: &WebKitApi, handles: &ChromeHandles, progress: f64) {
    if !handles.url_entry.is_null()
        && let Some(set_prog) = api.gtk_entry_set_progress_fraction
    {
        let clamped = match progress {
            p if !p.is_finite() || p <= 0.01 || p >= 0.99 => 0.0,
            p => p.clamp(0.02, 0.98),
        };
        unsafe { set_prog(handles.url_entry, clamped) };
    }
}

pub fn focus_url_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.url_entry.is_null() {
        return;
    }
    if let Some(grab) = api.gtk_widget_grab_focus {
        unsafe { grab(handles.url_entry) };
    }
    if let Some(sel) = api.gtk_editable_select_region {
        unsafe { sel(handles.url_entry, 0, -1) };
    }
}

pub fn update_bookmark_star(api: &WebKitApi, handles: &ChromeHandles, bookmarked: bool) {
    if handles.bookmark_btn.is_null() {
        return;
    }
    if let Some(set_lbl) = api.gtk_button_set_label {
        let glyph = match bookmarked {
            true => "★",
            false => "☆",
        };
        let c = WebKitApi::cstring(glyph);
        unsafe { set_lbl(handles.bookmark_btn, c.as_ptr()) };
    }
    set_widget_name(
        api,
        handles.bookmark_btn,
        match bookmarked {
            true => "zenko-bookmark-active",
            false => "zenko-nav",
        },
    );
}

pub fn refresh_url_autocomplete(api: &WebKitApi, handles: &ChromeHandles, items: &[String]) {
    if handles.url_completion_store.is_null() {
        return;
    }
    let (Some(clear_fn), Some(append_fn), Some(set_fn)) = (
        api.gtk_list_store_clear,
        api.gtk_list_store_append,
        api.gtk_list_store_set,
    ) else {
        return;
    };
    unsafe {
        clear_fn(handles.url_completion_store);
        for item in items {
            let mut iter = GtkTreeIter::default();
            append_fn(handles.url_completion_store, &mut iter);
            let c = WebKitApi::cstring(item);
            set_fn(
                handles.url_completion_store,
                &mut iter,
                0 as c_int,
                c.as_ptr(),
                -1 as c_int,
            );
        }
    }
}

pub fn is_find_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    if handles.find_bar.is_null() {
        return false;
    }
    api.gtk_widget_get_visible
        .map(|f| unsafe { f(handles.find_bar) != 0 })
        .unwrap_or(false)
}

pub fn show_find_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.find_bar.is_null() {
        return;
    }
    unsafe { (api.gtk_widget_show)(handles.find_bar) };
    if !handles.find_entry.is_null() {
        if let Some(grab) = api.gtk_widget_grab_focus {
            unsafe { grab(handles.find_entry) };
        }
        if let Some(sel) = api.gtk_editable_select_region {
            unsafe { sel(handles.find_entry, 0, -1) };
        }
    }
}

pub fn hide_find_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.find_bar.is_null() {
        return;
    }
    if let Some(hide_fn) = api.gtk_widget_hide {
        unsafe { hide_fn(handles.find_bar) };
    }
}

pub fn update_download_pill(api: &WebKitApi, handles: &ChromeHandles, label: Option<&str>) {
    if handles.download_pill.is_null() {
        return;
    }
    match label {
        Some(text) if !text.trim().is_empty() => {
            if let Some(set_lbl) = api.gtk_button_set_label {
                let c = WebKitApi::cstring(text);
                unsafe { set_lbl(handles.download_pill, c.as_ptr()) };
            }
            unsafe { (api.gtk_widget_show)(handles.download_pill) };
        }
        _ => {
            if let Some(hide_fn) = api.gtk_widget_hide {
                unsafe { hide_fn(handles.download_pill) };
            }
        }
    }
}

pub fn is_vault_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    if handles.vault_bar.is_null() {
        return false;
    }
    api.gtk_widget_get_visible
        .map(|f| unsafe { f(handles.vault_bar) != 0 })
        .unwrap_or(false)
}

pub fn show_vault_prompt(api: &WebKitApi, handles: &ChromeHandles, domain: &str, username: &str) {
    if handles.vault_bar.is_null() {
        return;
    }
    if !handles.vault_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let msg = format!("Save login for {domain} ({username}) in Zenko AES-256 Vault?");
        let c = WebKitApi::cstring(&msg);
        unsafe { set_txt(handles.vault_label, c.as_ptr()) };
    }
    unsafe { (api.gtk_widget_show)(handles.vault_bar) };
}

pub fn hide_vault_prompt(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.vault_bar.is_null() {
        return;
    }
    if let Some(hide_fn) = api.gtk_widget_hide {
        unsafe { hide_fn(handles.vault_bar) };
    }
}

pub struct FindQueryCtx {
    pub api: WebKitApi,
    pub on_query: fn(&str),
}

extern "C" fn on_find_entry_changed(entry: *mut c_void, user_data: *mut c_void) {
    if entry.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const FindQueryCtx) };
    let Some(get_txt) = ctx.api.gtk_entry_get_text else {
        return;
    };
    let ptr = unsafe { get_txt(entry) };
    let raw = match ptr.is_null() {
        true => String::new(),
        false => unsafe { std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned() },
    };
    (ctx.on_query)(&raw);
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

pub struct UrlSubmitCtx {
    pub api: WebKitApi,
    pub on_url: fn(&str),
}

extern "C" fn on_url_entry_activate(entry: *mut c_void, user_data: *mut c_void) {
    if entry.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const UrlSubmitCtx) };
    let Some(get_txt) = ctx.api.gtk_entry_get_text else {
        return;
    };
    let raw = unsafe { WebKitApi::cstr_to_string(get_txt(entry)) };
    (ctx.on_url)(&raw);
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
    on_url_submit: fn(&str),
    on_find_change: fn(&str),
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
            window,
            ..ChromeHandles::default()
        };
    };

    unsafe {
        let app_icon_img = apply_window_app_icon(api, window);
        let hb = hb_new();
        set_widget_name(api, hb, "zenko-topbar");
        // Disable chunky default Adwaita buttons; use minimal themed controls below.
        hb_close(hb, 0);

        // Left: Zenko Fox-Z app icon + minimal nav, new tab & DevTools buttons
        let left_box = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        if !app_icon_img.is_null() {
            set_widget_name(api, app_icon_img, "zenko-app-icon");
            set_tooltip(api, app_icon_img, ZBROWSER_APP_NAME);
            box_pack_start(left_box, app_icon_img, 0, 0, 3);
        } else {
            let dot_c = WebKitApi::cstring("●");
            let dot = (api.gtk_label_new)(dot_c.as_ptr());
            set_widget_name(api, dot, "zenko-accent-dot");
            box_pack_start(left_box, dot, 0, 0, 2);
        }

        let nav_specs: [(&str, &'static str, &str); 6] = [
            ("‹", "back", "Back (Alt+Left)"),
            ("›", "forward", "Forward (Alt+Right)"),
            ("↻", "reload", "Reload (Ctrl+R)"),
            ("+", "new_tab", "New Tab (Ctrl+T)"),
            ("☆", "bookmark", "Bookmark this page (Ctrl+D)"),
            ("</>", "devtools", "Toggle WebKit DevTools (F12)"),
        ];
        let sig_clicked = WebKitApi::cstring("clicked");
        let mut bookmark_btn = ptr::null_mut();
        for (glyph, act, tip) in nav_specs {
            let lbl = WebKitApi::cstring(glyph);
            let b = btn_new(lbl.as_ptr());
            set_widget_name(api, b, "zenko-nav");
            set_tooltip(api, b, tip);
            if act == "bookmark" {
                bookmark_btn = b;
            }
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

        // Center: editable themed URL bar (with live load progress) + subtle status pill
        let center_box = box_new(GTK_ORIENTATION_HORIZONTAL, 4);
        if let Some(set_hexp) = api.gtk_widget_set_hexpand {
            set_hexp(center_box, 1);
        }
        let mut title_label = ptr::null_mut();
        let mut url_entry = ptr::null_mut();
        let mut url_completion_store = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let entry = entry_new();
            set_widget_name(api, entry, "zenko-url-bar");
            set_tooltip(api, entry, "Enter URL, search, or !bang (!yt, !gh, !w, !rs) — Ctrl+L");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Search, URL, or !bang (!yt, !gh, !rs) — Ctrl+L");
                set_ph(entry, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(entry, 42);
            }
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(entry, 1);
            }
            // Attach native GTK3 frecency autocomplete (`GtkEntryCompletion` + `GtkListStore`).
            if let (
                Some(type_from_name),
                Some(store_newv),
                Some(comp_new),
                Some(comp_set_model),
                Some(comp_set_col),
                Some(entry_set_comp),
            ) = (
                api.g_type_from_name,
                api.gtk_list_store_newv,
                api.gtk_entry_completion_new,
                api.gtk_entry_completion_set_model,
                api.gtk_entry_completion_set_text_column,
                api.gtk_entry_set_completion,
            ) {
                let gstr_c = WebKitApi::cstring("gchararray");
                let mut gtype = type_from_name(gstr_c.as_ptr());
                if gtype != 0 {
                    let store = store_newv(1, &mut gtype);
                    let comp = comp_new();
                    if !store.is_null() && !comp.is_null() {
                        comp_set_model(comp, store);
                        comp_set_col(comp, 0);
                        if let Some(min_k) = api.gtk_entry_completion_set_minimum_key_length {
                            min_k(comp, 1);
                        }
                        if let Some(inl) = api.gtk_entry_completion_set_inline_completion {
                            inl(comp, 0);
                        }
                        if let Some(pop) = api.gtk_entry_completion_set_popup_completion {
                            pop(comp, 1);
                        }
                        entry_set_comp(entry, comp);
                        url_completion_store = store;
                    }
                }
            }
            let sig_act = WebKitApi::cstring("activate");
            let uctx = Box::new(UrlSubmitCtx {
                api: *api,
                on_url: on_url_submit,
            });
            (api.g_signal_connect_data)(
                entry,
                sig_act.as_ptr(),
                on_url_entry_activate as *const c_void,
                Box::into_raw(uctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(center_box, entry, 1, 1, 0);
            url_entry = entry;
        } else {
            let t_c = WebKitApi::cstring("Zenko Browser");
            let lbl = (api.gtk_label_new)(t_c.as_ptr());
            set_widget_name(api, lbl, "zenko-title");
            if let Some(ell) = api.gtk_label_set_ellipsize {
                ell(lbl, PANGO_ELLIPSIZE_END);
            }
            box_pack_start(center_box, lbl, 0, 0, 0);
            title_label = lbl;
        }
        let s_c = WebKitApi::cstring("· Zenko Active");
        let status_label = (api.gtk_label_new)(s_c.as_ptr());
        set_widget_name(api, status_label, "zenko-status");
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

        let dl_c = WebKitApi::cstring("↓");
        let download_pill = btn_new(dl_c.as_ptr());
        set_widget_name(api, download_pill, "zenko-download-pill");
        set_tooltip(api, download_pill, "Active download in hub:artifacts/downloads (click to dismiss)");
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(download_pill, 1);
        }
        let dl_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "download_dismiss",
        });
        (api.g_signal_connect_data)(
            download_pill,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(dl_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        box_pack_start(win_box, download_pill, 0, 0, 2);
        box_pack_start(win_box, takeover_btn, 0, 0, 4);
        box_pack_start(win_box, min_btn, 0, 0, 0);
        box_pack_start(win_box, max_btn, 0, 0, 0);
        box_pack_start(win_box, close_btn, 0, 0, 0);
        hb_pack_end(hb, win_box);
        win_titlebar(window, hb);

        // Vertical root container inside GUI window: [hidden Ctrl+F Find Bar, GtkNotebook]
        let content_box = box_new(GTK_ORIENTATION_VERTICAL, 0);
        let mut find_bar = ptr::null_mut();
        let mut find_entry = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let fbar = box_new(GTK_ORIENTATION_HORIZONTAL, 4);
            set_widget_name(api, fbar, "zenko-findbar");
            let fentry = entry_new();
            set_widget_name(api, fentry, "zenko-find-entry");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Find in page (Enter = next, Esc = close)");
                set_ph(fentry, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(fentry, 28);
            }
            let sig_changed = WebKitApi::cstring("changed");
            let fctx = Box::new(FindQueryCtx {
                api: *api,
                on_query: on_find_change,
            });
            (api.g_signal_connect_data)(
                fentry,
                sig_changed.as_ptr(),
                on_find_entry_changed as *const c_void,
                Box::into_raw(fctx) as *mut c_void,
                ptr::null(),
                0,
            );
            let sig_act = WebKitApi::cstring("activate");
            let next_act_ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: "find_next",
            });
            (api.g_signal_connect_data)(
                fentry,
                sig_act.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(next_act_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(fbar, fentry, 0, 0, 2);

            for (glyph, act, tip) in [
                ("‹", "find_prev", "Previous match"),
                ("›", "find_next", "Next match"),
                ("×", "find_close", "Close find bar (Esc)"),
            ] {
                let l = WebKitApi::cstring(glyph);
                let b = btn_new(l.as_ptr());
                set_widget_name(api, b, "zenko-find-btn");
                set_tooltip(api, b, tip);
                let bctx = Box::new(NavActionCtx {
                    on_action: on_nav_action,
                    action: act,
                });
                (api.g_signal_connect_data)(
                    b,
                    sig_clicked.as_ptr(),
                    on_nav_clicked as *const c_void,
                    Box::into_raw(bctx) as *mut c_void,
                    ptr::null(),
                    0,
                );
                box_pack_start(fbar, b, 0, 0, 0);
            }
            (api.gtk_widget_show_all)(fbar);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(fbar);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(fbar, 1);
            }
            box_pack_start(content_box, fbar, 0, 0, 0);
            find_bar = fbar;
            find_entry = fentry;
        }

        // Hidden-by-default 60/30/10 "Save Login in Zenko Vault?" prompt bar
        let vbar = box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        set_widget_name(api, vbar, "zenko-vaultbar");
        let vlbl_c = WebKitApi::cstring("Save login in Zenko Vault?");
        let vault_label = (api.gtk_label_new)(vlbl_c.as_ptr());
        set_widget_name(api, vault_label, "zenko-vault-label");
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(vault_label, PANGO_ELLIPSIZE_END);
        }
        box_pack_start(vbar, vault_label, 1, 1, 2);

        for (lbl_txt, wname, act, tip) in [
            ("Save", "zenko-vault-save", "vault_save", "Encrypt & save login in Zenko Vault"),
            ("Never", "zenko-vault-muted", "vault_never", "Never prompt for this domain"),
            ("×", "zenko-vault-muted", "vault_dismiss", "Dismiss"),
        ] {
            let l = WebKitApi::cstring(lbl_txt);
            let b = btn_new(l.as_ptr());
            set_widget_name(api, b, wname);
            set_tooltip(api, b, tip);
            let vctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(vctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(vbar, b, 0, 0, 0);
        }
        (api.gtk_widget_show_all)(vbar);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(vbar);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(vbar, 1);
        }
        box_pack_start(content_box, vbar, 0, 0, 0);

        (api.gtk_container_add)(window, content_box);

        ChromeHandles {
            css_provider,
            window,
            content_box,
            title_label,
            url_entry,
            url_completion_store,
            bookmark_btn,
            download_pill,
            find_bar,
            find_entry,
            vault_bar: vbar,
            vault_label,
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
        assert!(css.contains("entry#zenko-url-bar"));
        assert!(css.contains("background-color: #101216;"));
        assert!(css.contains("#ea5829"));
        assert!(css.contains("button#zenko-win-close:hover"));
        assert_eq!(make_clean_tab_title("", "https://www.youtube.com/watch?v=1"), "www.youtube.com");
        assert_eq!(make_clean_tab_title("YouTube", "https://www.youtube.com"), "YouTube");
        assert_eq!(
            normalize_human_url_input("github.com/aswin402/zenko").as_deref(),
            Some("https://github.com/aswin402/zenko")
        );
        assert_eq!(
            normalize_human_url_input("localhost:3000/chat").as_deref(),
            Some("http://localhost:3000/chat")
        );
        assert_eq!(
            normalize_human_url_input("rust async runtime").as_deref(),
            Some("https://duckduckgo.com/?q=rust+async+runtime")
        );
        assert_eq!(
            normalize_human_url_input_with_engine("rust async", "brave").as_deref(),
            Some("https://search.brave.com/search?q=rust+async")
        );
        assert_eq!(
            normalize_human_url_input_with_engine("rust async", "startpage").as_deref(),
            Some("https://www.startpage.com/sp/search?query=rust+async")
        );
        assert_eq!(
            normalize_human_url_input("!yt lo-fi beats").as_deref(),
            Some("https://www.youtube.com/results?search_query=lo-fi+beats")
        );
        assert_eq!(
            normalize_human_url_input("zenko !gh").as_deref(),
            Some("https://github.com/search?q=zenko")
        );
        assert_eq!(
            normalize_human_url_input("!rs").as_deref(),
            Some("https://doc.rust-lang.org/std/")
        );
        assert!(normalize_human_url_input("   ").is_none());

        let desktop = build_standalone_desktop_entry(
            Path::new("/home/user/.local/bin/zenko-browser"),
            Path::new("/home/user/.local/share/icons/hicolor/256x256/apps/zenko-browser.png"),
        );
        assert!(desktop.contains("Name=Zenko Browser"));
        assert!(desktop.contains("Exec=\"/home/user/.local/bin/zenko-browser\" %U"));
        assert!(desktop.contains("x-scheme-handler/https;"));
        assert!(desktop.contains("[Desktop Action private-window]"));
        assert!(!desktop.contains("NoDisplay=true"));
    }
}
