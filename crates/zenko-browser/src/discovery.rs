//! Declarative Chromium / Chrome / Brave / Edge / Playwright binary discovery (zero hardcoding).
//! Prefers ultra-lean `chrome-headless-shell` in `Headless` mode and full GUI Chromium in `Gui` mode.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zenko_core::{
    BrowserBackendKind, BrowserConfig, BrowserDisplayMode, ZBROWSER_BACKEND_BRAVE,
    ZBROWSER_BACKEND_CDP, ZBROWSER_BACKEND_EDGE, ZBROWSER_BACKEND_FIREFOX,
    ZBROWSER_BACKEND_HELIUM, ZBROWSER_BACKEND_LIGHTPANDA, ZBROWSER_BACKEND_MOLI,
    ZBROWSER_BACKEND_OBSCURA, ZBROWSER_BACKEND_SAFARI, ZBROWSER_BACKEND_VIVALDI,
    ZBROWSER_BACKEND_WEBKIT, ZBROWSER_BRAVE_BINARIES, ZBROWSER_BRAVE_MACOS_PATHS,
    ZBROWSER_CHROMIUM_BINARIES, ZBROWSER_CHROMIUM_LINUX_EXTRA_PATHS,
    ZBROWSER_CHROMIUM_MACOS_PATHS, ZBROWSER_DEVTOOLS_ACTIVE_PORT_DIRS,
    ZBROWSER_EDGE_BINARIES, ZBROWSER_EDGE_MACOS_PATHS, ZBROWSER_FIREFOX_BINARIES,
    ZBROWSER_FIREFOX_LINUX_EXTRA_PATHS, ZBROWSER_FIREFOX_MACOS_PATHS, ZBROWSER_HELIUM_BINARIES,
    ZBROWSER_HELIUM_MACOS_PATHS,
    ZBROWSER_LIGHTPANDA_BINARIES, ZBROWSER_MOLI_BINARIES, ZBROWSER_OBSCURA_BINARIES,
    ZBROWSER_PLAYWRIGHT_CACHE_REL, ZBROWSER_SAFARI_MACOS_PATHS, ZBROWSER_VIVALDI_BINARIES,
    ZBROWSER_VIVALDI_MACOS_PATHS, ZBROWSER_WAYLAND_SOCKET_CANDIDATES,
    ZBROWSER_DESKTOP_BINARY, ZBROWSER_IPC_SOCKET_NAME, ZBROWSER_WEBKIT_SIDECAR_BINARY,
    ZBROWSER_WEBKIT_SO_CANDIDATES, ZBROWSER_X11_DISPLAY_CANDIDATES, ZBROWSER_XVFB_BINARY,
    expand_tilde,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopDisplayTarget {
    /// Active desktop display is already reachable via inherited `WAYLAND_DISPLAY` or `DISPLAY`.
    Inherited,
    /// Reachable Wayland socket discovered on disk when the process lacked display env vars.
    Wayland(String),
    /// Reachable X11 display discovered on disk when the process lacked display env vars.
    X11(String),
}

#[derive(Debug, Clone)]
pub struct DiscoveredBrowser {
    pub path: PathBuf,
    pub is_headless_shell: bool,
}

/// Discovers the best Chromium-compatible binary on disk for the requested `BrowserDisplayMode`.
pub fn discover_chromium_binary(
    override_path: &str,
    mode: BrowserDisplayMode,
) -> Option<DiscoveredBrowser> {
    let trimmed = override_path.trim();
    if !trimmed.is_empty() {
        let p = expand_tilde(trimmed);
        if is_executable_file(&p) {
            let is_shell = p
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains("headless-shell"));
            return Some(DiscoveredBrowser {
                path: p,
                is_headless_shell: is_shell,
            });
        }
    }

    // In Headless mode, prefer Playwright's featherweight `chrome-headless-shell` if installed.
    if mode == BrowserDisplayMode::Headless
        && let Some(shell) = find_playwright_binary(true)
    {
        return Some(DiscoveredBrowser {
            path: shell,
            is_headless_shell: true,
        });
    }

    // Search system PATH across declarative `ZBROWSER_CHROMIUM_BINARIES`.
    if let Ok(path_var) = std::env::var("PATH") {
        for bin in ZBROWSER_CHROMIUM_BINARIES {
            for dir in std::env::split_paths(&path_var) {
                let cand = dir.join(bin);
                if is_executable_file(&cand) {
                    return Some(DiscoveredBrowser {
                        path: cand,
                        is_headless_shell: false,
                    });
                }
            }
        }
    }

    // Search standard Linux Chrome/Chromium/Flatpak/Snap locations before falling back to
    // Playwright's "Chrome for Testing" binary (real system Chrome is preferred in GUI mode).
    for linux_path in ZBROWSER_CHROMIUM_LINUX_EXTRA_PATHS {
        let p = PathBuf::from(linux_path);
        if is_executable_file(&p) {
            return Some(DiscoveredBrowser {
                path: p,
                is_headless_shell: false,
            });
        }
    }
    if let Some(home) = dirs::home_dir() {
        for user_rel in [
            ".local/share/flatpak/exports/bin/com.google.Chrome",
            ".local/share/flatpak/exports/bin/org.chromium.Chromium",
            ".local/share/flatpak/exports/bin/com.brave.Browser",
        ] {
            let p = home.join(user_rel);
            if is_executable_file(&p) {
                return Some(DiscoveredBrowser {
                    path: p,
                    is_headless_shell: false,
                });
            }
        }
    }

    // Search macOS standard application bundle locations.
    for mac_path in ZBROWSER_CHROMIUM_MACOS_PATHS {
        let p = PathBuf::from(mac_path);
        if is_executable_file(&p) {
            return Some(DiscoveredBrowser {
                path: p,
                is_headless_shell: false,
            });
        }
    }

    // Search Playwright cached full Chromium (works for both GUI and Headless!).
    if let Some(full) = find_playwright_binary(false) {
        return Some(DiscoveredBrowser {
            path: full,
            is_headless_shell: false,
        });
    }

    // Last fallback for Headless: headless-shell if not already checked.
    if mode != BrowserDisplayMode::Gui
        && let Some(shell) = find_playwright_binary(true)
    {
        return Some(DiscoveredBrowser {
            path: shell,
            is_headless_shell: true,
        });
    }

    None
}

fn find_playwright_binary(headless_shell: bool) -> Option<PathBuf> {
    let cache_dir = dirs::home_dir()?.join(ZBROWSER_PLAYWRIGHT_CACHE_REL);
    let entries = std::fs::read_dir(&cache_dir).ok()?;
    let mut dirs_found: Vec<PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            match headless_shell {
                true => name.starts_with("chromium_headless_shell-"),
                false => name.starts_with("chromium-"),
            }
        })
        .collect();
    // Pick highest revision first deterministically
    dirs_found.sort();
    dirs_found.reverse();

    let rel_candidates: &[&str] = match headless_shell {
        true => &[
            "chrome-headless-shell-linux64/chrome-headless-shell",
            "chrome-linux/headless_shell",
            "chrome-headless-shell-mac-arm64/chrome-headless-shell",
            "chrome-headless-shell-mac-x64/chrome-headless-shell",
        ],
        false => &[
            "chrome-linux64/chrome",
            "chrome-linux/chrome",
            "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
            "chrome-mac/Chromium.app/Contents/MacOS/Chromium",
        ],
    };

    for base in dirs_found {
        for rel in rel_candidates {
            let cand = base.join(rel);
            if is_executable_file(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
        // Reject Ubuntu/Debian snap-installer placeholder shell stubs (e.g. `/usr/bin/firefox`).
        if meta.len() < 4_096
            && let Ok(head) = std::fs::read(path)
            && head.starts_with(b"#!")
        {
            let text = String::from_utf8_lossy(&head);
            if text.contains("snap install") || text.contains("requires the") && text.contains("snap")
            {
                return false;
            }
        }
        true
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Discovers a specific user-selected Chromium-family browser (`helium`, `brave`, `vivaldi`, `edge`)
/// or falls back to general Chromium discovery for `cdp`.
pub fn discover_named_chromium_binary(
    kind: BrowserBackendKind,
    override_path: &str,
    mode: BrowserDisplayMode,
) -> Option<DiscoveredBrowser> {
    let (bins, mac_paths): (&[&str], &[&str]) = match kind {
        BrowserBackendKind::Helium => (ZBROWSER_HELIUM_BINARIES, ZBROWSER_HELIUM_MACOS_PATHS),
        BrowserBackendKind::Brave => (ZBROWSER_BRAVE_BINARIES, ZBROWSER_BRAVE_MACOS_PATHS),
        BrowserBackendKind::Vivaldi => (ZBROWSER_VIVALDI_BINARIES, ZBROWSER_VIVALDI_MACOS_PATHS),
        BrowserBackendKind::Edge => (ZBROWSER_EDGE_BINARIES, ZBROWSER_EDGE_MACOS_PATHS),
        _ => return discover_chromium_binary(override_path, mode),
    };

    for bin in bins {
        if let Some(p) = find_in_path(bin) {
            return Some(DiscoveredBrowser {
                path: p,
                is_headless_shell: false,
            });
        }
        if let Some(home) = dirs::home_dir() {
            for rel in [".local/bin", ".cargo/bin"] {
                let cand = home.join(rel).join(bin);
                if is_executable_file(&cand) {
                    return Some(DiscoveredBrowser {
                        path: cand,
                        is_headless_shell: false,
                    });
                }
            }
        }
        for opt_dir in ["/opt/helium", "/usr/local/bin"] {
            let cand = PathBuf::from(opt_dir).join(bin);
            if is_executable_file(&cand) {
                return Some(DiscoveredBrowser {
                    path: cand,
                    is_headless_shell: false,
                });
            }
        }
    }
    for mac in mac_paths {
        let p = PathBuf::from(mac);
        if is_executable_file(&p) {
            return Some(DiscoveredBrowser {
                path: p,
                is_headless_shell: false,
            });
        }
    }
    None
}

/// Discovers a real Firefox / Firefox ESR / LibreWolf / Zen binary (ignoring Ubuntu snap stubs).
pub fn discover_firefox_binary(override_path: &str) -> Option<PathBuf> {
    let trimmed = override_path.trim();
    if !trimmed.is_empty() {
        let p = expand_tilde(trimmed);
        let lower = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if (lower.contains("firefox")
            || lower.contains("librewolf")
            || lower.contains("zen")
            || lower.contains("waterfox"))
            && is_executable_file(&p)
        {
            return Some(p);
        }
    }
    for bin in ZBROWSER_FIREFOX_BINARIES {
        if let Some(p) = find_in_path(bin) {
            return Some(p);
        }
    }
    for extra in ZBROWSER_FIREFOX_LINUX_EXTRA_PATHS {
        let p = PathBuf::from(extra);
        if is_executable_file(&p) {
            return Some(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        for user_rel in [
            ".local/share/flatpak/exports/bin/org.mozilla.firefox",
            ".local/share/flatpak/exports/bin/io.gitlab.librewolf-community",
            ".local/share/flatpak/exports/bin/app.zen_browser.zen",
        ] {
            let p = home.join(user_rel);
            if is_executable_file(&p) {
                return Some(p);
            }
        }
    }
    for mac in ZBROWSER_FIREFOX_MACOS_PATHS {
        let p = PathBuf::from(mac);
        if is_executable_file(&p) {
            return Some(p);
        }
    }
    None
}

/// Discovers Safari on macOS (returns `None` cleanly on Linux/Windows).
pub fn discover_safari_binary() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    ZBROWSER_SAFARI_MACOS_PATHS
        .iter()
        .map(PathBuf::from)
        .find(|p| is_executable_file(p))
}

#[cfg(target_os = "linux")]
fn linux_runtime_dir() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("XDG_RUNTIME_DIR")
        && !v.trim().is_empty()
    {
        return Some(PathBuf::from(v));
    }
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let uid = status.lines().find_map(|line| {
        let rest = line.strip_prefix("Uid:")?;
        rest.split_whitespace().next()?.parse::<u32>().ok()
    })?;
    Some(PathBuf::from(format!("/run/user/{uid}")))
}

fn wayland_socket_reachable(sock: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        let p = Path::new(sock);
        if p.is_absolute() {
            return p.exists();
        }
        linux_runtime_dir().is_some_and(|dir| dir.join(sock).exists())
    }
    #[cfg(not(target_os = "linux"))]
    {
        !sock.is_empty()
    }
}

fn x11_display_reachable(disp: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        match disp.strip_prefix(':') {
            Some(rest) => {
                let num = rest.split('.').next().unwrap_or("");
                !num.is_empty() && PathBuf::from(format!("/tmp/.X11-unix/X{num}")).exists()
            }
            None => !disp.trim().is_empty(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        !disp.is_empty()
    }
}

/// Detects whether a reachable desktop display (Wayland or X11) exists on the host, either
/// inherited via environment variables or discoverable on Linux runtime socket paths.
pub fn detect_desktop_display() -> Option<DesktopDisplayTarget> {
    let has_wayland = std::env::var("WAYLAND_DISPLAY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty() && wayland_socket_reachable(v.trim()));
    if has_wayland {
        return Some(DesktopDisplayTarget::Inherited);
    }
    let has_x11 = std::env::var("DISPLAY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty() && x11_display_reachable(v.trim()));
    if has_x11 {
        return Some(DesktopDisplayTarget::Inherited);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(runtime_dir) = linux_runtime_dir() {
            for sock in ZBROWSER_WAYLAND_SOCKET_CANDIDATES {
                if runtime_dir.join(sock).exists() {
                    return Some(DesktopDisplayTarget::Wayland((*sock).to_string()));
                }
            }
        }
        for num in ZBROWSER_X11_DISPLAY_CANDIDATES {
            if PathBuf::from(format!("/tmp/.X11-unix/X{num}")).exists() {
                return Some(DesktopDisplayTarget::X11(format!(":{num}")));
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Detects a reachable X11 or XWayland display (`DISPLAY` env var or `/tmp/.X11-unix/X*`).
/// On Wayland desktops with XWayland (`:0`), running `zenko-webkit` with `GDK_BACKEND=x11`
/// enables crash-free `GtkOffscreenWindow` headless rendering (zero `Xvfb`) AND instant
/// in-place `Headless <-> GUI` reparenting on WebKit2GTK 2.52+.
pub fn detect_x11_display() -> Option<String> {
    if let Ok(v) = std::env::var("DISPLAY") {
        let trimmed = v.trim();
        if !trimmed.is_empty() && x11_display_reachable(trimmed) {
            return Some(trimmed.to_string());
        }
    }
    #[cfg(target_os = "linux")]
    {
        for num in ZBROWSER_X11_DISPLAY_CANDIDATES {
            if PathBuf::from(format!("/tmp/.X11-unix/X{num}")).exists() {
                return Some(format!(":{num}"));
            }
        }
    }
    None
}

/// Returns `true` when an active desktop Wayland or X11 display is reachable.
pub fn has_desktop_display() -> bool {
    detect_desktop_display().is_some()
}

/// Returns `true` when Zenko's native `zenko-webkit` browser is ready for the requested display mode.
pub fn is_webkit_ready(mode: BrowserDisplayMode) -> bool {
    if discover_webkit_sidecar().is_none() || !is_webkit_lib_installed() {
        return false;
    }
    match mode {
        BrowserDisplayMode::Gui => true,
        BrowserDisplayMode::Headless => {
            detect_x11_display().is_some() || discover_xvfb_binary().is_some()
        }
        BrowserDisplayMode::Attach => false,
    }
}

/// Discovers the standalone desktop `zenko-browser` binary next to the current executable,
/// in `~/.local/bin`, or on `PATH` (falling back to `zenko-webkit`).
pub fn discover_desktop_browser_binary() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(ZBROWSER_DESKTOP_BINARY);
        if is_executable_file(&sibling) {
            return Some(sibling);
        }
        if dir.file_name().and_then(|n| n.to_str()) == Some("deps")
            && let Some(parent) = dir.parent()
        {
            let up = parent.join(ZBROWSER_DESKTOP_BINARY);
            if is_executable_file(&up) {
                return Some(up);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let local_bin = home.join(".local").join("bin").join(ZBROWSER_DESKTOP_BINARY);
        if is_executable_file(&local_bin) {
            return Some(local_bin);
        }
    }
    find_in_path(ZBROWSER_DESKTOP_BINARY).or_else(discover_webkit_sidecar)
}

/// Returns the standalone desktop browser UNIX socket path if present on disk.
pub fn browser_ipc_socket_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_IPC_SOCKET_NAME)
}

/// Discovers the native `zenko-webkit` Linux sidecar binary next to the current executable,
/// in Cargo's `target/{debug,release}` parent (for tests), or on `PATH`.
pub fn discover_webkit_sidecar() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(ZBROWSER_WEBKIT_SIDECAR_BINARY);
        if is_executable_file(&sibling) {
            return Some(sibling);
        }
        // When invoked from `target/debug/deps/<test-bin>`, check `target/debug/zenko-webkit`.
        if dir.file_name().and_then(|n| n.to_str()) == Some("deps")
            && let Some(parent) = dir.parent()
        {
            let up = parent.join(ZBROWSER_WEBKIT_SIDECAR_BINARY);
            if is_executable_file(&up) {
                return Some(up);
            }
        }
    }
    find_in_path(ZBROWSER_WEBKIT_SIDECAR_BINARY)
}

/// Discovers `Xvfb` on `PATH` or standard Linux X11 paths for isolated headless WebKit rendering.
pub fn discover_xvfb_binary() -> Option<PathBuf> {
    find_in_path(ZBROWSER_XVFB_BINARY).or_else(|| {
        ["/usr/bin/Xvfb", "/usr/local/bin/Xvfb"]
            .iter()
            .map(PathBuf::from)
            .find(|p| is_executable_file(p))
    })
}

/// Fast non-executing check whether `libwebkit2gtk-4.1` is installed on this Linux host.
pub fn is_webkit_lib_installed() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    const LIB_DIRS: &[&str] = &[
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/lib64",
        "/usr/lib",
        "/usr/local/lib",
    ];
    for dir in LIB_DIRS {
        for so in ZBROWSER_WEBKIT_SO_CANDIDATES {
            if Path::new(dir).join(so).exists() {
                return true;
            }
        }
    }
    false
}

/// Discovers the Rust structure-first `moli` headless browser binary on `PATH`, `~/.local/bin`, or `~/.cargo/bin`.
pub fn discover_moli_binary() -> Option<PathBuf> {
    for bin in ZBROWSER_MOLI_BINARIES {
        if let Some(p) = find_in_path(bin) {
            return Some(p);
        }
        if let Some(home) = dirs::home_dir() {
            for rel in [".local/bin", ".cargo/bin"] {
                let cand = home.join(rel).join(bin);
                if is_executable_file(&cand) {
                    return Some(cand);
                }
            }
        }
        let usr_local = PathBuf::from("/usr/local/bin").join(bin);
        if is_executable_file(&usr_local) {
            return Some(usr_local);
        }
    }
    None
}

/// Discovers the lightweight Rust V8 `obscura` headless CDP browser on `PATH`, `~/.local/bin`, or `~/.cargo/bin`.
pub fn discover_obscura_binary() -> Option<PathBuf> {
    for bin in ZBROWSER_OBSCURA_BINARIES {
        if let Some(p) = find_in_path(bin) {
            return Some(p);
        }
        if let Some(home) = dirs::home_dir() {
            for rel in [".local/bin", ".cargo/bin"] {
                let cand = home.join(rel).join(bin);
                if is_executable_file(&cand) {
                    return Some(cand);
                }
            }
        }
        let usr_local = PathBuf::from("/usr/local/bin").join(bin);
        if is_executable_file(&usr_local) {
            return Some(usr_local);
        }
    }
    None
}

/// Discovers the ultra-fast zero-paint `lightpanda` binary on `PATH` or `~/.local/bin`.
pub fn discover_lightpanda_binary() -> Option<PathBuf> {
    for bin in ZBROWSER_LIGHTPANDA_BINARIES {
        if let Some(p) = find_in_path(bin) {
            return Some(p);
        }
        if let Some(home) = dirs::home_dir() {
            let local = home.join(".local/bin").join(bin);
            if is_executable_file(&local) {
                return Some(local);
            }
        }
        let usr_local = PathBuf::from("/usr/local/bin").join(bin);
        if is_executable_file(&usr_local) {
            return Some(usr_local);
        }
    }
    None
}

/// Auto-discovers a live local Chrome/Chromium/Brave/Edge remote-debugging port from
/// `DevToolsActivePort` files (BYOC / `attach` mode without manual URL configuration).
pub fn discover_running_cdp_endpoint() -> Option<String> {
    let home = dirs::home_dir()?;
    for rel in ZBROWSER_DEVTOOLS_ACTIVE_PORT_DIRS {
        let port_file = home.join(rel).join("DevToolsActivePort");
        let Ok(raw) = std::fs::read_to_string(&port_file) else {
            continue;
        };
        let Some(port) = raw
            .lines()
            .next()
            .and_then(|l| l.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
        else {
            continue;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
            return Some(format!("http://127.0.0.1:{port}"));
        }
    }
    None
}

/// Reports which rendering engines & browsers are ready on the current machine.
pub fn discover_available_backends(cfg: &BrowserConfig, mode: BrowserDisplayMode) -> Vec<String> {
    let mut out = Vec::new();
    if is_webkit_ready(mode) {
        out.push(ZBROWSER_BACKEND_WEBKIT.to_string());
    }
    if discover_firefox_binary(&cfg.binary_path).is_some() {
        out.push(ZBROWSER_BACKEND_FIREFOX.to_string());
    }
    if discover_named_chromium_binary(BrowserBackendKind::Helium, "", mode).is_some() {
        out.push(ZBROWSER_BACKEND_HELIUM.to_string());
    }
    if discover_safari_binary().is_some() {
        out.push(ZBROWSER_BACKEND_SAFARI.to_string());
    }
    if discover_named_chromium_binary(BrowserBackendKind::Brave, "", mode).is_some() {
        out.push(ZBROWSER_BACKEND_BRAVE.to_string());
    }
    if discover_named_chromium_binary(BrowserBackendKind::Vivaldi, "", mode).is_some() {
        out.push(ZBROWSER_BACKEND_VIVALDI.to_string());
    }
    if discover_named_chromium_binary(BrowserBackendKind::Edge, "", mode).is_some() {
        out.push(ZBROWSER_BACKEND_EDGE.to_string());
    }
    if !cfg.cdp_url.trim().is_empty()
        || discover_running_cdp_endpoint().is_some()
        || discover_chromium_binary(&cfg.binary_path, mode).is_some()
    {
        out.push(ZBROWSER_BACKEND_CDP.to_string());
    }
    if discover_moli_binary().is_some() {
        out.push(ZBROWSER_BACKEND_MOLI.to_string());
    }
    if discover_obscura_binary().is_some() {
        out.push(ZBROWSER_BACKEND_OBSCURA.to_string());
    }
    if discover_lightpanda_binary().is_some() {
        out.push(ZBROWSER_BACKEND_LIGHTPANDA.to_string());
    }
    out
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var("PATH").ok()?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if is_executable_file(&cand) {
            return Some(cand);
        }
    }
    None
}
