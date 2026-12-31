//! Multi-backend native desktop screenshot capture with optional crop, Vermilion
//! Set-of-Mark `[dN]` overlay rendering, and vision-bounded PNG compression.

use super::atspi::DesktopNode;
use super::input::binary_exists;
use super::som::{SomBox, crop_rgba, encode_vision_bounded_png};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;
use zenko_browser::png_diff::decode_png_rgba;
use zenko_core::{
    DESKTOP_GUI_SCREENSHOT_TIMEOUT_SECS, DESKTOP_GUI_VISION_MAX_DIM, Result,
    ZBROWSER_VISION_MAX_IMAGE_BYTES, ZenkoError, new_id,
};

#[derive(Debug, Clone, Copy)]
pub struct CaptureCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct CapturedScreenshot {
    pub png_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub scale_x: f64,
    pub scale_y: f64,
    pub backend: String,
    pub annotated_count: usize,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
enum CaptureBackend {
    Grim,
    GnomeScreenshot,
    Maim,
    ImportRoot,
    Screencapture,
    #[cfg(target_os = "linux")]
    XdgPortal,
}

impl CaptureBackend {
    fn label(self) -> &'static str {
        match self {
            Self::Grim => "grim",
            Self::GnomeScreenshot => "gnome-screenshot",
            Self::Maim => "maim",
            Self::ImportRoot => "import",
            Self::Screencapture => "screencapture",
            #[cfg(target_os = "linux")]
            Self::XdgPortal => "xdg-desktop-portal",
        }
    }
}

fn ordered_capture_backends() -> &'static [CaptureBackend] {
    #[cfg(target_os = "macos")]
    {
        &[CaptureBackend::Screencapture]
    }
    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
            || std::env::var_os("WAYLAND_DISPLAY").is_some();
        match is_wayland {
            true => &[
                CaptureBackend::Grim,
                CaptureBackend::GnomeScreenshot,
                CaptureBackend::XdgPortal,
                CaptureBackend::Maim,
                CaptureBackend::ImportRoot,
            ],
            false => &[
                CaptureBackend::Maim,
                CaptureBackend::ImportRoot,
                CaptureBackend::GnomeScreenshot,
                CaptureBackend::XdgPortal,
            ],
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        &[]
    }
}

async fn run_cli_capture(bin: &str, args: &[&str], out_path: &Path) -> std::result::Result<Vec<u8>, String> {
    if !binary_exists(bin) {
        return Err(format!("{bin} not installed"));
    }
    let timeout = Duration::from_secs(DESKTOP_GUI_SCREENSHOT_TIMEOUT_SECS);
    let output = tokio::time::timeout(
        timeout,
        Command::new(bin)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| format!("{bin} timed out after {DESKTOP_GUI_SCREENSHOT_TIMEOUT_SECS}s"))?
    .map_err(|e| format!("{bin} spawn failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{bin} exited {}: {}", output.status, stderr.trim()));
    }
    let bytes = tokio::fs::read(out_path)
        .await
        .map_err(|e| format!("{bin} output missing: {e}"))?;
    let _ = tokio::fs::remove_file(out_path).await;
    if bytes.len() < 33 {
        return Err(format!("{bin} returned empty PNG"));
    }
    Ok(bytes)
}

#[cfg(target_os = "linux")]
async fn capture_via_xdg_portal() -> std::result::Result<Vec<u8>, String> {
    use futures_util::StreamExt;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value as ZValue};
    use zbus::{Connection, Proxy};
    use zenko_core::{
        DESKTOP_GUI_PORTAL_NAME, DESKTOP_GUI_PORTAL_PATH, DESKTOP_GUI_PORTAL_REQUEST_IFACE,
        DESKTOP_GUI_PORTAL_SCREENSHOT_IFACE,
    };

    let timeout = Duration::from_secs(DESKTOP_GUI_SCREENSHOT_TIMEOUT_SECS);
    tokio::time::timeout(timeout, async {
        let conn = Connection::session()
            .await
            .map_err(|e| format!("session D-Bus unavailable: {e}"))?;
        let token = format!("zenko_shot_{}", new_id().to_ascii_lowercase());
        let unique = conn
            .unique_name()
            .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
            .unwrap_or_else(|| "zenko".into());
        let expected_req_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{token}");
        let req_proxy = Proxy::new(
            &conn,
            DESKTOP_GUI_PORTAL_NAME,
            expected_req_path.as_str(),
            DESKTOP_GUI_PORTAL_REQUEST_IFACE,
        )
        .await
        .map_err(|e| format!("portal request proxy failed: {e}"))?;
        let mut responses = req_proxy
            .receive_signal("Response")
            .await
            .map_err(|e| format!("portal response signal subscribe failed: {e}"))?;

        let portal = Proxy::new(
            &conn,
            DESKTOP_GUI_PORTAL_NAME,
            DESKTOP_GUI_PORTAL_PATH,
            DESKTOP_GUI_PORTAL_SCREENSHOT_IFACE,
        )
        .await
        .map_err(|e| format!("portal screenshot proxy failed: {e}"))?;

        let mut opts: HashMap<&str, ZValue<'_>> = HashMap::new();
        opts.insert("handle_token", ZValue::from(token.as_str()));
        opts.insert("modal", ZValue::from(false));
        opts.insert("interactive", ZValue::from(false));

        let _handle: OwnedObjectPath = portal
            .call("Screenshot", &("", opts))
            .await
            .map_err(|e| format!("portal Screenshot call failed: {e}"))?;

        let sig = responses
            .next()
            .await
            .ok_or_else(|| "portal Screenshot closed without Response".to_string())?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = sig
            .body()
            .deserialize()
            .map_err(|e| format!("portal Response decode failed: {e}"))?;
        if code != 0 {
            return Err(format!("portal Screenshot declined/cancelled (code {code})"));
        }
        let uri_val = results
            .get("uri")
            .ok_or_else(|| "portal Screenshot Response missing uri".to_string())?;
        let uri: String = uri_val
            .try_clone()
            .ok()
            .and_then(|v| String::try_from(v).ok())
            .ok_or_else(|| "portal Screenshot uri is not a string".to_string())?;
        let path_str = uri
            .strip_prefix("file://")
            .ok_or_else(|| format!("unsupported portal screenshot URI: {uri}"))?;
        let bytes = tokio::fs::read(path_str)
            .await
            .map_err(|e| format!("failed reading portal screenshot {path_str}: {e}"))?;
        let _ = tokio::fs::remove_file(path_str).await;
        Ok(bytes)
    })
    .await
    .map_err(|_| "xdg-desktop-portal Screenshot timed out".to_string())?
}

async fn capture_raw_png() -> Result<(Vec<u8>, &'static str)> {
    let mut errors = Vec::new();
    for &backend in ordered_capture_backends() {
        let tmp_path: PathBuf =
            std::env::temp_dir().join(format!("zenko_desktop_{}.png", new_id()));
        let tmp_str = tmp_path.to_string_lossy().to_string();
        let attempt = match backend {
            CaptureBackend::Grim => run_cli_capture("grim", &[tmp_str.as_str()], &tmp_path).await,
            CaptureBackend::GnomeScreenshot => {
                run_cli_capture("gnome-screenshot", &["-f", tmp_str.as_str()], &tmp_path).await
            }
            CaptureBackend::Maim => run_cli_capture("maim", &[tmp_str.as_str()], &tmp_path).await,
            CaptureBackend::ImportRoot => {
                run_cli_capture("import", &["-window", "root", tmp_str.as_str()], &tmp_path).await
            }
            CaptureBackend::Screencapture => {
                run_cli_capture("screencapture", &["-x", tmp_str.as_str()], &tmp_path).await
            }
            #[cfg(target_os = "linux")]
            CaptureBackend::XdgPortal => capture_via_xdg_portal().await,
        };
        let _ = tokio::fs::remove_file(&tmp_path).await;
        match attempt {
            Ok(bytes) => return Ok((bytes, backend.label())),
            Err(err) => errors.push(format!("{}: {err}", backend.label())),
        }
    }
    Err(ZenkoError::Tool(format!(
        "no desktop screenshot backend succeeded ({})",
        errors.join("; ")
    )))
}

/// Captures a native desktop screenshot, optionally cropping, drawing Set-of-Mark `[dN]` boxes
/// for the supplied `som_nodes`, and scaling cleanly within Zenko's vision byte budget.
pub async fn capture_desktop_screenshot(
    crop: Option<CaptureCrop>,
    som_nodes: Option<&[DesktopNode]>,
    max_dim_override: Option<u32>,
) -> Result<CapturedScreenshot> {
    let (raw_bytes, backend) = capture_raw_png().await?;
    let mut decoded = decode_png_rgba(&raw_bytes)
        .map_err(|e| ZenkoError::Tool(format!("failed to decode captured desktop PNG: {e}")))?;

    let (crop_ox, crop_oy) = match crop {
        Some(c) => {
            decoded = crop_rgba(&decoded, c.x, c.y, c.width, c.height);
            (c.x as i32, c.y as i32)
        }
        None => (0, 0),
    };

    let orig_width = decoded.width;
    let orig_height = decoded.height;

    let som_boxes: Vec<SomBox> = som_nodes
        .map(|nodes| {
            nodes
                .iter()
                .filter(|n| n.bbox.is_valid())
                .map(|n| SomBox {
                    label: n.ref_id.clone(),
                    x: n.bbox.x - crop_ox,
                    y: n.bbox.y - crop_oy,
                    width: n.bbox.width,
                    height: n.bbox.height,
                })
                .collect()
        })
        .unwrap_or_default();

    let annotated_count = som_boxes.len();
    let max_dim = max_dim_override
        .unwrap_or(DESKTOP_GUI_VISION_MAX_DIM)
        .clamp(320, 2560);
    let (png_bytes, width, height, scale_x, scale_y) = encode_vision_bounded_png(
        &decoded,
        match som_boxes.is_empty() {
            true => None,
            false => Some(som_boxes.as_slice()),
        },
        max_dim,
        ZBROWSER_VISION_MAX_IMAGE_BYTES,
    )?;

    Ok(CapturedScreenshot {
        png_bytes,
        width,
        height,
        orig_width,
        orig_height,
        scale_x,
        scale_y,
        backend: backend.to_string(),
        annotated_count,
    })
}
