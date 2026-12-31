//! Tier-2 argv-only desktop input actuation, window fallback enumeration, clipboard I/O,
//! and host desktop capability probing (zero shell interpolation, zero regexes).

use super::atspi::{DesktopBBox, DesktopWindowInfo};
use serde::Serialize;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use zenko_core::{DESKTOP_GUI_INPUT_TIMEOUT_SECS, Result, ZenkoError};

#[derive(Debug, Clone, Serialize)]
pub struct DesktopCapabilities {
    pub os: &'static str,
    pub session_type: String,
    pub desktop_env: String,
    pub display_present: bool,
    pub wayland_present: bool,
    pub atspi_available: bool,
    pub screenshot_backends: Vec<&'static str>,
    pub input_backends: Vec<&'static str>,
    pub window_backends: Vec<&'static str>,
    pub clipboard_backends: Vec<&'static str>,
}

const SCREENSHOT_PROBE_BINS: &[&str] = &[
    "grim",
    "gnome-screenshot",
    "maim",
    "import",
    "screencapture",
];
const INPUT_PROBE_BINS: &[&str] = &["xdotool", "ydotool", "wtype", "osascript"];
const WINDOW_PROBE_BINS: &[&str] = &["wmctrl", "xdotool", "osascript"];
const CLIPBOARD_PROBE_BINS: &[&str] = &["wl-paste", "wl-copy", "xclip", "xsel", "pbpaste", "pbcopy"];

/// Declarative key name normalization table from common agent names to X11/xdotool keysyms.
const XDOTOOL_KEY_MAP: &[(&str, &str)] = &[
    ("enter", "Return"),
    ("return", "Return"),
    ("esc", "Escape"),
    ("escape", "Escape"),
    ("tab", "Tab"),
    ("space", "space"),
    ("backspace", "BackSpace"),
    ("delete", "Delete"),
    ("del", "Delete"),
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
    ("right", "Right"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "Prior"),
    ("pagedown", "Next"),
    ("ctrl", "ctrl"),
    ("control", "ctrl"),
    ("alt", "alt"),
    ("shift", "shift"),
    ("super", "super"),
    ("meta", "super"),
    ("cmd", "super"),
];

pub fn binary_exists(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return true;
        }
    }
    false
}

pub fn probe_desktop_status(atspi_available: bool) -> DesktopCapabilities {
    let probe = |list: &[&'static str]| -> Vec<&'static str> {
        list.iter().copied().filter(|b| binary_exists(b)).collect()
    };
    DesktopCapabilities {
        os: std::env::consts::OS,
        session_type: std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into()),
        desktop_env: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into()),
        display_present: std::env::var_os("DISPLAY").is_some(),
        wayland_present: std::env::var_os("WAYLAND_DISPLAY").is_some(),
        atspi_available,
        screenshot_backends: probe(SCREENSHOT_PROBE_BINS),
        input_backends: probe(INPUT_PROBE_BINS),
        window_backends: probe(WINDOW_PROBE_BINS),
        clipboard_backends: probe(CLIPBOARD_PROBE_BINS),
    }
}

async fn run_cmd_capture(bin: &str, args: &[&str]) -> std::result::Result<String, String> {
    let timeout = Duration::from_secs(DESKTOP_GUI_INPUT_TIMEOUT_SECS);
    let output = tokio::time::timeout(
        timeout,
        Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| format!("{bin} timed out"))?
    .map_err(|e| format!("{bin} failed to start: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{bin} exited {}: {}", output.status, stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

async fn run_cmd_with_stdin(bin: &str, args: &[&str], stdin_data: &str) -> std::result::Result<(), String> {
    let timeout = Duration::from_secs(DESKTOP_GUI_INPUT_TIMEOUT_SECS);
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{bin} spawn failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_data.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| format!("{bin} timed out"))?
        .map_err(|e| format!("{bin} wait failed: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{bin} exited {}: {}", output.status, stderr.trim()));
    }
    Ok(())
}

/// Normalizes key chords like `"Control+a"` or `"Ctrl+Shift+T"` into xdotool chord syntax.
pub fn normalize_xdotool_key(raw: &str) -> String {
    raw.split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|part| {
            let lower = part.to_ascii_lowercase();
            for &(alias, canonical) in XDOTOOL_KEY_MAP {
                if alias == lower {
                    return canonical.to_string();
                }
            }
            part.to_string()
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Fallback CLI window enumeration (`wmctrl -lGp`) when AT-SPI2 returns no windows.
pub async fn list_windows_cli() -> Vec<DesktopWindowInfo> {
    if binary_exists("wmctrl")
        && let Ok(out) = run_cmd_capture("wmctrl", &["-lGp"]).await
    {
        let mut wins = Vec::new();
        for line in out.lines() {
            // Format: <wid> <desktop> <pid> <x> <y> <w> <h> <host> <title...>
            let mut parts = line.split_whitespace();
            let (Some(_wid), Some(_desk), Some(pid_s), Some(xs), Some(ys), Some(ws), Some(hs), Some(host)) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) else {
                continue;
            };
            let title: String = parts.collect::<Vec<_>>().join(" ");
            let bbox = match (
                xs.parse::<i32>(),
                ys.parse::<i32>(),
                ws.parse::<i32>(),
                hs.parse::<i32>(),
            ) {
                (Ok(x), Ok(y), Ok(width), Ok(height)) => Some(DesktopBBox {
                    x,
                    y,
                    width,
                    height,
                }),
                _ => None,
            };
            wins.push(DesktopWindowInfo {
                app_name: host.to_string(),
                title,
                pid: pid_s.parse::<u32>().ok(),
                bus_name: None,
                object_path: None,
                active: false,
                bbox: bbox.filter(|b| b.is_valid()),
            });
        }
        return wins;
    }
    Vec::new()
}

pub async fn click_at_xy(x: i32, y: i32, button: &str, double_click: bool) -> Result<String> {
    let btn_num = match button.trim().to_ascii_lowercase().as_str() {
        "right" => "3",
        "middle" => "2",
        _ => "1",
    };
    let xs = x.to_string();
    let ys = y.to_string();
    if binary_exists("xdotool") {
        let mut args: Vec<&str> = vec!["mousemove", "--sync", &xs, &ys, "click"];
        if double_click {
            args.extend(["--repeat", "2", "--delay", "60"]);
        }
        args.push(btn_num);
        run_cmd_capture("xdotool", &args)
            .await
            .map_err(|e| ZenkoError::Tool(format!("desktop click failed: {e}")))?;
        return Ok(format!(
            "xdotool {}-clicked ({x}, {y}){}",
            button,
            match double_click {
                true => " x2",
                false => "",
            }
        ));
    }
    if binary_exists("ydotool") {
        run_cmd_capture("ydotool", &["mousemove", "--absolute", "-x", &xs, "-y", &ys])
            .await
            .map_err(|e| ZenkoError::Tool(format!("ydotool mousemove failed: {e}")))?;
        let code = match btn_num {
            "3" => "0xC1",
            "2" => "0xC2",
            _ => "0xC0",
        };
        let clicks = match double_click {
            true => 2,
            false => 1,
        };
        for _ in 0..clicks {
            run_cmd_capture("ydotool", &["click", code])
                .await
                .map_err(|e| ZenkoError::Tool(format!("ydotool click failed: {e}")))?;
        }
        return Ok(format!("ydotool {button}-clicked ({x}, {y})"));
    }
    Err(ZenkoError::Tool(
        "no Tier-2 pointer backend installed (`xdotool` or `ydotool`)".into(),
    ))
}

pub async fn type_text_cli(text: &str, submit: bool) -> Result<String> {
    if binary_exists("wtype") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        run_cmd_capture("wtype", &["--", text])
            .await
            .map_err(|e| ZenkoError::Tool(format!("wtype failed: {e}")))?;
        if submit {
            let _ = run_cmd_capture("wtype", &["-k", "Return"]).await;
        }
        return Ok(format!("wtype typed {} chars", text.chars().count()));
    }
    if binary_exists("xdotool") {
        run_cmd_capture("xdotool", &["type", "--clearmodifiers", "--delay", "12", "--", text])
            .await
            .map_err(|e| ZenkoError::Tool(format!("xdotool type failed: {e}")))?;
        if submit {
            let _ = run_cmd_capture("xdotool", &["key", "--clearmodifiers", "Return"]).await;
        }
        return Ok(format!("xdotool typed {} chars", text.chars().count()));
    }
    if binary_exists("ydotool") {
        run_cmd_capture("ydotool", &["type", "--", text])
            .await
            .map_err(|e| ZenkoError::Tool(format!("ydotool type failed: {e}")))?;
        return Ok(format!("ydotool typed {} chars", text.chars().count()));
    }
    Err(ZenkoError::Tool(
        "no keyboard typing backend installed (`wtype`, `xdotool`, or `ydotool`)".into(),
    ))
}

pub async fn press_key_cli(key: &str) -> Result<String> {
    let chord = normalize_xdotool_key(key);
    if binary_exists("xdotool") {
        run_cmd_capture("xdotool", &["key", "--clearmodifiers", &chord])
            .await
            .map_err(|e| ZenkoError::Tool(format!("xdotool key `{chord}` failed: {e}")))?;
        return Ok(format!("xdotool pressed `{chord}`"));
    }
    if binary_exists("wtype") && !chord.contains('+') {
        run_cmd_capture("wtype", &["-k", &chord])
            .await
            .map_err(|e| ZenkoError::Tool(format!("wtype key `{chord}` failed: {e}")))?;
        return Ok(format!("wtype pressed `{chord}`"));
    }
    Err(ZenkoError::Tool(
        "no keyboard chord backend installed (`xdotool` or `wtype`)".into(),
    ))
}

pub async fn scroll_at_xy(
    coords: Option<(i32, i32)>,
    direction: &str,
    clicks: u32,
) -> Result<String> {
    let btn = match direction.trim().to_ascii_lowercase().as_str() {
        "up" => "4",
        "left" => "6",
        "right" => "7",
        _ => "5",
    };
    let repeat = clicks.clamp(1, 30).to_string();
    if binary_exists("xdotool") {
        if let Some((x, y)) = coords {
            let xs = x.to_string();
            let ys = y.to_string();
            let _ = run_cmd_capture("xdotool", &["mousemove", "--sync", &xs, &ys]).await;
        }
        run_cmd_capture("xdotool", &["click", "--repeat", &repeat, "--delay", "25", btn])
            .await
            .map_err(|e| ZenkoError::Tool(format!("xdotool scroll failed: {e}")))?;
        return Ok(format!("scrolled {direction} x{repeat}"));
    }
    Err(ZenkoError::Tool(
        "no scroll backend installed (`xdotool`)".into(),
    ))
}

pub async fn focus_window_cli(query: &str) -> Result<String> {
    if binary_exists("wmctrl") && run_cmd_capture("wmctrl", &["-a", query]).await.is_ok() {
        return Ok(format!("wmctrl focused window matching `{query}`"));
    }
    if binary_exists("xdotool") {
        let ids = run_cmd_capture("xdotool", &["search", "--name", query])
            .await
            .map_err(|e| ZenkoError::Tool(format!("no window matching `{query}`: {e}")))?;
        if let Some(first_id) = ids.lines().find(|l| !l.trim().is_empty()) {
            run_cmd_capture("xdotool", &["windowactivate", "--sync", first_id.trim()])
                .await
                .map_err(|e| ZenkoError::Tool(format!("xdotool focus failed: {e}")))?;
            return Ok(format!("xdotool activated window `{first_id}` (`{query}`)"));
        }
    }
    Err(ZenkoError::Tool(format!(
        "could not focus window matching `{query}` via wmctrl/xdotool"
    )))
}

pub async fn clipboard_read() -> Result<String> {
    let candidates: &[(&str, &[&str])] = &[
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-o", "-selection", "clipboard"]),
        ("xsel", &["-ob"]),
        ("pbpaste", &[]),
    ];
    let mut last_err = String::new();
    for &(bin, args) in candidates {
        if !binary_exists(bin) {
            continue;
        }
        match run_cmd_capture(bin, args).await {
            Ok(text) => return Ok(text),
            Err(e) => last_err = e,
        }
    }
    Err(ZenkoError::Tool(format!(
        "clipboard read failed (install wl-clipboard/xclip/xsel): {last_err}"
    )))
}

pub async fn clipboard_write(text: &str) -> Result<String> {
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-i", "-selection", "clipboard"]),
        ("xsel", &["-ib"]),
        ("pbcopy", &[]),
    ];
    let mut last_err = String::new();
    for &(bin, args) in candidates {
        if !binary_exists(bin) {
            continue;
        }
        match run_cmd_with_stdin(bin, args, text).await {
            Ok(()) => {
                return Ok(format!(
                    "wrote {} bytes to system clipboard via {bin}",
                    text.len()
                ));
            }
            Err(e) => last_err = e,
        }
    }
    Err(ZenkoError::Tool(format!(
        "clipboard write failed (install wl-clipboard/xclip/xsel): {last_err}"
    )))
}
