//! Centralized constants and declarative menu metadata for the Zenko Tauri v2 desktop shell.

/// Window title shown in the native OS titlebar and taskbar.
pub const DESKTOP_WINDOW_TITLE: &str = "Zenko";
/// Canonical Tauri window identifier (referenced by `capabilities/default.json`).
pub const MAIN_WINDOW_LABEL: &str = "main";
/// Canonical Tauri system tray identifier.
pub const TRAY_ICON_ID: &str = "zenko-tray";
/// Tooltip shown when hovering the Kitsune system tray emblem.
pub const TRAY_TOOLTIP: &str = "Zenko — Local AI Agent Workspace";

/// Default desktop window dimensions (logical pixels).
pub const DEFAULT_WINDOW_WIDTH: f64 = 1440.0;
pub const DEFAULT_WINDOW_HEIGHT: f64 = 920.0;
pub const MIN_WINDOW_WIDTH: f64 = 960.0;
pub const MIN_WINDOW_HEIGHT: f64 = 640.0;

/// Transparent RGBA surface `(0, 0, 0, 0)` so CSS rounded outer window corners composite cleanly
/// against the desktop wallpaper without square corner bleed.
pub const WINDOW_BG_RGBA: (u8, u8, u8, u8) = (0, 0, 0, 0);

/// Fast TCP loopback probe timeout before attempting HTTP health check on an existing daemon.
pub const DAEMON_TCP_PROBE_TIMEOUT_MS: u64 = 25;
/// Fast loopback HTTP health probe timeout when detecting an already-running `zenko web` daemon.
pub const DAEMON_HEALTH_PROBE_TIMEOUT_MS: u64 = 300;
/// Bounded worker threads for the embedded async runtime inside the desktop process (matches CLI).
pub const DESKTOP_TOKIO_MAX_WORKERS: usize = 2;
/// Idle grace period after hiding to the system tray before hibernating the WebView to `about:blank`
/// to reclaim WebKitWebProcess JS heap, DOM & GPU textures while keeping the Rust daemon 24/7 alive.
pub const TRAY_HIBERNATE_IDLE_SECS: u64 = 90;
/// WebKitGTK Linux memory pressure limit (MB) applied to WebContext/WebsiteDataManager.
pub const WEBKIT_MEMORY_LIMIT_MB: u32 = 320;
/// Glibc malloc arena cap preventing multi-core heap fragmentation inside WebKitWebProcess.
pub const GLIBC_MALLOC_ARENA_MAX: &str = "2";
/// JavaScriptCore JIT memory reservation cap (128 MiB) preventing multi-GB virtual bloat.
pub const JSC_JIT_MEMORY_CAP_BYTES: &str = "134217728";

/// Embedded PNG bytes for the native window icon (256x256 obsidian squircle Kitsune badge).
pub const WINDOW_ICON_PNG: &[u8] = include_bytes!("../icons/128x128@2x.png");
/// Embedded PNG bytes for the native system tray icon (64x64 transparent Kitsune emblem).
pub const TRAY_ICON_PNG: &[u8] = include_bytes!("../icons/tray.png");

/// Declarative actions exposed in the native system tray menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Hide,
    Reload,
    OpenBrowser,
    Quit,
}

impl TrayAction {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Show => "zenko.tray.show",
            Self::Hide => "zenko.tray.hide",
            Self::Reload => "zenko.tray.reload",
            Self::OpenBrowser => "zenko.tray.open_browser",
            Self::Quit => "zenko.tray.quit",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Show => "Show Zenko",
            Self::Hide => "Hide to Tray",
            Self::Reload => "Reload Workspace",
            Self::OpenBrowser => "Open in Browser",
            Self::Quit => "Quit Zenko",
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        match raw {
            "zenko.tray.show" => Some(Self::Show),
            "zenko.tray.hide" => Some(Self::Hide),
            "zenko.tray.reload" => Some(Self::Reload),
            "zenko.tray.open_browser" => Some(Self::OpenBrowser),
            "zenko.tray.quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

/// Declarative menu layout for the native tray (separators represented as `None`).
pub const TRAY_MENU_LAYOUT: &[Option<TrayAction>] = &[
    Some(TrayAction::Show),
    Some(TrayAction::Hide),
    None,
    Some(TrayAction::Reload),
    Some(TrayAction::OpenBrowser),
    None,
    Some(TrayAction::Quit),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_actions_roundtrip_and_embedded_icons_are_valid_pngs() {
        const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
        assert!(WINDOW_ICON_PNG.starts_with(PNG_SIG));
        assert!(TRAY_ICON_PNG.starts_with(PNG_SIG));

        for action in TRAY_MENU_LAYOUT.iter().flatten() {
            assert_eq!(TrayAction::from_id(action.id()), Some(*action));
            assert!(!action.label().is_empty());
        }
        assert_eq!(TrayAction::from_id("unknown.id"), None);
    }
}
