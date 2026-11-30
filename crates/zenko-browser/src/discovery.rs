//! Declarative Chromium / Chrome / Brave / Edge / Playwright binary discovery (zero hardcoding).
//! Prefers ultra-lean `chrome-headless-shell` in `Headless` mode and full GUI Chromium in `Gui` mode.

use std::path::{Path, PathBuf};
use zenko_core::{
    BrowserDisplayMode, ZBROWSER_CHROMIUM_BINARIES, ZBROWSER_CHROMIUM_MACOS_PATHS,
    ZBROWSER_PLAYWRIGHT_CACHE_REL, expand_tilde,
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
