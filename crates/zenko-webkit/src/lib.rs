//! `zenko-webkit` / `zenko-browser` — Ultra-light native Linux WebKit2GTK-4.1 browser engine.
//!
//! Supports two first-class modes behind one compact native binary:
//! 1. **Standalone Desktop Browser (`zenko-browser`, or `zenko-webkit --standalone`)**:
//!    Launches immediately into a persistent 60/30/10 GTK3 window with `zenko://home`,
//!    bookmarks, frecency history, encrypted `SecretVault` login bar, `!bang` shortcuts,
//!    single-instance URL forwarding, and an owner-only UNIX domain socket (`zenko-browser.sock`)
//!    so Zenko Agent can attach live without opening a duplicate window.
//! 2. **Sidecar RPC Mode (`zenko-webkit`, default for agent automation)**:
//!    Speaks framed 1-line NDJSON over stdin/stdout (zero open TCP ports), hibernating cleanly
//!    to `0 MB` RAM when idle.

#[cfg(target_os = "linux")]
pub mod chrome;
#[cfg(target_os = "linux")]
mod content_filter;
#[cfg(target_os = "linux")]
mod cookies;
#[cfg(target_os = "linux")]
pub mod engine;
#[cfg(target_os = "linux")]
pub mod ffi;
#[cfg(target_os = "linux")]
mod input;
#[cfg(target_os = "linux")]
pub mod ipc;
pub mod protocol;
#[cfg(target_os = "linux")]
pub mod start_page;

use std::path::PathBuf;
use zenko_core::{
    BrowserThemeColors, HUB_SUBDIR_ARTIFACTS_DOWNLOADS, ZBROWSER_APP_NAME,
    ZBROWSER_DEFAULT_PROFILE, ZBROWSER_DEFAULT_SEARCH_ENGINE, ZBROWSER_DEFAULT_VIEWPORT_HEIGHT,
    ZBROWSER_DEFAULT_VIEWPORT_WIDTH, ZBROWSER_IPC_SOCKET_NAME, ZBROWSER_PROFILES_DIR_NAME,
    ZenkoConfig,
};

fn print_help(default_standalone: bool) {
    let bin = match default_standalone {
        true => "zenko-browser",
        false => "zenko-webkit",
    };
    println!(
        "{ZBROWSER_APP_NAME} v{} — Ultra-light native Linux WebKit2GTK browser powered by Zenko\n\n\
USAGE:\n  {bin} [OPTIONS] [URL ...]\n\n\
OPTIONS:\n  \
  --standalone            Launch as standalone desktop browser (default for zenko-browser)\n  \
  --rpc                   Launch in stdin/stdout NDJSON sidecar mode (default for zenko-webkit)\n  \
  --private               Open an ephemeral private window (no saved cookies/history/IPC)\n  \
  --new-window            Open a new window instead of forwarding URLs to a running instance\n  \
  --mode <gui|headless>   Display mode override\n  \
  --profile-dir <path>    Browser profile directory\n  \
  --data-dir <path>       Zenko data directory (vault, bookmarks, history, IPC socket)\n  \
  --downloads-dir <path>  Downloads directory\n  \
  --socket <path>         Override owner-only UNIX IPC socket path\n  \
  --no-ipc                Disable UNIX IPC socket listener\n  \
  --search-engine <id>    Search engine id (duckduckgo, brave, startpage, kagi, ...)\n  \
  --install-desktop       Install ~/.local/bin/zenko-browser + XDG .desktop entry & icon\n  \
  --set-default           With --install-desktop, also register as system default browser\n  \
  --uninstall-desktop     Remove desktop entry, icon, and ~/.local/bin/zenko-browser\n  \
  --check                 Verify WebKit2GTK-4.1 runtime libraries and exit\n  \
  -V, --version           Print version\n  \
  -h, --help              Show this help",
        env!("CARGO_PKG_VERSION")
    );
}

pub fn run_cli(default_standalone: bool) {
    let mut args = std::env::args().skip(1);
    let mut standalone = default_standalone;
    let mut gui = default_standalone;
    let mut private_mode = false;
    let mut new_window = false;
    let mut disable_ipc = false;
    let mut install_desktop = false;
    let mut uninstall_desktop = false;
    let mut set_default = false;
    let mut profile_dir: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut downloads_dir: Option<PathBuf> = None;
    let mut socket_override: Option<PathBuf> = None;
    let mut search_engine_override: Option<String> = None;
    let mut remember_sessions_override: Option<bool> = None;
    let mut restore_session_override: Option<bool> = None;
    let mut debug_logging_override: Option<bool> = None;
    let mut width_override: Option<i32> = None;
    let mut height_override: Option<i32> = None;
    let mut block_images = false;
    let mut block_trackers_override: Option<bool> = None;
    let mut mute_audio = false;
    let mut no_focus_steal = false;
    let mut check_only = false;
    let mut theme = BrowserThemeColors::default();
    let mut initial_urls: Vec<String> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help(default_standalone);
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("{ZBROWSER_APP_NAME} {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--standalone" => {
                standalone = true;
                gui = true;
            }
            "--rpc" => {
                standalone = false;
            }
            "--private" | "--incognito" => {
                private_mode = true;
                standalone = true;
                gui = true;
                new_window = true;
                disable_ipc = true;
                remember_sessions_override = Some(false);
                restore_session_override = Some(false);
            }
            "--new-window" => new_window = true,
            "--no-ipc" => disable_ipc = true,
            "--install-desktop" => install_desktop = true,
            "--uninstall-desktop" => uninstall_desktop = true,
            "--set-default" => set_default = true,
            "--mode" => {
                if let Some(val) = args.next() {
                    gui = val.eq_ignore_ascii_case("gui");
                }
            }
            "--profile-dir" => {
                if let Some(val) = args.next() {
                    profile_dir = Some(PathBuf::from(val));
                }
            }
            "--data-dir" => {
                if let Some(val) = args.next() {
                    data_dir = Some(PathBuf::from(val));
                }
            }
            "--downloads-dir" => {
                if let Some(val) = args.next() {
                    downloads_dir = Some(PathBuf::from(val));
                }
            }
            "--socket" => {
                if let Some(val) = args.next() {
                    socket_override = Some(PathBuf::from(val));
                }
            }
            "--search-engine" => {
                if let Some(val) = args.next() {
                    search_engine_override = Some(val);
                }
            }
            "--no-remember-sessions" => remember_sessions_override = Some(false),
            "--restore-session" => restore_session_override = Some(true),
            "--debug-logging" => debug_logging_override = Some(true),
            "--width" => {
                if let Some(val) = args.next()
                    && let Ok(n) = val.parse::<i32>()
                {
                    width_override = Some(n.clamp(320, 3840));
                }
            }
            "--height" => {
                if let Some(val) = args.next()
                    && let Ok(n) = val.parse::<i32>()
                {
                    height_override = Some(n.clamp(320, 3840));
                }
            }
            "--block-images" => block_images = true,
            "--block-trackers" => block_trackers_override = Some(true),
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
            other if !other.starts_with('-') => {
                let trimmed = other.trim();
                if !trimmed.is_empty() {
                    initial_urls.push(trimmed.to_string());
                }
            }
            _ => {}
        }
    }

    #[cfg(target_os = "linux")]
    {
        if install_desktop {
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("zenko-browser"));
            match chrome::install_standalone_desktop_app(&exe, set_default) {
                Ok(report) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
                    );
                    std::process::exit(0);
                }
                Err(err) => {
                    eprintln!("zenko-browser install failed: {err}");
                    std::process::exit(1);
                }
            }
        }
        if uninstall_desktop {
            match chrome::uninstall_standalone_desktop_app() {
                Ok(report) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
                    );
                    std::process::exit(0);
                }
                Err(err) => {
                    eprintln!("zenko-browser uninstall failed: {err}");
                    std::process::exit(1);
                }
            }
        }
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

        // Load user's Zenko config gracefully when launching standalone so the desktop browser
        // automatically shares data_dir, SecretVault, bookmarks, search engine, and profile.
        let zcfg = match standalone {
            true => ZenkoConfig::load_or_default(&ZenkoConfig::default_config_path())
                .unwrap_or_default(),
            false => ZenkoConfig::default(),
        };

        let resolved_data_dir = data_dir.unwrap_or_else(|| {
            if standalone {
                zcfg.resolved_data_dir()
            } else if let Some(ref pdir) = profile_dir {
                pdir.parent()
                    .and_then(|p| p.parent())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| pdir.clone())
            } else {
                PathBuf::from("/tmp/zenko_webkit_profile")
            }
        });

        let resolved_profile_dir = profile_dir.unwrap_or_else(|| {
            if private_mode {
                std::env::temp_dir().join(format!(
                    "zenko_browser_private_{}_{}",
                    std::process::id(),
                    zenko_core::new_id()
                ))
            } else if standalone {
                let prof = match zcfg.browser.default_profile.trim() {
                    "" => ZBROWSER_DEFAULT_PROFILE,
                    p => p,
                };
                resolved_data_dir
                    .join(ZBROWSER_PROFILES_DIR_NAME)
                    .join(prof)
            } else {
                PathBuf::from("/tmp/zenko_webkit_profile")
            }
        });

        let resolved_downloads = downloads_dir.unwrap_or_else(|| {
            if standalone {
                zcfg.resolved_hub_dir().join(HUB_SUBDIR_ARTIFACTS_DOWNLOADS)
            } else {
                resolved_profile_dir.join("downloads")
            }
        });

        let ipc_socket_path = if disable_ipc || private_mode {
            None
        } else if let Some(sock) = socket_override {
            Some(sock)
        } else if standalone {
            Some(resolved_data_dir.join(ZBROWSER_IPC_SOCKET_NAME))
        } else {
            None
        };

        // Single-instance desktop UX: if an existing standalone Zenko Browser is already
        // listening on our UNIX socket, forward any URLs + focus its window and exit cleanly.
        if standalone
            && !new_window
            && let Some(ref sock) = ipc_socket_path
            && matches!(
                ipc::try_forward_to_existing_instance(sock, &initial_urls),
                Ok(true)
            )
        {
            std::process::exit(0);
        }

        let search_engine = search_engine_override.unwrap_or_else(|| {
            if standalone && !zcfg.browser.search_engine.trim().is_empty() {
                zcfg.browser.search_engine.clone()
            } else {
                ZBROWSER_DEFAULT_SEARCH_ENGINE.to_string()
            }
        });
        let remember_sessions = remember_sessions_override.unwrap_or(match standalone {
            true => zcfg.browser.remember_sessions,
            false => true,
        });
        let restore_session = restore_session_override.unwrap_or(match standalone {
            true => zcfg.browser.restore_last_session,
            false => false,
        });
        let debug_logging = debug_logging_override.unwrap_or(match standalone {
            true => zcfg.browser.debug_logging,
            false => false,
        });
        let block_trackers = block_trackers_override.unwrap_or(match standalone {
            true => zcfg.browser.block_trackers,
            false => false,
        });
        let width = width_override.unwrap_or_else(|| match standalone {
            true => (zcfg.browser.viewport_width as i32).clamp(320, 3840),
            false => ZBROWSER_DEFAULT_VIEWPORT_WIDTH as i32,
        });
        let height = height_override.unwrap_or_else(|| match standalone {
            true => (zcfg.browser.viewport_height as i32).clamp(320, 3840),
            false => ZBROWSER_DEFAULT_VIEWPORT_HEIGHT as i32,
        });

        let res = engine::run_sidecar(engine::SidecarLaunchConfig {
            gui,
            standalone,
            profile_dir: resolved_profile_dir.clone(),
            data_dir: resolved_data_dir,
            downloads_dir: resolved_downloads,
            ipc_socket_path,
            initial_urls,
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
        });
        if private_mode {
            let _ = std::fs::remove_dir_all(&resolved_profile_dir);
        }
        if let Err(err) = res {
            eprintln!("zenko-browser error: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (
            standalone,
            gui,
            private_mode,
            new_window,
            disable_ipc,
            install_desktop,
            uninstall_desktop,
            set_default,
            profile_dir,
            data_dir,
            downloads_dir,
            socket_override,
            search_engine_override,
            remember_sessions_override,
            restore_session_override,
            debug_logging_override,
            width_override,
            height_override,
            block_images,
            block_trackers_override,
            mute_audio,
            no_focus_steal,
            check_only,
            theme,
            initial_urls,
        );
        eprintln!("zenko-browser / zenko-webkit is currently supported on Linux with WebKit2GTK-4.1");
        std::process::exit(1);
    }
}
