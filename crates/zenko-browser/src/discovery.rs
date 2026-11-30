//! Declarative Chromium / Chrome / Brave / Edge / Playwright binary discovery (zero hardcoding).
//! Prefers ultra-lean `chrome-headless-shell` in `Headless` mode and full GUI Chromium in `Gui` mode.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zenko_core::{
    BrowserConfig, BrowserDisplayMode, ZBROWSER_BACKEND_CDP, ZBROWSER_BACKEND_LIGHTPANDA,
    ZBROWSER_BACKEND_MOLI, ZBROWSER_BACKEND_OBSCURA, ZBROWSER_BACKEND_WEBKIT,
    ZBROWSER_CHROMIUM_BINARIES, ZBROWSER_CHROMIUM_MACOS_PATHS, ZBROWSER_DEVTOOLS_ACTIVE_PORT_DIRS,
    ZBROWSER_LIGHTPANDA_BINARIES, ZBROWSER_MOLI_BINARIES, ZBROWSER_OBSCURA_BINARIES,
    ZBROWSER_PLAYWRIGHT_CACHE_REL, ZBROWSER_WEBKIT_SIDECAR_BINARY, ZBROWSER_WEBKIT_SO_CANDIDATES,
    ZBROWSER_XVFB_BINARY, expand_tilde,
};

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
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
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

/// Reports which rendering engines are ready on the current machine (`moli`, `obscura`, `lightpanda`, `cdp`, `webkit`).
pub fn discover_available_backends(cfg: &BrowserConfig, mode: BrowserDisplayMode) -> Vec<String> {
    let mut out = Vec::new();
    if discover_moli_binary().is_some() {
        out.push(ZBROWSER_BACKEND_MOLI.to_string());
    }
    if discover_obscura_binary().is_some() {
        out.push(ZBROWSER_BACKEND_OBSCURA.to_string());
    }
    if discover_lightpanda_binary().is_some() {
        out.push(ZBROWSER_BACKEND_LIGHTPANDA.to_string());
    }
    if !cfg.cdp_url.trim().is_empty()
        || discover_running_cdp_endpoint().is_some()
        || discover_chromium_binary(&cfg.binary_path, mode).is_some()
    {
        out.push(ZBROWSER_BACKEND_CDP.to_string());
    }
    if discover_webkit_sidecar().is_some() && is_webkit_lib_installed() {
        out.push(ZBROWSER_BACKEND_WEBKIT.to_string());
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
