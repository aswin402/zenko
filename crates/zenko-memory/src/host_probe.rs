//! Deterministic, zero-regex OS/XDG Host Environment Probe (`zenko://host/`).
//!
//! Discovers machine specs, installed GUI/CLI apps (Freedesktop `.desktop` + `mimeapps.list`
//! on Linux, `/Applications` on macOS, `$PATH` curated toolchains cross-platform), and
//! verified XDG/standard user directories in milliseconds with zero LLM calls.

use crate::sqlite::SqliteStore;
use chrono::Utc;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use zenko_core::{
    HOST_COMPANION_CLI_SUFFIXES, HOST_CURATED_TOOLCHAINS, HOST_DEFAULT_LIST_LIMIT,
    HOST_DESKTOP_CATEGORY_MAP, HOST_MAX_APPS, HOST_MIME_CATEGORY_MAP, HOST_PROBE_TTL_SECS,
    HOST_XDG_USER_DIR_MAP, HostApp, HostAppCategory, HostDirBookmark, HostDirSource,
    HostDirTrustTier, HostProfile, HostSnapshot, HostToolchain, Result,
};

const GPU_PCI_VENDORS: &[(&str, &str)] = &[
    ("0x10de", "NVIDIA"),
    ("0x1002", "AMD"),
    ("0x8086", "Intel"),
    ("0x1af4", "VirtIO"),
    ("0x1414", "Hyper-V"),
    ("0x15ad", "VMware"),
];

const PACKAGE_MANAGER_CANDIDATES: &[&str] = &[
    "pacman", "apt", "dnf", "zypper", "apk", "brew", "nix", "winget", "choco",
];

const CLIPBOARD_CANDIDATES: &[&str] = &["wl-copy", "xclip", "xsel", "pbcopy", "clip.exe"];
const MEDIA_CONTROL_CANDIDATES: &[&str] = &["playerctl", "mpc", "osascript"];

/// Curated desktop/media CLI fallbacks registered when present on `$PATH` and not already
/// discovered via `.desktop` files: `(binary, label, category, is_gui)`.
const FALLBACK_MEDIA_AND_DESKTOP_BINS: &[(&str, &str, HostAppCategory, bool)] = &[
    ("mpv", "mpv Media Player", HostAppCategory::Music, true),
    ("vlc", "VLC Media Player", HostAppCategory::Video, true),
    ("loupe", "Loupe Image Viewer", HostAppCategory::ImageViewer, true),
    ("imv", "imv Image Viewer", HostAppCategory::ImageViewer, true),
    ("feh", "feh Image Viewer", HostAppCategory::ImageViewer, true),
    ("eog", "Eye of GNOME", HostAppCategory::ImageViewer, true),
    ("sxiv", "sxiv Image Viewer", HostAppCategory::ImageViewer, true),
    ("nsxiv", "nsxiv Image Viewer", HostAppCategory::ImageViewer, true),
    ("gwenview", "Gwenview", HostAppCategory::ImageViewer, true),
    ("ristretto", "Ristretto", HostAppCategory::ImageViewer, true),
    ("spotify", "Spotify", HostAppCategory::Music, true),
    ("rhythmbox", "Rhythmbox", HostAppCategory::Music, true),
    ("audacious", "Audacious", HostAppCategory::Music, true),
    ("xdg-open", "System Default Opener (xdg-open)", HostAppCategory::Utility, true),
    ("code", "Visual Studio Code", HostAppCategory::Editor, true),
    ("nvim", "Neovim", HostAppCategory::Editor, false),
];

const STANDARD_HOME_SUBDIRS: &[(&str, &str, &str, &str)] = &[
    ("music", "Music", "music", "Default user music & audio folder"),
    ("pictures", "Pictures", "pictures", "Default user pictures folder"),
    ("screenshots", "Pictures/Screenshots", "pictures", "User screenshots folder"),
    ("downloads", "Downloads", "downloads", "Default user downloads folder"),
    ("documents", "Documents", "documents", "Default user documents folder"),
    ("videos", "Videos", "videos", "Default user videos folder"),
    ("desktop", "Desktop", "desktop", "Default user desktop folder"),
];

fn path_dirs() -> Vec<PathBuf> {
    zenko_core::augmented_user_path_dirs()
}

pub fn find_binary_on_path(bin: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let trimmed = bin.trim();
    if trimmed.is_empty() {
        return None;
    }
    let as_path = Path::new(trimmed);
    if as_path.is_absolute() {
        return as_path.is_file().then(|| as_path.to_path_buf());
    }
    for dir in dirs {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{trimmed}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

fn read_linux_distro() -> String {
    let Ok(raw) = std::fs::read_to_string("/etc/os-release") else {
        return String::new();
    };
    let mut fallback_name = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("PRETTY_NAME=") {
            return val.trim_matches('"').trim_matches('\'').to_string();
        }
        if let Some(val) = trimmed.strip_prefix("NAME=") {
            fallback_name = val.trim_matches('"').trim_matches('\'').to_string();
        }
    }
    fallback_name
}

fn read_linux_kernel() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn read_linux_total_ram_mb() -> u64 {
    let Ok(raw) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            return kb / 1024;
        }
    }
    0
}

fn read_linux_gpu_summary() -> String {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return String::new();
    };
    let mut vendors = BTreeSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with("card") || name_str.contains('-') {
            continue;
        }
        let vendor_path = entry.path().join("device/vendor");
        if let Ok(raw) = std::fs::read_to_string(vendor_path) {
            let code = raw.trim().to_ascii_lowercase();
            let label = GPU_PCI_VENDORS
                .iter()
                .find(|(k, _)| *k == code)
                .map(|(_, v)| *v)
                .unwrap_or("GPU");
            vendors.insert(label.to_string());
        }
    }
    vendors.into_iter().collect::<Vec<_>>().join(" + ")
}

fn detect_display_server() -> String {
    if cfg!(target_os = "macos") {
        return "quartz".into();
    }
    if cfg!(target_os = "windows") {
        return "win32".into();
    }
    if std::env::var("WAYLAND_DISPLAY")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || std::env::var("XDG_SESSION_TYPE")
            .map(|s| s.trim().eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
    {
        return "wayland".into();
    }
    if std::env::var("DISPLAY")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || std::env::var("XDG_SESSION_TYPE")
            .map(|s| s.trim().eq_ignore_ascii_case("x11"))
            .unwrap_or(false)
    {
        return "x11".into();
    }
    "headless".into()
}

fn detect_audio_stack(path_list: &[PathBuf]) -> String {
    if cfg!(target_os = "macos") {
        return "coreaudio".into();
    }
    if cfg!(target_os = "windows") {
        return "wasapi".into();
    }
    if find_binary_on_path("wpctl", path_list).is_some()
        || find_binary_on_path("pw-cli", path_list).is_some()
    {
        return "pipewire".into();
    }
    if find_binary_on_path("pactl", path_list).is_some() {
        return "pulseaudio".into();
    }
    if find_binary_on_path("aplay", path_list).is_some() {
        return "alsa".into();
    }
    String::new()
}

/// Deterministic, zero-subprocess machine profile probe.
pub fn probe_host_profile() -> HostProfile {
    let dirs = path_dirs();
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);

    let (distro, kernel, total_ram_mb, gpu_summary) = match cfg!(target_os = "linux") {
        true => (
            read_linux_distro(),
            read_linux_kernel(),
            read_linux_total_ram_mb(),
            read_linux_gpu_summary(),
        ),
        false => (std::env::consts::OS.to_string(), String::new(), 0, String::new()),
    };

    let desktop_env = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("DESKTOP_SESSION"))
        .unwrap_or_else(|_| {
            if cfg!(target_os = "macos") {
                "macOS".into()
            } else if cfg!(target_os = "windows") {
                "Windows".into()
            } else {
                String::new()
            }
        });

    let shell = std::env::var("SHELL")
        .or_else(|_| std::env::var("COMSPEC"))
        .ok()
        .and_then(|s| {
            Path::new(&s)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();

    let package_manager = PACKAGE_MANAGER_CANDIDATES
        .iter()
        .find(|b| find_binary_on_path(b, &dirs).is_some())
        .copied()
        .unwrap_or("")
        .to_string();

    let clipboard_tool = CLIPBOARD_CANDIDATES
        .iter()
        .find(|b| find_binary_on_path(b, &dirs).is_some())
        .copied()
        .unwrap_or("")
        .to_string();

    let media_controller = MEDIA_CONTROL_CANDIDATES
        .iter()
        .find(|b| find_binary_on_path(b, &dirs).is_some())
        .copied()
        .unwrap_or("")
        .to_string();

    let mut toolchains = Vec::new();
    for &(name, category) in HOST_CURATED_TOOLCHAINS {
        if let Some(found) = find_binary_on_path(name, &dirs) {
            toolchains.push(HostToolchain {
                name: name.to_string(),
                category: category.to_string(),
                path: found.display().to_string(),
            });
        }
    }

    HostProfile {
        os: std::env::consts::OS.to_string(),
        distro,
        kernel,
        arch: std::env::consts::ARCH.to_string(),
        desktop_env,
        display_server: detect_display_server(),
        audio_stack: detect_audio_stack(&dirs),
        shell,
        package_manager,
        cpu_cores,
        total_ram_mb,
        gpu_summary,
        clipboard_tool,
        media_controller,
        toolchains,
        probed_at: Utc::now(),
    }
}

/// Pure finite-state quote-aware tokenizer for Freedesktop `.desktop` `Exec=` lines (zero regex).
/// Strips Freedesktop field codes (`%u`, `%U`, `%f`, `%F`, `%i`, `%c`, `%k`, etc.) and `env`
/// assignment prefixes so the resulting argv can be safely audited by `ExecPolicy` and spawned.
pub fn parse_desktop_exec_argv(raw_exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in raw_exec.trim().chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match quote {
            Some(q) => {
                if ch == '\\' && q == '"' {
                    escaped = true;
                } else if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '\\' => escaped = true,
                '"' | '\'' => quote = Some(ch),
                c if c.is_whitespace() => {
                    if !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                    }
                }
                _ => current.push(ch),
            },
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    // Strip Freedesktop `%X` placeholder tokens (`%u`, `%U`, `%f`, `%F`, `%i`, `%c`, `%k`, etc.)
    let mut cleaned = Vec::with_capacity(tokens.len());
    for tok in tokens {
        if tok.starts_with('%') && tok.len() == 2 && tok.as_bytes()[1].is_ascii_alphabetic() {
            continue;
        }
        if tok.contains("%u")
            || tok.contains("%U")
            || tok.contains("%f")
            || tok.contains("%F")
        {
            continue;
        }
        cleaned.push(tok);
    }
    cleaned
}

/// Parses `[Default Applications]` from Freedesktop `mimeapps.list` (zero regex).
/// Returns a map: `desktop_id_lowercase -> Vec<mime_type>`.
pub fn parse_mimeapps_defaults(raw: &str) -> HashMap<String, Vec<String>> {
    let mut in_defaults = false;
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_defaults = trimmed.eq_ignore_ascii_case("[Default Applications]");
            continue;
        }
        if !in_defaults {
            continue;
        }
        let Some((mime, desktops)) = trimmed.split_once('=') else {
            continue;
        };
        let mime = mime.trim().to_ascii_lowercase();
        if mime.is_empty() {
            continue;
        }
        for desktop in desktops.split(';') {
            let id = desktop.trim().to_ascii_lowercase();
            if id.is_empty() {
                continue;
            }
            let entry = map.entry(id).or_default();
            if !entry.contains(&mime) {
                entry.push(mime.clone());
            }
        }
    }
    map
}

/// Specificity-ordered category classification:
/// 1. Explicit authoritative `.desktop` primary role categories (`WebBrowser`, `TerminalEmulator`,
///    `FileManager`) take precedence so browsers declaring auxiliary `application/pdf` or `image/*`
///    MIME types first in `MimeType=` are never misclassified as PDF readers or image viewers.
/// 2. Default MIME handlers (`mimeapps.list`) via `HOST_MIME_CATEGORY_MAP`.
/// 3. Remaining `.desktop` `Categories=` via `HOST_DESKTOP_CATEGORY_MAP`.
/// 4. Declared MIME types (prioritizing `x-scheme-handler/http` / `text/html` over auxiliary types).
/// 5. `.desktop` `Keywords=` and `GenericName=`.
fn classify_desktop_category(
    default_mimes: &[String],
    declared_mimes: &[String],
    categories: &[String],
    keywords: &[String],
    generic_name: &str,
) -> HostAppCategory {
    let cat_tokens: Vec<String> = categories
        .iter()
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    for &(authoritative, mapped) in &[
        ("webbrowser", "browser"),
        ("browser", "browser"),
        ("terminalemulator", "terminal"),
        ("filemanager", "file_manager"),
    ] {
        if cat_tokens.iter().any(|c| c == authoritative) {
            return HostAppCategory::parse(mapped);
        }
    }
    for mime in default_mimes {
        let low = mime.to_ascii_lowercase();
        for &(prefix, cat) in HOST_MIME_CATEGORY_MAP {
            if low.starts_with(prefix) {
                return HostAppCategory::parse(cat);
            }
        }
    }
    for &(kw, mapped) in HOST_DESKTOP_CATEGORY_MAP {
        if cat_tokens.iter().any(|c| c == kw) {
            return HostAppCategory::parse(mapped);
        }
    }
    if declared_mimes.iter().any(|m| {
        let low = m.to_ascii_lowercase();
        low.starts_with("x-scheme-handler/http") || low.starts_with("text/html")
    }) {
        return HostAppCategory::Browser;
    }
    for mime in declared_mimes {
        let low = mime.to_ascii_lowercase();
        for &(prefix, cat) in HOST_MIME_CATEGORY_MAP {
            if low.starts_with(prefix) {
                return HostAppCategory::parse(cat);
            }
        }
    }
    let mut extra_tokens: Vec<String> = keywords
        .iter()
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let generic_compact: String = generic_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if !generic_compact.is_empty() {
        extra_tokens.push(generic_compact);
    }
    for word in generic_name.split_whitespace() {
        let w = word.trim().to_ascii_lowercase();
        if !w.is_empty() {
            extra_tokens.push(w);
        }
    }
    for &(kw, mapped) in HOST_DESKTOP_CATEGORY_MAP {
        if extra_tokens.iter().any(|t| t == kw) {
            return HostAppCategory::parse(mapped);
        }
    }
    HostAppCategory::Other
}

/// Discovers installed companion control CLIs on `$PATH` (e.g. `zuno` -> `zuno-mcp`,
/// `hyprland` -> `hyprctl`) using `HOST_COMPANION_CLI_SUFFIXES`.
fn discover_companion_clis(stem: &str, exec_argv: &[String], path_list: &[PathBuf]) -> Vec<String> {
    let mut bases: Vec<String> = Vec::new();
    let clean_stem = stem.trim().to_ascii_lowercase();
    if !clean_stem.is_empty() && !clean_stem.contains('.') {
        bases.push(clean_stem);
    }
    if let Some(first_bin) = exec_argv.first() {
        if let Some(bin_name) = Path::new(first_bin).file_name().and_then(|s| s.to_str()) {
            let low = bin_name.trim().to_ascii_lowercase();
            if !low.is_empty() && !bases.contains(&low) {
                bases.push(low);
            }
        }
    }
    let mut found = Vec::new();
    for base in bases {
        for suffix in HOST_COMPANION_CLI_SUFFIXES {
            let cand = format!("{base}{suffix}");
            if !found.contains(&cand) && find_binary_on_path(&cand, path_list).is_some() {
                found.push(cand);
            }
        }
    }
    found
}

fn parse_desktop_entry_file(
    desktop_filename: &str,
    raw: &str,
    default_mimes_by_desktop: &HashMap<String, Vec<String>>,
    path_list: &[PathBuf],
    source: &str,
) -> Option<HostApp> {
    let mut in_entry = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut generic_name = String::new();
    let mut comment = String::new();
    let mut exec_raw = String::new();
    let mut categories = Vec::new();
    let mut keywords = Vec::new();
    let mut mime_types = Vec::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_entry {
                break;
            }
            in_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = val.to_string(),
            "Name" if name.is_empty() => name = val.to_string(),
            "GenericName" if generic_name.is_empty() => generic_name = val.to_string(),
            "Comment" if comment.is_empty() => comment = val.to_string(),
            "Exec" if exec_raw.is_empty() => exec_raw = val.to_string(),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            "Categories" => {
                categories = val
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
            }
            "Keywords" => {
                keywords = val
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(16)
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
            }
            "MimeType" => {
                mime_types = val
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(16)
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
            }
            _ => {}
        }
    }

    if !entry_type.eq_ignore_ascii_case("Application") || no_display || hidden || name.is_empty() {
        return None;
    }
    let exec_argv = parse_desktop_exec_argv(&exec_raw);
    let first_bin = exec_argv.first()?;
    let verified = find_binary_on_path(first_bin, path_list).is_some()
        || first_bin == "env"
        || first_bin == "flatpak";
    if !verified {
        return None;
    }

    let desktop_key = desktop_filename.to_ascii_lowercase();
    let default_mimes = default_mimes_by_desktop
        .get(&desktop_key)
        .cloned()
        .unwrap_or_default();
    let is_default = !default_mimes.is_empty();
    for m in &default_mimes {
        if !mime_types.contains(m) && mime_types.len() < 16 {
            mime_types.push(m.clone());
        }
    }

    let category =
        classify_desktop_category(&default_mimes, &mime_types, &categories, &keywords, &generic_name);
    let stem = desktop_filename
        .strip_suffix(".desktop")
        .unwrap_or(desktop_filename);
    let description = match (generic_name.is_empty(), comment.is_empty()) {
        (false, false) => format!("{generic_name} — {comment}"),
        (false, true) => generic_name,
        (true, false) => comment,
        (true, true) => String::new(),
    };
    let companion_clis = discover_companion_clis(stem, &exec_argv, path_list);

    Some(HostApp {
        id: stem.to_ascii_lowercase(),
        name,
        category,
        exec_argv,
        mime_types,
        description,
        keywords,
        companion_clis,
        is_gui: !terminal,
        is_default,
        pinned: false,
        source: source.to_string(),
        use_count: 0,
        verified: true,
        verified_at: Utc::now(),
    })
}

/// Discovers installed GUI & high-signal CLI apps deterministically across Linux/macOS/Windows.
pub fn probe_host_apps() -> Vec<HostApp> {
    let dirs = path_dirs();
    let mut apps = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_bins: HashSet<String> = HashSet::new();

    #[cfg(target_os = "linux")]
    {
        let mut mime_defaults: HashMap<String, Vec<String>> = HashMap::new();
        let mut mime_files = vec![
            PathBuf::from("/usr/share/applications/mimeapps.list"),
            PathBuf::from("/etc/xdg/mimeapps.list"),
        ];
        if let Some(home) = home_dir() {
            mime_files.push(home.join(".config/mimeapps.list"));
        }
        for path in mime_files {
            if let Ok(raw) = std::fs::read_to_string(path) {
                for (desktop, mimes) in parse_mimeapps_defaults(&raw) {
                    let entry = mime_defaults.entry(desktop).or_default();
                    for m in mimes {
                        if !entry.contains(&m) {
                            entry.push(m);
                        }
                    }
                }
            }
        }

        let mut app_dirs: Vec<(PathBuf, &str)> = Vec::new();
        if let Some(home) = home_dir() {
            app_dirs.push((home.join(".local/share/applications"), "xdg-user"));
            app_dirs.push((
                home.join(".local/share/flatpak/exports/share/applications"),
                "flatpak-user",
            ));
        }
        app_dirs.push((PathBuf::from("/usr/share/applications"), "xdg"));
        app_dirs.push((
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            "flatpak",
        ));

        for (dir, source) in app_dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if apps.len() >= HOST_MAX_APPS.saturating_sub(FALLBACK_MEDIA_AND_DESKTOP_BINS.len())
                {
                    break;
                }
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                    continue;
                }
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let Ok(raw) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if let Some(app) =
                    parse_desktop_entry_file(fname, &raw, &mime_defaults, &dirs, source)
                {
                    if seen_ids.insert(app.id.clone()) {
                        if let Some(b) = app.exec_argv.first() {
                            if let Some(stem) = Path::new(b).file_name().and_then(|s| s.to_str()) {
                                seen_bins.insert(stem.to_ascii_lowercase());
                            }
                        }
                        apps.push(app);
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mut mac_dirs = vec![PathBuf::from("/Applications")];
        if let Some(home) = home_dir() {
            mac_dirs.push(home.join("Applications"));
        }
        for dir in mac_dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if apps.len() >= HOST_MAX_APPS {
                    break;
                }
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("app") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let id = stem.to_ascii_lowercase().replace(' ', "-");
                if seen_ids.insert(id.clone()) {
                    apps.push(HostApp {
                        id,
                        name: stem.to_string(),
                        category: HostAppCategory::Other,
                        exec_argv: vec!["open".into(), "-a".into(), stem.to_string()],
                        mime_types: Vec::new(),
                        description: String::new(),
                        keywords: Vec::new(),
                        companion_clis: Vec::new(),
                        is_gui: true,
                        is_default: false,
                        pinned: false,
                        source: "macos-app".into(),
                        use_count: 0,
                        verified: true,
                        verified_at: Utc::now(),
                    });
                }
            }
        }
    }

    // Supplement with curated media/viewer/editor CLI fallbacks present on $PATH
    for &(bin, label, category, is_gui) in FALLBACK_MEDIA_AND_DESKTOP_BINS {
        if apps.len() >= HOST_MAX_APPS {
            break;
        }
        if seen_bins.contains(bin) || seen_ids.contains(bin) {
            continue;
        }
        if find_binary_on_path(bin, &dirs).is_some() {
            seen_ids.insert(bin.to_string());
            let companion_clis = discover_companion_clis(bin, &[bin.to_string()], &dirs);
            apps.push(HostApp {
                id: bin.to_string(),
                name: label.to_string(),
                category,
                exec_argv: vec![bin.to_string()],
                mime_types: Vec::new(),
                description: label.to_string(),
                keywords: Vec::new(),
                companion_clis,
                is_gui,
                is_default: bin == "xdg-open",
                pinned: false,
                source: "path".into(),
                use_count: 0,
                verified: true,
                verified_at: Utc::now(),
            });
        }
    }

    // Prioritize default handlers & high-value media/viewer/browser/editor apps first
    apps.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.name.cmp(&b.name))
    });
    apps.truncate(HOST_MAX_APPS);
    apps
}

/// Parses Linux `~/.config/user-dirs.dirs` into verified `HostDirBookmark` entries (zero regex).
pub fn parse_xdg_user_dirs(raw: &str, home: &Path) -> Vec<HostDirBookmark> {
    let mut out = Vec::new();
    let home_str = home.display().to_string();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val_raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let Some(&(_, alias, desc)) = HOST_XDG_USER_DIR_MAP.iter().find(|(k, _, _)| *k == key)
        else {
            continue;
        };
        let unquoted = val_raw.trim().trim_matches('"').trim_matches('\'');
        let expanded = unquoted
            .replace("$HOME", &home_str)
            .replace("${HOME}", &home_str);
        if expanded.is_empty() {
            continue;
        }
        let exists = Path::new(&expanded).is_dir();
        if !exists {
            continue;
        }
        out.push(HostDirBookmark {
            alias: alias.to_string(),
            path: expanded,
            category: alias.to_string(),
            tags: vec!["xdg".into(), alias.into()],
            trust_tier: HostDirTrustTier::ReadWrite,
            source: HostDirSource::Xdg,
            description: desc.to_string(),
            use_count: 0,
            exists: true,
            verified_at: Utc::now(),
        });
    }
    out
}

/// Probes verified XDG and standard user directories on this host.
pub fn probe_host_dirs(workspace_dir: &Path) -> Vec<HostDirBookmark> {
    let mut dirs = Vec::new();
    let mut seen_aliases: HashSet<String> = HashSet::new();

    if let Some(home) = home_dir() {
        let user_dirs_file = home.join(".config/user-dirs.dirs");
        if let Ok(raw) = std::fs::read_to_string(&user_dirs_file) {
            for b in parse_xdg_user_dirs(&raw, &home) {
                if seen_aliases.insert(b.alias.clone()) {
                    dirs.push(b);
                }
            }
        }
        for &(alias, rel, category, desc) in STANDARD_HOME_SUBDIRS {
            if seen_aliases.contains(alias) {
                continue;
            }
            let full = home.join(rel);
            if full.is_dir() {
                seen_aliases.insert(alias.to_string());
                dirs.push(HostDirBookmark {
                    alias: alias.to_string(),
                    path: full.display().to_string(),
                    category: category.to_string(),
                    tags: vec!["standard".into(), category.into()],
                    trust_tier: HostDirTrustTier::ReadWrite,
                    source: HostDirSource::Xdg,
                    description: desc.to_string(),
                    use_count: 0,
                    exists: true,
                    verified_at: Utc::now(),
                });
            }
        }
        if home.is_dir() && seen_aliases.insert("home".into()) {
            dirs.push(HostDirBookmark {
                alias: "home".into(),
                path: home.display().to_string(),
                category: "system".into(),
                tags: vec!["home".into()],
                trust_tier: HostDirTrustTier::AskBeforeWrite,
                source: HostDirSource::Xdg,
                description: "User home directory".into(),
                use_count: 0,
                exists: true,
                verified_at: Utc::now(),
            });
        }
    }

    if workspace_dir.is_dir() && seen_aliases.insert("workspace".into()) {
        let canonical_ws = workspace_dir
            .canonicalize()
            .unwrap_or_else(|_| workspace_dir.to_path_buf());
        dirs.push(HostDirBookmark {
            alias: "workspace".into(),
            path: canonical_ws.display().to_string(),
            category: "workspace".into(),
            tags: vec!["workspace".into(), "project".into()],
            trust_tier: HostDirTrustTier::ReadWrite,
            source: HostDirSource::Workspace,
            description: "Active Zenko workspace directory".into(),
            use_count: 0,
            exists: true,
            verified_at: Utc::now(),
        });
    }

    dirs
}

/// Synchronizes the SQLite Host Environment Registry when stale (`HOST_PROBE_TTL_SECS`),
/// upgraded to a newer Zenko version, or forced.
pub fn sync_host_environment(
    store: &SqliteStore,
    workspace_dir: &Path,
    force: bool,
) -> Result<HostSnapshot> {
    let version_changed = store
        .get_kv(zenko_core::HOST_PROBE_KV_VERSION_KEY)
        .ok()
        .flatten()
        .as_deref()
        != Some(env!("CARGO_PKG_VERSION"));
    let needs_probe = match (force, version_changed, store.get_host_profile()?) {
        (true, _, _) | (_, true, _) | (_, _, None) => true,
        (false, false, Some(existing)) => {
            Utc::now()
                .signed_duration_since(existing.probed_at)
                .num_seconds()
                >= HOST_PROBE_TTL_SECS
        }
    };

    if needs_probe {
        let profile = probe_host_profile();
        store.save_host_profile(&profile)?;
        let apps = probe_host_apps();
        let _ = store.replace_probed_host_apps(&apps)?;
        let dirs = probe_host_dirs(workspace_dir);
        for d in &dirs {
            let _ = store.upsert_host_dir(d);
        }
        let _ = store.set_kv(zenko_core::HOST_PROBE_KV_VERSION_KEY, env!("CARGO_PKG_VERSION"));
    } else if workspace_dir.is_dir() {
        let canonical_ws = workspace_dir
            .canonicalize()
            .unwrap_or_else(|_| workspace_dir.to_path_buf())
            .display()
            .to_string();
        let needs_ws_refresh = store
            .list_host_dirs(Some("workspace"), HOST_DEFAULT_LIST_LIMIT)
            .ok()
            .and_then(|rows| rows.into_iter().find(|r| r.alias == "workspace"))
            .is_none_or(|row| row.path != canonical_ws);
        if needs_ws_refresh {
            let _ = store.upsert_host_dir(&HostDirBookmark {
                alias: "workspace".into(),
                path: canonical_ws,
                category: "workspace".into(),
                tags: vec!["workspace".into(), "project".into()],
                trust_tier: HostDirTrustTier::ReadWrite,
                source: HostDirSource::Workspace,
                description: "Active Zenko workspace directory".into(),
                use_count: 0,
                exists: true,
                verified_at: Utc::now(),
            });
        }
    }

    store.host_snapshot(HOST_DEFAULT_LIST_LIMIT)
}

/// Renders an ultra-compact, KV-cache-friendly 2-line static machine fingerprint for Tier-1
/// `<environment>` (no volatile counts or large app dumps).
pub fn format_compact_machine_fingerprint() -> String {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let distro = match cfg!(target_os = "linux") {
        true => read_linux_distro(),
        false => String::new(),
    };
    let display = detect_display_server();
    let de = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("DESKTOP_SESSION"))
        .unwrap_or_default();
    let dirs = path_dirs();
    let pkg = PACKAGE_MANAGER_CANDIDATES
        .iter()
        .find(|b| find_binary_on_path(b, &dirs).is_some())
        .copied()
        .unwrap_or("none");
    let os_label = match distro.is_empty() {
        true => format!("{os}/{arch}"),
        false => format!("{os} ({distro})/{arch}"),
    };
    let ui_label = match de.is_empty() {
        true => display,
        false => format!("{de} ({display})"),
    };
    format!("host_fingerprint: {os_label} | desktop: {ui_label} | pkg: {pkg} | registry: zenko://host/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_exec_tokenizer_strips_field_codes_and_preserves_quoted_args() {
        let argv = parse_desktop_exec_argv(
            "\"/usr/bin/mpv\" --player-operation-mode=pseudo-gui --title=\"My Music\" %U %f",
        );
        assert_eq!(
            argv,
            vec![
                "/usr/bin/mpv",
                "--player-operation-mode=pseudo-gui",
                "--title=My Music"
            ]
        );
    }

    #[test]
    fn mimeapps_parser_extracts_default_applications_only() {
        let raw = r#"
[Added Associations]
audio/mpeg=vlc.desktop;

[Default Applications]
audio/mpeg=mpv.desktop;rhythmbox.desktop;
image/png=org.gnome.Loupe.desktop;
"#;
        let map = parse_mimeapps_defaults(raw);
        assert_eq!(map.get("mpv.desktop"), Some(&vec!["audio/mpeg".to_string()]));
        assert_eq!(
            map.get("org.gnome.loupe.desktop"),
            Some(&vec!["image/png".to_string()])
        );
        assert!(!map.contains_key("vlc.desktop"));
    }

    #[test]
    fn xdg_user_dirs_parser_expands_home_and_verifies_existence() {
        let root = std::env::temp_dir().join(format!("zenko_xdg_test_{}", zenko_core::new_id()));
        let music = root.join("MyMusic");
        std::fs::create_dir_all(&music).expect("create music dir");
        let raw = r#"
XDG_MUSIC_DIR="$HOME/MyMusic"
XDG_PICTURES_DIR="$HOME/DoesNotExistPictures"
"#;
        let dirs = parse_xdg_user_dirs(raw, &root);
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].alias, "music");
        assert_eq!(dirs[0].path, music.display().to_string());
        assert!(dirs[0].exists);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn host_env_sqlite_preserves_user_pins_and_bookmarks_across_refresh() {
        let root = std::env::temp_dir().join(format!("zenko_host_db_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&root).expect("root");
        let store = SqliteStore::open(root.join("zenko.db")).expect("open");

        let custom_music = root.join("LoFi");
        std::fs::create_dir_all(&custom_music).expect("lofi");
        store
            .upsert_host_dir(&HostDirBookmark {
                alias: "music".into(),
                path: custom_music.display().to_string(),
                category: "music".into(),
                tags: vec!["lofi".into()],
                trust_tier: HostDirTrustTier::ReadWrite,
                source: HostDirSource::User,
                description: "My pinned LoFi music dir".into(),
                use_count: 3,
                exists: true,
                verified_at: Utc::now(),
            })
            .expect("bookmark");

        // An XDG probe for `music` must NOT overwrite the user's explicit bookmark!
        store
            .upsert_host_dir(&HostDirBookmark {
                alias: "music".into(),
                path: root.display().to_string(),
                category: "music".into(),
                tags: vec!["xdg".into()],
                trust_tier: HostDirTrustTier::ReadWrite,
                source: HostDirSource::Xdg,
                description: "XDG music".into(),
                use_count: 0,
                exists: true,
                verified_at: Utc::now(),
            })
            .expect("xdg upsert");

        let resolved = store.get_host_dir("music").expect("get").expect("exists");
        assert_eq!(resolved.path, custom_music.display().to_string());
        assert_eq!(resolved.source, HostDirSource::User);

        // App pin survives refresh + pattern tracking increments counters
        store
            .replace_probed_host_apps(&[HostApp {
                id: "mpv".into(),
                name: "mpv".into(),
                category: HostAppCategory::Music,
                exec_argv: vec!["mpv".into()],
                mime_types: vec!["audio/mpeg".into()],
                description: "Media player".into(),
                keywords: vec!["music".into()],
                companion_clis: Vec::new(),
                is_gui: true,
                is_default: true,
                pinned: false,
                source: "xdg".into(),
                use_count: 0,
                verified: true,
                verified_at: Utc::now(),
            }])
            .expect("apps");
        store
            .pin_host_app("mpv", true, None)
            .expect("pin")
            .expect("found");
        store
            .replace_probed_host_apps(&[HostApp {
                id: "mpv".into(),
                name: "mpv".into(),
                category: HostAppCategory::Music,
                exec_argv: vec!["mpv".into()],
                mime_types: vec!["audio/mpeg".into()],
                description: "Media player".into(),
                keywords: vec!["music".into()],
                companion_clis: Vec::new(),
                is_gui: true,
                is_default: true,
                pinned: false,
                source: "xdg".into(),
                use_count: 0,
                verified: true,
                verified_at: Utc::now(),
            }])
            .expect("re-probe");
        let app = store.get_host_app("mpv").expect("get app").expect("exists");
        assert!(app.pinned);

        let pat = store
            .record_host_app_pattern(
                "play-music",
                "Play music in mpv",
                "audio",
                "mpv",
                Some("music"),
                &["mpv".into(), "{target}".into()],
                "Use mpv --shuffle for music",
                true,
                true,
            )
            .expect("record pattern");
        assert_eq!(pat.success_count, 1);
        assert_eq!(pat.dir_alias.as_deref(), Some("music"));
        assert_eq!(pat.notes, "Use mpv --shuffle for music");

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn desktop_entry_classifies_audiovideo_music_player_as_music_and_discovers_companion_cli() {
        let root = std::env::temp_dir().join(format!("zenko_zuno_desktop_{}", zenko_core::new_id()));
        let bin_dir = root.join("bin");
        std::fs::create_dir_all(&bin_dir).expect("bin dir");
        let zuno_bin = bin_dir.join("zuno");
        let zuno_mcp_bin = bin_dir.join("zuno-mcp");
        std::fs::write(&zuno_bin, b"#!/bin/sh\n").expect("zuno");
        std::fs::write(&zuno_mcp_bin, b"#!/bin/sh\n").expect("zuno-mcp");

        let desktop = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Zuno\n\
             GenericName=Music Player\n\
             Comment=Ultra-lightweight offline music player\n\
             Exec=\"{}\"\n\
             Terminal=false\n\
             Categories=AudioVideo;Audio;Player;Music;\n\
             Keywords=music;audio;player;playlist;\n",
            zuno_bin.display()
        );
        let app = parse_desktop_entry_file(
            "zuno.desktop",
            &desktop,
            &HashMap::new(),
            &[bin_dir],
            "xdg-user",
        )
        .expect("parsed zuno desktop entry");
        assert_eq!(app.category, HostAppCategory::Music);
        assert!(app.description.contains("Music Player"));
        assert!(app.keywords.contains(&"playlist".to_string()));
        assert_eq!(app.companion_clis, vec!["zuno-mcp".to_string()]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn desktop_entry_classifies_chrome_and_firefox_with_pdf_mime_as_browser() {
        let root = std::env::temp_dir().join(format!("zenko_chrome_desktop_{}", zenko_core::new_id()));
        let bin_dir = root.join("bin");
        std::fs::create_dir_all(&bin_dir).expect("bin dir");
        let chrome_bin = bin_dir.join("google-chrome-stable");
        std::fs::write(&chrome_bin, b"#!/bin/sh\n").expect("chrome");

        let desktop = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Google Chrome\n\
             GenericName=Web Browser\n\
             Exec={} %U\n\
             Categories=Network;WebBrowser;\n\
             MimeType=application/pdf;image/png;image/webp;text/html;x-scheme-handler/http;x-scheme-handler/https;\n",
            chrome_bin.display()
        );
        let app = parse_desktop_entry_file(
            "google-chrome.desktop",
            &desktop,
            &HashMap::new(),
            &[bin_dir],
            "xdg",
        )
        .expect("parsed chrome desktop entry");
        assert_eq!(app.category, HostAppCategory::Browser);
        let _ = std::fs::remove_dir_all(root);
    }
}
