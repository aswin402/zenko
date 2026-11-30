//! `zenko-webkit` — Ultra-light native Linux WebKit2GTK-4.1 sidecar for Zenko ZBrowser.
//! Launched lazily on demand by `zenko-browser::WebKitBackend` and hibernated to 0 MB when idle.

#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod ffi;
mod protocol;

use mimalloc::MiMalloc;
use std::path::PathBuf;
use zenko_core::{ZBROWSER_DEFAULT_VIEWPORT_HEIGHT, ZBROWSER_DEFAULT_VIEWPORT_WIDTH};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut gui = false;
    let mut profile_dir = PathBuf::from("/tmp/zenko_webkit_profile");
    let mut width = ZBROWSER_DEFAULT_VIEWPORT_WIDTH as i32;
    let mut height = ZBROWSER_DEFAULT_VIEWPORT_HEIGHT as i32;
    let mut block_images = false;
    let mut no_focus_steal = false;
    let mut check_only = false;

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
            "--block-images" => {
                block_images = true;
            }
            "--no-focus-steal" => {
                no_focus_steal = true;
            }
            "--check" => {
                check_only = true;
            }
            _ => {}
        }
    }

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
            width,
            height,
            block_images,
            no_focus_steal,
        }) {
            eprintln!("zenko-webkit error: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (gui, profile_dir, width, height, block_images, no_focus_steal, check_only);
        eprintln!("zenko-webkit sidecar is only supported on Linux with WebKit2GTK-4.1");
        std::process::exit(1);
    }
}
