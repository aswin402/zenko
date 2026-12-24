//! Native OS system tray & external browser opener for the Zenko desktop shell.

use crate::constants::{
    MAIN_WINDOW_LABEL, TRAY_ICON_ID, TRAY_ICON_PNG, TRAY_MENU_LAYOUT, TRAY_TOOLTIP, TrayAction,
};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};
use url::Url;

/// Open an external `http://` or `https://` URL in the host OS's default browser.
pub fn open_external_url(url: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }

    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(trimmed).spawn();

    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(trimmed).spawn();

    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", trimmed]).spawn();
}

/// Reveal and focus the main Zenko desktop window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// Toggle visibility of the main Zenko desktop window from tray click.
fn toggle_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let visible = win.is_visible().unwrap_or(false);
        let minimized = win.is_minimized().unwrap_or(false);
        match visible && !minimized {
            true => {
                let _ = win.hide();
            }
            false => show_main_window(app),
        }
    }
}

/// Install the Kitsune system tray icon and declarative context menu.
pub fn setup_tray<R: Runtime>(
    app: &AppHandle<R>,
    workspace_url: Url,
    exiting: Arc<AtomicBool>,
) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    for entry in TRAY_MENU_LAYOUT {
        match entry {
            Some(action) => {
                let item = MenuItem::with_id(app, action.id(), action.label(), true, None::<&str>)?;
                menu.append(&item)?;
            }
            None => {
                let sep = PredefinedMenuItem::separator(app)?;
                menu.append(&sep)?;
            }
        }
    }

    let icon = Image::from_bytes(TRAY_ICON_PNG)?;
    let url_for_menu = workspace_url.to_string();

    TrayIconBuilder::with_id(TRAY_ICON_ID)
        .icon(icon)
        .tooltip(TRAY_TOOLTIP)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app_handle, event| {
            let Some(action) = TrayAction::from_id(event.id().as_ref()) else {
                return;
            };
            match action {
                TrayAction::Show => show_main_window(app_handle),
                TrayAction::Hide => {
                    if let Some(win) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                        let _ = win.hide();
                    }
                }
                TrayAction::Reload => {
                    if let Some(win) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                        let _ = win.eval("window.location.reload()");
                    }
                }
                TrayAction::OpenBrowser => open_external_url(&url_for_menu),
                TrayAction::Quit => {
                    exiting.store(true, Ordering::SeqCst);
                    app_handle.exit(0);
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}
