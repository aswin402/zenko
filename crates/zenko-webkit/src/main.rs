//! `zenko-webkit` — Ultra-light native Linux WebKit2GTK-4.1 sidecar for Zenko ZBrowser.
//! Launched lazily on demand by `zenko-browser::WebKitBackend` and hibernated to 0 MB when idle.

#[cfg(target_os = "linux")]
mod chrome;
#[cfg(target_os = "linux")]
mod content_filter;
#[cfg(target_os = "linux")]
mod cookies;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod ffi;
#[cfg(target_os = "linux")]
mod input;
mod protocol;
#[cfg(target_os = "linux")]
mod start_page;

use mimalloc::MiMalloc;
use std::path::PathBuf;
use zenko_core::{
    BrowserThemeColors, ZBROWSER_DEFAULT_SEARCH_ENGINE, ZBROWSER_DEFAULT_VIEWPORT_HEIGHT,
    ZBROWSER_DEFAULT_VIEWPORT_WIDTH,
};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut gui = false;
    let mut profile_dir = PathBuf::from("/tmp/zenko_webkit_profile");
    let mut data_dir: Option<PathBuf> = None;
    let mut downloads_dir: Option<PathBuf> = None;
    let mut search_engine = ZBROWSER_DEFAULT_SEARCH_ENGINE.to_string();
    let mut remember_sessions = true;
    let mut restore_session = false;
    let mut debug_logging = false;
    let mut width = ZBROWSER_DEFAULT_VIEWPORT_WIDTH as i32;
    let mut height = ZBROWSER_DEFAULT_VIEWPORT_HEIGHT as i32;
    let mut block_images = false;
    let mut block_trackers = false;
    let mut mute_audio = false;
    let mut no_focus_steal = false;
    let mut check_only = false;
    let mut theme = BrowserThemeColors::default();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => {
                if let Some(val) = args.next() {
                    gui = val.eq_ignore_ascii_case("gui");
                }
            }
            "--profile-dir" => {
                if let Some(val) = args.next() {
                    profile_dir = PathBuf::from(val);
                }
            }
            "--data-dir" => {
                if let Some(val) = args.next() {
                    data_dir = Some(PathBuf::from(val));
                }
            }
            "--search-engine" => {
                if let Some(val) = args.next() {
                    search_engine = val;
                }
            }
            "--no-remember-sessions" => remember_sessions = false,
            "--restore-session" => restore_session = true,
            "--debug-logging" => debug_logging = true,
            "--downloads-dir" => {
                if let Some(val) = args.next() {
                    downloads_dir = Some(PathBuf::from(val));
                }
            }
            "--width" => {
                if let Some(val) = args.next()
                    && let Ok(n) = val.parse::<i32>()
                {
                    width = n.clamp(320, 3840);
                }
            }
            "--height" => {
                if let Some(val) = args.next()
                    && let Ok(n) = val.parse::<i32>()
                {
                    height = n.clamp(320, 3840);
                }
            }
            "--block-images" => block_images = true,
            "--block-trackers" => block_trackers = true,
            "--mute-audio" => mute_audio = true,
            "--no-focus-steal" => no_focus_steal = true,
            "--check" => check_only = true,
            "--theme-bg" => {
                if let Some(val) = args.next() {
                    theme.bg = val;
                }
            }
            "--theme-surface" => {
                if let Some(val) = args.next() {
                    theme.surface = val;
                }
            }
            "--theme-border" => {
                if let Some(val) = args.next() {
                    theme.border = val;
                }
            }
            "--theme-text" => {
                if let Some(val) = args.next() {
                    theme.text = val;
                }
            }
            "--theme-muted" => {
                if let Some(val) = args.next() {
                    theme.muted = val;
                }
            }
            "--theme-accent" => {
                if let Some(val) = args.next() {
                    theme.accent = val;
                }
            }
            "--theme-mode" => {
                if let Some(val) = args.next() {
                    theme.mode = val;
                }
            }
            "--theme-chrome" => {
                if let Some(val) = args.next() {
                    theme.chrome_style = val;
                }
            }
            "--theme-controls" => {
                if let Some(val) = args.next() {
                    theme.window_controls = val;
                }
            }
            _ => {}
        }
    }

    let resolved_downloads = downloads_dir.unwrap_or_else(|| profile_dir.join("downloads"));
    let resolved_data_dir = data_dir.unwrap_or_else(|| {
        profile_dir
            .parent()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(|| profile_dir.clone())
    });

    #[cfg(target_os = "linux")]
    {
        if check_only {
            match ffi::WebKitApi::load() {
                Ok(_) => {
                    println!(
                        "{}",
                        serde_json::json!({
                            "ok": true,
                            "backend": zenko_core::ZBROWSER_BACKEND_ID_WEBKIT
                        })
                    );
                    std::process::exit(0);
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }

        if let Err(err) = engine::run_sidecar(engine::SidecarLaunchConfig {
            gui,
            profile_dir,
            data_dir: resolved_data_dir,
            downloads_dir: resolved_downloads,
            width,
            height,
            block_images,
            block_trackers,
            mute_audio,
            no_focus_steal,
            search_engine,
            remember_sessions,
            restore_session,
            debug_logging,
            theme,
        }) {
            eprintln!("zenko-webkit error: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (
            gui,
            profile_dir,
            resolved_data_dir,
            resolved_downloads,
            width,
            height,
            block_images,
            block_trackers,
            mute_audio,
            no_focus_steal,
            search_engine,
            remember_sessions,
            restore_session,
            debug_logging,
            check_only,
            theme,
        );
        eprintln!("zenko-webkit sidecar is only supported on Linux with WebKit2GTK-4.1");
        std::process::exit(1);
    }
}
