//! Native OS system tray, grace-period WebView hibernation & external browser opener
//! for the Zenko desktop shell.

use crate::constants::{
    DESKTOP_WINDOW_TITLE, MAIN_WINDOW_LABEL, TRAY_HIBERNATE_IDLE_SECS, TRAY_ICON_ID, TRAY_ICON_PNG,
    TRAY_MENU_LAYOUT, TRAY_TOOLTIP, TrayAction,
};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};
use url::Url;

/// Coordinates grace-period WebView hibernation while minimized to the system tray:
/// after `TRAY_HIBERNATE_IDLE_SECS` hidden, navigates the WebView to `about:blank` and
/// trims SQLite/cache memory so 24/7 background RAM drops from ~350-600 MB to ~50 MB;
/// restoring the window immediately navigates back to the local workspace URL.
#[derive(Clone)]
pub struct TrayHibernateController {
    workspace_url: Url,
    rt: tokio::runtime::Handle,
    hibernated: Arc<AtomicBool>,
    epoch: Arc<AtomicU64>,
    on_compact: Arc<dyn Fn() + Send + Sync>,
}

impl TrayHibernateController {
    pub fn new(
        workspace_url: Url,
        rt: tokio::runtime::Handle,
        on_compact: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            workspace_url,
            rt,
            hibernated: Arc::new(AtomicBool::new(false)),
            epoch: Arc::new(AtomicU64::new(0)),
            on_compact: Arc::new(on_compact),
        }
    }

    pub fn hide_and_schedule_hibernate<R: Runtime>(&self, app: &AppHandle<R>) {
        if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
            let _ = win.hide();
        }
        let ticket = self.epoch.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let epoch = self.epoch.clone();
        let hibernated = self.hibernated.clone();
        let on_compact = self.on_compact.clone();
        let app_handle = app.clone();
        self.rt.spawn(async move {
            tokio::time::sleep(Duration::from_secs(TRAY_HIBERNATE_IDLE_SECS)).await;
            if epoch.load(Ordering::SeqCst) != ticket {
                return;
            }
            if let Some(win) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                let visible = win.is_visible().unwrap_or(false);
                if !visible {
                    hibernated.store(true, Ordering::SeqCst);
                    let _ = win.eval("window.location.replace('about:blank')");
                }
            }
            let compact = on_compact.clone();
            let _ = tokio::task::spawn_blocking(move || compact()).await;
        });
    }

    pub fn show_and_restore<R: Runtime>(&self, app: &AppHandle<R>) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let was_hibernated = self.hibernated.swap(false, Ordering::SeqCst);
        if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
            if was_hibernated {
                let target = self.workspace_url.as_str();
                if let Ok(encoded) = serde_json::to_string(target) {
                    let _ = win.eval(format!("window.location.replace({encoded})"));
                }
            }
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }

    pub fn toggle<R: Runtime>(&self, app: &AppHandle<R>) {
        if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
            let visible = win.is_visible().unwrap_or(false);
            let minimized = win.is_minimized().unwrap_or(false);
            match visible && !minimized {
                true => self.hide_and_schedule_hibernate(app),
                false => self.show_and_restore(app),
            }
        }
    }
}

/// Open an external `http://` or `https://` URL, preferring Zenko's native **Zenko Browser**
/// (`zenko-browser`) when installed and falling back cleanly to the host OS default browser.
pub fn open_external_url(url: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }

    if zenko_runtime::launch_standalone_zenko_browser(
        trimmed,
        None,
        None,
        false,
        Some((
            zenko_core::ZENKO_BROWSER_FULLSCREEN_DEFAULT_WIDTH,
            zenko_core::ZENKO_BROWSER_FULLSCREEN_DEFAULT_HEIGHT,
        )),
    )
    .is_ok()
    {
        return;
    }

    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(trimmed).spawn();

    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(trimmed).spawn();

    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", trimmed]).spawn();
}

/// Holds the native tray `Menu` in Tauri managed state for the entire lifetime of the process so
/// platform menu handles / D-Bus snapshots are never dropped after `setup_tray` returns.
struct TrayMenuGuard<R: Runtime>(#[allow(dead_code)] Menu<R>);

/// Install the Kitsune system tray icon and declarative context menu.
pub fn setup_tray<R: Runtime>(
    app: &AppHandle<R>,
    workspace_url: Url,
    exiting: Arc<AtomicBool>,
    hibernate: TrayHibernateController,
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
    let menu_hibernate = hibernate.clone();
    let click_hibernate = hibernate;

    TrayIconBuilder::with_id(TRAY_ICON_ID)
        .title(DESKTOP_WINDOW_TITLE)
        .icon(icon)
        .tooltip(TRAY_TOOLTIP)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app_handle, event| {
            let Some(action) = TrayAction::from_id(event.id().as_ref()) else {
                return;
            };
            match action {
                TrayAction::Show => menu_hibernate.show_and_restore(app_handle),
                TrayAction::Hide => menu_hibernate.hide_and_schedule_hibernate(app_handle),
                TrayAction::Reload => {
                    menu_hibernate.show_and_restore(app_handle);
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
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                click_hibernate.toggle(tray.app_handle());
            }
        })
        .build(app)?;

    app.manage(TrayMenuGuard(menu));

    Ok(())
}
