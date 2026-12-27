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
    GLIBC_MALLOC_ARENA_MAX, JSC_JIT_MEMORY_CAP_BYTES, MAIN_WINDOW_LABEL, MIN_WINDOW_HEIGHT,
    MIN_WINDOW_WIDTH, WEBKIT_MEMORY_LIMIT_MB, WINDOW_BG_RGBA, WINDOW_ICON_PNG,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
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
        .max_blocking_threads(zenko_core::DEFAULT_TOKIO_BLOCKING_THREADS)
        .enable_all()
        .build()
        .context("failed to initialize bounded Tokio runtime for zenko-desktop")
}

/// Applies conservative Linux glibc & JavaScriptCore memory bounds before any threads spawn.
fn configure_process_memory_env() {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: Called at the very start of `main()` before Tokio or GTK spawns any threads.
        unsafe {
            if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
                std::env::set_var("MALLOC_ARENA_MAX", GLIBC_MALLOC_ARENA_MAX);
            }
            if std::env::var_os("JSC_jitMemoryReservationSize").is_none() {
                std::env::set_var("JSC_jitMemoryReservationSize", JSC_JIT_MEMORY_CAP_BYTES);
            }
        }
    }
}

fn is_same_origin(target: &url::Url, workspace: &url::Url) -> bool {
    target.scheme() == workspace.scheme()
        && target.host_str() == workspace.host_str()
        && target.port_or_known_default() == workspace.port_or_known_default()
}

fn main() -> Result<()> {
    configure_process_memory_env();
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
    let compact_backend = backend_slot.clone();
    let hibernate = tray::TrayHibernateController::new(
        workspace_url.clone(),
        rt.handle().clone(),
        move || {
            if let Ok(guard) = compact_backend.lock()
                && let Some(active) = guard.as_ref()
            {
                active.compact_idle_memory();
            }
        },
    );
    let setup_hibernate = hibernate.clone();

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
            let perm_origin = setup_url.clone();

            let window = WebviewWindowBuilder::new(
                app,
                MAIN_WINDOW_LABEL,
                WebviewUrl::External(setup_url.clone()),
            )
            .title(DESKTOP_WINDOW_TITLE)
            .inner_size(DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)
            .min_inner_size(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
            .decorations(false)
            .transparent(true)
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
            .on_permission_request(move |webview, kind| {
                let same_origin = webview
                    .url()
                    .ok()
                    .is_some_and(|u| is_same_origin(&u, &perm_origin));
                match (same_origin, kind) {
                    // Allow microphone & WebKitGTK DeviceInfo queries strictly on Zenko's loopback UI.
                    (true, PermissionKind::Microphone | PermissionKind::Other) => {
                        PermissionResponse::Allow
                    }
                    _ => PermissionResponse::Deny,
                }
            })
            .build()?;

            #[cfg(target_os = "linux")]
            {
                let _ = window.with_webview(|webview| {
                    use webkit2gtk::{
                        CacheModel, HardwareAccelerationPolicy, MemoryPressureSettings,
                        SettingsExt, WebContextExt, WebViewExt, WebsiteDataManager,
                    };
                    let inner = webview.inner();
                    if let Some(settings) = inner.settings() {
                        settings.set_hardware_acceleration_policy(
                            HardwareAccelerationPolicy::Always,
                        );
                        settings.set_enable_webgl(true);
                        settings.set_enable_media(true);
                        settings.set_enable_media_stream(true);
                        settings.set_enable_webaudio(true);
                        settings.set_media_playback_allows_inline(true);
                        settings.set_media_playback_requires_user_gesture(false);
                        // Zenko is an SPA — disabling back/forward page cache saves ~60-150 MB RAM.
                        settings.set_enable_page_cache(false);
                        settings.set_enable_smooth_scrolling(true);
                    }
                    if let Some(ctx) = inner.context() {
                        ctx.set_cache_model(CacheModel::DocumentViewer);
                    }
                    let mut mps = MemoryPressureSettings::new();
                    mps.set_memory_limit(WEBKIT_MEMORY_LIMIT_MB);
                    mps.set_conservative_threshold(0.35);
                    mps.set_strict_threshold(0.65);
                    mps.set_poll_interval(15.0);
                    WebsiteDataManager::set_memory_pressure_settings(&mut mps);
                });
            }

            if enable_tray {
                // Best-effort tray setup (still launch cleanly on minimal window managers without StatusNotifier).
                let tray_ok = tray::setup_tray(
                    handle,
                    setup_url.clone(),
                    setup_exiting.clone(),
                    setup_hibernate.clone(),
                )
                .is_ok();
                if tray_ok {
                    let close_exiting = setup_exiting.clone();
                    let close_handle = handle.clone();
                    let close_hibernate = setup_hibernate.clone();
                    window.on_window_event(move |event| {
                        if let WindowEvent::CloseRequested { api, .. } = event
                            && !close_exiting.load(Ordering::SeqCst)
                        {
                            api.prevent_close();
                            close_hibernate.hide_and_schedule_hibernate(&close_handle);
                        }
                    });
                }
            }

            if let Ok(mut guard) = setup_instance.lock()
                && let Some(instance) = guard.take()
            {
                let wakeup_handle = handle.clone();
                let wakeup_hibernate = setup_hibernate.clone();
                let cleanup = instance.spawn_wakeup_listener(&wakeup_rt, move || {
                    wakeup_hibernate.show_and_restore(&wakeup_handle);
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
