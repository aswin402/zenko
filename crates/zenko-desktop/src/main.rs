//! Native Tauri v2 desktop application for Zenko.
//! Runs the full local Rust `AgentRuntime` + embedded `zenko-webui` server in-process inside
//! a single native low-RAM desktop window with Kitsune system tray support.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod constants;
mod single_instance;
mod tray;

use anyhow::{Context, Result};
use clap::Parser;
use constants::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, DESKTOP_TOKIO_MAX_WORKERS, DESKTOP_WINDOW_TITLE,
    MAIN_WINDOW_LABEL, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, WINDOW_BG_RGBA, WINDOW_ICON_PNG,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::webview::NewWindowResponse;
use tauri::window::Color;
use tauri::{RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use zenko_core::ZenkoConfig;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Debug, Parser)]
#[command(
    name = "zenko-desktop",
    version,
    about = "Native Tauri v2 desktop workspace for Zenko"
)]
struct DesktopArgs {
    /// Path to zenko.toml (defaults to ~/.zenko/zenko.toml).
    #[arg(long)]
    config: Option<PathBuf>,

    /// Override the loopback port for the embedded WebUI server.
    #[arg(long)]
    port: Option<u16>,

    /// Override the bind address for the embedded WebUI server.
    #[arg(long)]
    bind: Option<String>,

    /// Disable the system tray icon (closing the window exits the app immediately).
    #[arg(long)]
    no_tray: bool,

    /// Headless smoke-check: boot/attach backend, verify HTTP health + SPA HTML, and exit 0.
    #[arg(long)]
    check: bool,
}

fn build_bounded_runtime() -> Result<tokio::runtime::Runtime> {
    let available = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    let workers = available.clamp(2, DESKTOP_TOKIO_MAX_WORKERS);
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .enable_all()
        .build()
        .context("failed to initialize bounded Tokio runtime for zenko-desktop")
}

fn is_same_origin(target: &url::Url, workspace: &url::Url) -> bool {
    target.scheme() == workspace.scheme()
        && target.host_str() == workspace.host_str()
        && target.port_or_known_default() == workspace.port_or_known_default()
}

fn main() -> Result<()> {
    let args = DesktopArgs::parse();

    // Prevent duplicate system tray icons & duplicate windows when launched while already running.
    let single_instance = match args.check {
        true => None,
        false => match single_instance::SingleInstanceGuard::acquire_or_signal_existing() {
            Some(guard) => Some(guard),
            None => return Ok(()),
        },
    };

    let config_path = args.config.unwrap_or_else(ZenkoConfig::default_config_path);
    let rt = build_bounded_runtime()?;

    let session = rt.block_on(backend::start_or_attach(
        config_path,
        args.port,
        args.bind,
    ))?;
    let workspace_url = session.url().clone();

    if args.check {
        let check_res = rt.block_on(backend::verify_http_health(&workspace_url));
        let mode = session.mode_label();
        rt.block_on(session.shutdown());
        check_res?;
        println!("zenko-desktop check ok ({mode} @ {workspace_url})");
        return Ok(());
    }

    let backend_slot = Arc::new(Mutex::new(Some(session)));
    let exiting = Arc::new(AtomicBool::new(false));
    let enable_tray = !args.no_tray;

    let setup_url = workspace_url.clone();
    let setup_exiting = exiting.clone();
    let instance_slot = Arc::new(Mutex::new(single_instance));
    let cleanup_slot: Arc<Mutex<Option<single_instance::SocketCleanupGuard>>> =
        Arc::new(Mutex::new(None));
    let setup_instance = instance_slot.clone();
    let setup_cleanup = cleanup_slot.clone();
    let wakeup_rt = rt.handle().clone();

    let app = tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle();
            let window_icon = Image::from_bytes(WINDOW_ICON_PNG)?;
            let bg_color = Color(
                WINDOW_BG_RGBA.0,
                WINDOW_BG_RGBA.1,
                WINDOW_BG_RGBA.2,
                WINDOW_BG_RGBA.3,
            );

            let nav_origin = setup_url.clone();
            let popup_origin = setup_url.clone();

            let window = WebviewWindowBuilder::new(
                app,
                MAIN_WINDOW_LABEL,
                WebviewUrl::External(setup_url.clone()),
            )
            .title(DESKTOP_WINDOW_TITLE)
            .inner_size(DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)
            .min_inner_size(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
            .decorations(false)
            .resizable(true)
            .background_color(bg_color)
            .icon(window_icon)?
            .center()
            .on_navigation(move |target| {
                if is_same_origin(target, &nav_origin)
                    || target.scheme() == "about"
                    || target.scheme() == "blob"
                    || target.scheme() == "data"
                {
                    return true;
                }
                tray::open_external_url(target.as_str());
                false
            })
            .on_new_window(move |target, _features| {
                if !is_same_origin(&target, &popup_origin) {
                    tray::open_external_url(target.as_str());
                }
                NewWindowResponse::Deny
            })
            .build()?;

            #[cfg(target_os = "linux")]
            {
                let _ = window.with_webview(|webview| {
                    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
                    if let Some(settings) = webview.inner().settings() {
                        settings.set_hardware_acceleration_policy(
                            HardwareAccelerationPolicy::Always,
                        );
                        settings.set_enable_webgl(true);
                        settings.set_enable_page_cache(true);
                        settings.set_enable_smooth_scrolling(true);
                    }
                });
            }

            if enable_tray {
                // Best-effort tray setup (still launch cleanly on minimal window managers without StatusNotifier).
                let tray_ok =
                    tray::setup_tray(handle, setup_url.clone(), setup_exiting.clone()).is_ok();
                if tray_ok {
                    let close_exiting = setup_exiting.clone();
                    let close_win = window.clone();
                    window.on_window_event(move |event| {
                        if let WindowEvent::CloseRequested { api, .. } = event
                            && !close_exiting.load(Ordering::SeqCst)
                        {
                            api.prevent_close();
                            let _ = close_win.hide();
                        }
                    });
                }
            }

            if let Ok(mut guard) = setup_instance.lock()
                && let Some(instance) = guard.take()
            {
                let wakeup_handle = handle.clone();
                let cleanup = instance.spawn_wakeup_listener(&wakeup_rt, move || {
                    tray::show_main_window(&wakeup_handle);
                });
                if let Ok(mut c) = setup_cleanup.lock() {
                    *c = Some(cleanup);
                }
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .context("failed to build Zenko Tauri v2 desktop application")?;

    let exit_slot = backend_slot.clone();
    let exit_cleanup = cleanup_slot.clone();
    app.run(move |_app_handle, event| {
        if let RunEvent::Exit = event {
            if let Ok(mut c) = exit_cleanup.lock() {
                let _ = c.take();
            }
            if let Ok(mut guard) = exit_slot.lock()
                && let Some(active) = guard.take()
            {
                rt.block_on(active.shutdown());
            }
        }
    });

    Ok(())
}
