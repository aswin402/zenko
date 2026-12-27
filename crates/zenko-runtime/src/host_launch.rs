//! ExecPolicy-audited, argv-only, detached Desktop App & File Launcher (`desktop_open`)
//! with closed-loop pattern reinforcement and `zenko://host/` Context Graph linking.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    CONTEXT_URI_SCHEME, ContextRelationKind, PolicyConfig, HOST_GUI_PRESERVED_ENV_VARS,
    HostAppCategory, HostDesktopOpenOutcome, HostDesktopOpenRequest, Result, ZenkoError,
};
use zenko_memory::SqliteStore;

/// Binaries explicitly forbidden from `desktop_open` (which is strictly for desktop/GUI apps
/// and file/URL openers — never shell interpreters or privilege escalation wrappers).
const DESKTOP_OPEN_BLOCKED_BINS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "csh",
    "cmd",
    "cmd.exe",
    "powershell",
    "pwsh",
    "python",
    "python3",
    "node",
    "bun",
    "deno",
    "perl",
    "ruby",
    "awk",
    "gawk",
    "env",
    "xargs",
    "curl",
    "wget",
    "ssh",
    "scp",
    "rsync",
    "nc",
    "netcat",
    "socat",
    "flatpak",
    "sudo",
    "su",
    "pkexec",
    "doas",
    "rm",
    "dd",
    "mkfs",
    "chmod",
    "chown",
    "kill",
    "killall",
    "reboot",
    "shutdown",
];

/// Declarative file extension -> `(HostAppCategory, target_kind)` table (zero regex).
const TARGET_EXTENSION_CATEGORIES: &[(&str, HostAppCategory, &str)] = &[
    ("mp3", HostAppCategory::Music, "audio"),
    ("flac", HostAppCategory::Music, "audio"),
    ("wav", HostAppCategory::Music, "audio"),
    ("ogg", HostAppCategory::Music, "audio"),
    ("opus", HostAppCategory::Music, "audio"),
    ("m4a", HostAppCategory::Music, "audio"),
    ("aac", HostAppCategory::Music, "audio"),
    ("m3u", HostAppCategory::Music, "audio"),
    ("m3u8", HostAppCategory::Music, "audio"),
    ("png", HostAppCategory::ImageViewer, "image"),
    ("jpg", HostAppCategory::ImageViewer, "image"),
    ("jpeg", HostAppCategory::ImageViewer, "image"),
    ("webp", HostAppCategory::ImageViewer, "image"),
    ("gif", HostAppCategory::ImageViewer, "image"),
    ("svg", HostAppCategory::ImageViewer, "image"),
    ("bmp", HostAppCategory::ImageViewer, "image"),
    ("avif", HostAppCategory::ImageViewer, "image"),
    ("ico", HostAppCategory::ImageViewer, "image"),
    ("mp4", HostAppCategory::Video, "video"),
    ("mkv", HostAppCategory::Video, "video"),
    ("webm", HostAppCategory::Video, "video"),
    ("mov", HostAppCategory::Video, "video"),
    ("avi", HostAppCategory::Video, "video"),
    ("pdf", HostAppCategory::Document, "document"),
    ("epub", HostAppCategory::Document, "document"),
    ("docx", HostAppCategory::Document, "document"),
    ("odt", HostAppCategory::Document, "document"),
    ("xlsx", HostAppCategory::Document, "document"),
    ("pptx", HostAppCategory::Document, "document"),
    ("md", HostAppCategory::Editor, "text"),
    ("txt", HostAppCategory::Editor, "text"),
    ("rs", HostAppCategory::Editor, "text"),
    ("ts", HostAppCategory::Editor, "text"),
    ("py", HostAppCategory::Editor, "text"),
    ("json", HostAppCategory::Editor, "text"),
];

fn expand_tilde(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).join(rest).display().to_string();
        }
    } else if raw == "~" {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).display().to_string();
        }
    }
    raw.to_string()
}

fn is_web_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

fn infer_category_and_kind(target: Option<&str>) -> (Option<HostAppCategory>, &'static str) {
    let Some(t) = target else {
        return (None, "app");
    };
    if is_web_url(t) {
        return (Some(HostAppCategory::Browser), "url");
    }
    let p = Path::new(t);
    if p.is_dir() {
        return (Some(HostAppCategory::FileManager), "dir");
    }
    if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
        let low = ext.to_ascii_lowercase();
        if let Some(&(_, cat, kind)) = TARGET_EXTENSION_CATEGORIES
            .iter()
            .find(|(e, _, _)| *e == low)
        {
            return (Some(cat), kind);
        }
    }
    (None, "file")
}

fn default_system_opener_argv() -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec!["open".into()]
    } else if cfg!(target_os = "windows") {
        vec!["explorer".into()]
    } else {
        vec!["xdg-open".into()]
    }
}

/// Validates that `argv` is safe for `desktop_open`: non-empty, passes `ExecPolicy`,
/// and does not invoke shell interpreters or privilege-escalation binaries.
pub fn validate_desktop_launch_argv(policy: &PolicyConfig, argv: &[String]) -> Result<()> {
    let Some(bin) = argv.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return Err(ZenkoError::PolicyDenied(
            "desktop_open resolved an empty command".into(),
        ));
    };
    let bin_name = Path::new(bin)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(bin)
        .to_ascii_lowercase();
    if DESKTOP_OPEN_BLOCKED_BINS.contains(&bin_name.as_str()) {
        return Err(ZenkoError::PolicyDenied(format!(
            "desktop_open refuses blocked interpreter/admin binary `{bin_name}`"
        )));
    }
    crate::policy::evaluate_verify_command_safety(policy, argv).map_err(ZenkoError::PolicyDenied)?;
    Ok(())
}

/// Transparently normalizes `zenko://host/...` virtual URIs passed in `target` into the
/// appropriate structured field (`app_id`, `dir_alias`, `intent`) using declarative prefix match.
fn normalize_virtual_target_uri(req: &mut HostDesktopOpenRequest) -> Result<()> {
    let Some(raw_target) = req.target.as_deref().map(str::trim).map(str::to_string) else {
        return Ok(());
    };
    let scheme_len = zenko_core::CONTEXT_URI_SCHEME.len();
    if !raw_target
        .get(..scheme_len)
        .is_some_and(|p| p.eq_ignore_ascii_case(zenko_core::CONTEXT_URI_SCHEME))
    {
        return Ok(());
    }
    let tail = raw_target[scheme_len..].trim_matches('/');
    let mut parts = tail.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("host"), Some("apps"), Some(slug)) if !slug.is_empty() => {
            if req.app_id.is_none() {
                req.app_id = Some(slug.to_string());
            }
            req.target = None;
            Ok(())
        }
        (Some("host"), Some("dirs"), Some(slug)) if !slug.is_empty() => {
            if req.dir_alias.is_none() {
                req.dir_alias = Some(slug.to_string());
            }
            req.target = None;
            Ok(())
        }
        (Some("host"), Some("patterns"), Some(slug)) if !slug.is_empty() => {
            if req.intent.is_none() {
                req.intent = Some(slug.to_string());
            }
            req.target = None;
            Ok(())
        }
        _ => Err(ZenkoError::Tool(format!(
            "desktop_open expects a real filesystem path/URL in `target` or an app ID in `app_id` (received virtual URI `{raw_target}`)."
        ))),
    }
}

/// Matches a filesystem path passed in `desktop_open.target` (when `app_id` was omitted)
/// against registered `host_apps` executables so invoking `desktop_open(target="/path/to/app")`
/// launches the app cleanly instead of falling through to `xdg-open` on an executable binary.
fn match_registered_app_by_target_binary(store: &SqliteStore, target: &str) -> Option<zenko_core::HostApp> {
    if is_web_url(target) {
        return None;
    }
    let target_path = Path::new(target);
    if !target_path.is_file() {
        return None;
    }
    let canon_target = std::fs::canonicalize(target_path).unwrap_or_else(|_| target_path.to_path_buf());
    let path_dirs = zenko_core::augmented_user_path_dirs();
    let apps = store
        .list_host_apps(None, None, zenko_core::HOST_MAX_APPS)
        .ok()?;
    apps.into_iter().find(|app| {
        let Some(first_bin) = app.exec_argv.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            return false;
        };
        let candidate = match Path::new(first_bin).is_absolute() {
            true => PathBuf::from(first_bin),
            false => match zenko_memory::find_binary_on_path(first_bin, &path_dirs) {
                Some(p) => p,
                None => return false,
            },
        };
        let canon_cand = std::fs::canonicalize(&candidate).unwrap_or(candidate);
        canon_cand == canon_target
    })
}

/// Resolves app + directory bookmark + learned pattern, audits via `ExecPolicy`, spawns cleanly
/// detached (so GUI apps never block Zenko), and reinforces `host_app_patterns` + `zenko://host/` graph.
pub async fn execute_desktop_open(
    store: &SqliteStore,
    policy: &PolicyConfig,
    workspace_dir: &Path,
    mut req: HostDesktopOpenRequest,
    cancel: CancellationToken,
) -> Result<HostDesktopOpenOutcome> {
    if cancel.is_cancelled() {
        return Err(ZenkoError::Cancelled);
    }
    let _ = zenko_memory::sync_host_environment(store, workspace_dir, false);
    normalize_virtual_target_uri(&mut req)?;

    // 1. Check learned pattern first if `intent` is supplied
    let learned_pattern = req
        .intent
        .as_deref()
        .and_then(|i| store.get_host_app_pattern(i).ok().flatten())
        .filter(|p| p.success_count >= p.fail_count);

    let effective_dir_alias = req
        .dir_alias
        .clone()
        .or_else(|| learned_pattern.as_ref().and_then(|p| p.dir_alias.clone()));

    // 2. Resolve directory alias and target path
    let mut resolved_dir_bookmark = None;
    if let Some(ref alias) = effective_dir_alias {
        if let Some(bm) = store.get_host_dir(alias)? {
            if !bm.exists {
                return Err(ZenkoError::NotFound(format!(
                    "bookmarked directory `{}` (`{}`) no longer exists on disk",
                    bm.alias, bm.path
                )));
            }
            let _ = store.bump_host_dir_use(&bm.alias);
            resolved_dir_bookmark = Some(bm);
        } else {
            return Err(ZenkoError::NotFound(format!(
                "host directory bookmark `{alias}` not found (check `host_env(action=\"find_dir\")`)"
            )));
        }
    }

    let mut resolved_target: Option<String> = match (req.target.as_deref(), &resolved_dir_bookmark) {
        (Some(raw), Some(bm)) => {
            let expanded = expand_tilde(raw.trim());
            if is_web_url(&expanded) || Path::new(&expanded).is_absolute() {
                Some(expanded)
            } else {
                Some(Path::new(&bm.path).join(&expanded).display().to_string())
            }
        }
        (Some(raw), None) => Some(expand_tilde(raw.trim())),
        (None, Some(bm)) => Some(bm.path.clone()),
        (None, None) => None,
    };

    // If `app_id` was omitted and `target` points directly to a registered app's executable binary
    // (e.g. `/home/user/.local/bin/zuno`), promote it to `app_id` instead of calling `xdg-open` on it.
    if req.app_id.is_none()
        && let Some(ref t) = resolved_target
        && let Some(matched_app) = match_registered_app_by_target_binary(store, t)
    {
        req.app_id = Some(matched_app.id);
        resolved_target = None;
    }

    if let Some(ref t) = resolved_target {
        if !is_web_url(t) {
            let p = Path::new(t);
            if !p.exists() {
                return Err(ZenkoError::NotFound(format!(
                    "desktop_open target `{t}` does not exist on disk"
                )));
            }
            // Passive directory observation when user navigates an existing folder outside workspace;
            // capture the observed/matched bookmark so learned patterns link directly to `dir_alias`.
            let obs_dir = if p.is_dir() { Some(p) } else { p.parent() };
            if let Some(d) = obs_dir {
                if !d.starts_with(workspace_dir) && resolved_dir_bookmark.is_none() {
                    if let Ok(Some(bm)) = store.observe_host_dir_visit(d, None) {
                        resolved_dir_bookmark = Some(bm);
                    }
                }
            }
        }
    }

    // 3. Resolve application & argv template
    let (inferred_cat, target_kind) = infer_category_and_kind(resolved_target.as_deref());
    let desired_cat = req
        .category
        .as_deref()
        .map(HostAppCategory::parse)
        .or(inferred_cat);

    let (resolved_app_id, base_argv, template_argv): (String, Vec<String>, Vec<String>) =
        if let Some(ref explicit_app) = req.app_id {
            if let Some(app) = store.get_host_app(explicit_app)? {
                let mut tmpl = app.exec_argv.clone();
                tmpl.push("{target}".into());
                (app.id, app.exec_argv, tmpl)
            } else {
                let path_dirs = zenko_core::augmented_user_path_dirs();
                if zenko_memory::find_binary_on_path(explicit_app, &path_dirs).is_some() {
                    let argv = vec![explicit_app.clone()];
                    let tmpl = vec![explicit_app.clone(), "{target}".into()];
                    (explicit_app.to_ascii_lowercase(), argv, tmpl)
                } else {
                    return Err(ZenkoError::NotFound(format!(
                        "host app `{explicit_app}` is not installed or verified in `zenko://host/apps/`"
                    )));
                }
            }
        } else if let Some(ref pat) = learned_pattern {
            if !pat.command_template.is_empty() {
                (
                    pat.app_id.clone(),
                    pat.command_template.clone(),
                    pat.command_template.clone(),
                )
            } else if let Some(app) = store.get_host_app(&pat.app_id)? {
                let mut tmpl = app.exec_argv.clone();
                tmpl.push("{target}".into());
                (app.id, app.exec_argv, tmpl)
            } else {
                let opener = default_system_opener_argv();
                let mut tmpl = opener.clone();
                tmpl.push("{target}".into());
                (opener[0].clone(), opener, tmpl)
            }
        } else if let Some(cat) = desired_cat {
            let candidates = store.list_host_apps(None, Some(cat), 4)?;
            if let Some(best) = candidates.into_iter().find(|a| a.verified && !a.exec_argv.is_empty()) {
                let mut tmpl = best.exec_argv.clone();
                tmpl.push("{target}".into());
                (best.id, best.exec_argv, tmpl)
            } else {
                let opener = default_system_opener_argv();
                let mut tmpl = opener.clone();
                tmpl.push("{target}".into());
                (opener[0].clone(), opener, tmpl)
            }
        } else {
            let opener = default_system_opener_argv();
            let mut tmpl = opener.clone();
            tmpl.push("{target}".into());
            (opener[0].clone(), opener, tmpl)
        };

    // Expand `{target}` template or append `extra_args` + `resolved_target`
    let mut final_argv = Vec::with_capacity(base_argv.len() + req.extra_args.len() + 2);
    let mut substituted_target = false;
    for tok in base_argv {
        if tok == "{target}" {
            if let Some(ref t) = resolved_target {
                final_argv.push(t.clone());
                substituted_target = true;
            }
        } else {
            final_argv.push(tok);
        }
    }
    for extra in &req.extra_args {
        if !extra.trim().is_empty() {
            final_argv.push(extra.clone());
        }
    }
    if !substituted_target {
        if let Some(ref t) = resolved_target {
            final_argv.push(t.clone());
        }
    }

    // 4. Mandatory ExecPolicy + forbidden binary security audit (never bypasses policy)
    validate_desktop_launch_argv(policy, &final_argv)?;

    // 5. Spawn cleanly (detached GUI by default so stdio never hangs Zenko)
    let spawn_argv = final_argv.clone();
    let detach = req.detach;
    let spawn_res = tokio::task::spawn_blocking(move || -> std::result::Result<Option<u32>, String> {
        let mut cmd = Command::new(&spawn_argv[0]);
        if spawn_argv.len() > 1 {
            cmd.args(&spawn_argv[1..]);
        }
        // Sanitize inherited environment before preserving explicit safe + GUI display/audio/D-Bus vars.
        cmd.env_clear();
        for key in zenko_core::SAFE_SHELL_ENV_KEYS {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
        for key in HOST_GUI_PRESERVED_ENV_VARS {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
        cmd.stdin(Stdio::null());
        if detach {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                cmd.process_group(0);
            }
            let mut child = cmd.spawn().map_err(|e| format!("failed to launch `{}`: {e}", spawn_argv[0]))?;
            let pid = child.id();
            // Reap detached GUI child asynchronously so it never lingers as a `<defunct>` zombie.
            let _ = std::thread::Builder::new()
                .name("zenko-desktop-reap".into())
                .spawn(move || {
                    let _ = child.wait();
                });
            Ok(Some(pid))
        } else {
            let status = cmd
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| format!("failed to run `{}`: {e}", spawn_argv[0]))?;
            match status.success() {
                true => Ok(None),
                false => Err(format!(
                    "`{}` exited with status {:?}",
                    spawn_argv[0],
                    status.code()
                )),
            }
        }
    });

    let launch_result = tokio::time::timeout(Duration::from_secs(10), spawn_res)
        .await
        .map_err(|_| ZenkoError::Tool("desktop_open timed out waiting for launcher".into()))?
        .map_err(|e| ZenkoError::Tool(format!("desktop_open join error: {e}")))?;

    let (launched, pid, err_msg) = match launch_result {
        Ok(pid) => (true, pid, None),
        Err(msg) => (false, None, Some(msg)),
    };

    // 6. Closed-loop learning: reinforce app usage, pattern ledger, graph links & context_outcomes
    if launched {
        let _ = store.bump_host_app_use(&resolved_app_id);
    }
    let raw_intent = req.intent.clone().unwrap_or_else(|| {
        let cat_slug = desired_cat
            .map(HostAppCategory::as_str)
            .unwrap_or(target_kind);
        format!("open-{cat_slug}")
    });
    let pattern_label = format!("Open {} with {}", target_kind, resolved_app_id);
    let saved_pattern = store
        .record_host_app_pattern(
            &raw_intent,
            &pattern_label,
            target_kind,
            &resolved_app_id,
            resolved_dir_bookmark.as_ref().map(|d| d.alias.as_str()),
            &template_argv,
            "",
            detach,
            launched,
        )
        .ok();
    let recorded = saved_pattern.is_some();
    let canonical_intent_key = saved_pattern
        .as_ref()
        .map(|p| p.intent_key.clone())
        .unwrap_or_else(|| raw_intent.replace(' ', "-").to_ascii_lowercase());

    let pat_uri = format!("{CONTEXT_URI_SCHEME}host/patterns/{canonical_intent_key}");
    let app_uri = format!("{CONTEXT_URI_SCHEME}host/apps/{resolved_app_id}");
    let _ = store.upsert_context_relation(
        &pat_uri,
        &app_uri,
        ContextRelationKind::AppliesTo,
        "desktop_open learned pattern -> app",
        Some(1.0),
    );
    let mut outcome_uris = BTreeSet::new();
    outcome_uris.insert(pat_uri.clone());
    outcome_uris.insert(app_uri);
    if let Some(ref bm) = resolved_dir_bookmark {
        let dir_uri = format!("{CONTEXT_URI_SCHEME}host/dirs/{}", bm.alias);
        let _ = store.upsert_context_relation(
            &pat_uri,
            &dir_uri,
            ContextRelationKind::RelatedTo,
            "desktop_open learned pattern -> directory bookmark",
            Some(1.0),
        );
        outcome_uris.insert(dir_uri);
    }
    let _ = store.record_turn_context_outcomes(&outcome_uris, launched, u32::from(!launched));

    let preserved_notes = saved_pattern
        .as_ref()
        .map(|p| p.notes.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            learned_pattern
                .as_ref()
                .map(|p| p.notes.trim())
                .filter(|s| !s.is_empty())
        });
    let notes_suffix = match (launched, preserved_notes) {
        (true, Some(notes)) => format!(
            "\nVerified pattern notes: {}",
            zenko_core::compact_preview(notes, zenko_core::HOST_APP_PATTERN_NOTE_PREVIEW_CHARS)
        ),
        _ => String::new(),
    };

    let message = match (&err_msg, &resolved_target) {
        (Some(err), _) => format!("Failed to launch `{resolved_app_id}`: {err}"),
        (None, Some(t)) => format!(
            "Launched `{resolved_app_id}`{} for `{t}` (intent `{canonical_intent_key}`, detached={detach}).{notes_suffix}",
            pid.map(|p| format!(" (pid {p})")).unwrap_or_default()
        ),
        (None, None) => format!(
            "Launched `{resolved_app_id}`{} (intent `{canonical_intent_key}`, detached={detach}).{notes_suffix}",
            pid.map(|p| format!(" (pid {p})")).unwrap_or_default()
        ),
    };

    Ok(HostDesktopOpenOutcome {
        launched,
        resolved_app: resolved_app_id,
        resolved_argv: final_argv,
        resolved_target,
        intent_key: Some(canonical_intent_key),
        dir_alias: resolved_dir_bookmark.map(|d| d.alias),
        pid,
        detached: detach,
        pattern_recorded: recorded,
        message,
    })
}

/// Outcome of launching or single-instance IPC-forwarding a URL inside standalone **Zenko Browser**.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ZenkoBrowserLaunchOutcome {
    pub binary: String,
    pub pid: u32,
    pub url: String,
    pub new_window: bool,
}

/// Validates that a URL is safe to forward to standalone **Zenko Browser**:
/// strict `http://` or `https://` scheme, bounded length, and zero ASCII control characters.
pub fn validate_zenko_browser_launch_url(raw: &str) -> std::result::Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("browser launch URL cannot be empty".into());
    }
    if trimmed.len() > zenko_core::ZENKO_BROWSER_MAX_LAUNCH_URL_LEN {
        return Err("browser launch URL exceeds maximum allowed length".into());
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("browser launch URL contains invalid control characters".into());
    }
    let has_safe_scheme = zenko_core::ZENKO_BROWSER_SAFE_URL_SCHEMES
        .iter()
        .any(|prefix| trimmed.len() > prefix.len() && trimmed[..prefix.len()].eq_ignore_ascii_case(prefix));
    if !has_safe_scheme {
        return Err("only http:// and https:// URLs can be opened in Zenko Browser".into());
    }
    Ok(trimmed.to_string())
}

/// Launches (or single-instance IPC-forwards) a validated `http(s)://` URL inside standalone
/// **Zenko Browser** (`zenko-browser`), optionally syncing the active Zenko 60/30/10 theme tokens.
pub fn launch_standalone_zenko_browser(
    raw_url: &str,
    data_dir: Option<&Path>,
    theme: Option<&zenko_core::BrowserThemeColors>,
    new_window: bool,
    window_size: Option<(u32, u32)>,
) -> std::result::Result<ZenkoBrowserLaunchOutcome, String> {
    let url = validate_zenko_browser_launch_url(raw_url)?;
    let bin = zenko_browser::discovery::discover_desktop_browser_binary().ok_or_else(|| {
        format!(
            "`{}` binary not found; install Zenko Browser via `zenko browser install` or build the workspace.",
            zenko_core::ZBROWSER_DESKTOP_BINARY
        )
    })?;

    let mut cmd = Command::new(&bin);
    cmd.arg("--standalone")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if let Some(dir) = data_dir {
        cmd.arg("--data-dir").arg(dir);
    }
    if new_window {
        cmd.arg("--new-window");
    }
    if let Some((w, h)) = window_size {
        cmd.arg("--width")
            .arg(w.clamp(320, 3840).to_string())
            .arg("--height")
            .arg(h.clamp(240, 2160).to_string());
    }
    if let Some(t) = theme {
        let theme_flags: [(&str, &str); 7] = [
            ("--theme-bg", &t.bg),
            ("--theme-surface", &t.surface),
            ("--theme-border", &t.border),
            ("--theme-text", &t.text),
            ("--theme-muted", &t.muted),
            ("--theme-accent", &t.accent),
            ("--theme-mode", &t.mode),
        ];
        for (flag, val) in theme_flags {
            let trimmed_val = val.trim();
            if !trimmed_val.is_empty() {
                cmd.arg(flag).arg(trimmed_val);
            }
        }
    }
    cmd.arg(&url);

    let child = cmd
        .spawn()
        .map_err(|e| format!("failed to launch `{}`: {e}", bin.display()))?;

    Ok(ZenkoBrowserLaunchOutcome {
        binary: bin.display().to_string(),
        pid: child.id(),
        url,
        new_window,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zenko_browser_launch_url_validator_enforces_http_schemes_and_control_chars() {
        assert_eq!(
            validate_zenko_browser_launch_url("https://example.com/demo").as_deref(),
            Ok("https://example.com/demo")
        );
        assert_eq!(
            validate_zenko_browser_launch_url("http://127.0.0.1:7878/?zenko_preview=fullscreen").as_deref(),
            Ok("http://127.0.0.1:7878/?zenko_preview=fullscreen")
        );
        assert!(validate_zenko_browser_launch_url("javascript:alert(1)").is_err());
        assert!(validate_zenko_browser_launch_url("file:///etc/passwd").is_err());
        assert!(validate_zenko_browser_launch_url("https://example.com/\nfoo").is_err());
        assert!(validate_zenko_browser_launch_url("   ").is_err());
    }

    #[test]
    fn desktop_open_blocks_shells_and_privilege_wrappers() {
        let policy = PolicyConfig::default();
        assert!(validate_desktop_launch_argv(&policy, &["sh".into(), "-c".into(), "id".into()]).is_err());
        assert!(validate_desktop_launch_argv(&policy, &["sudo".into(), "mpv".into()]).is_err());
        assert!(validate_desktop_launch_argv(&policy, &["rm".into(), "-rf".into(), "/".into()]).is_err());
        assert!(validate_desktop_launch_argv(&policy, &["mpv".into(), "/tmp/song.mp3".into()]).is_ok());
        assert!(validate_desktop_launch_argv(&policy, &["loupe".into(), "/tmp/shot.png".into()]).is_ok());
    }

    #[test]
    fn desktop_open_normalizes_virtual_host_uris_cleanly() {
        let mut app_req = HostDesktopOpenRequest {
            app_id: None,
            target: Some("zenko://host/apps/zuno".into()),
            category: None,
            dir_alias: None,
            intent: None,
            extra_args: Vec::new(),
            detach: true,
        };
        normalize_virtual_target_uri(&mut app_req).expect("normalize host app uri");
        assert_eq!(app_req.app_id.as_deref(), Some("zuno"));
        assert!(app_req.target.is_none());

        let mut dir_req = HostDesktopOpenRequest {
            app_id: None,
            target: Some("zenko://host/dirs/music".into()),
            category: None,
            dir_alias: None,
            intent: None,
            extra_args: Vec::new(),
            detach: true,
        };
        normalize_virtual_target_uri(&mut dir_req).expect("normalize host dir uri");
        assert_eq!(dir_req.dir_alias.as_deref(), Some("music"));
        assert!(dir_req.target.is_none());

        let mut bad_req = HostDesktopOpenRequest {
            app_id: None,
            target: Some("zenko://sessions/abc123".into()),
            category: None,
            dir_alias: None,
            intent: None,
            extra_args: Vec::new(),
            detach: true,
        };
        assert!(normalize_virtual_target_uri(&mut bad_req).is_err());
    }

    #[test]
    fn desktop_open_matches_registered_app_executable_passed_in_target() {
        let dir = std::env::temp_dir().join(format!("zenko_launch_bin_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let bin = dir.join("demo-player");
        let song = dir.join("track.mp3");
        std::fs::write(&bin, b"#!/bin/sh\n").expect("write bin");
        std::fs::write(&song, b"mp3").expect("write song");

        let store = SqliteStore::open(dir.join("zenko.db")).expect("open");
        store
            .replace_probed_host_apps(&[zenko_core::HostApp {
                id: "demo-player".into(),
                name: "Demo Player".into(),
                category: HostAppCategory::Music,
                exec_argv: vec![bin.display().to_string()],
                mime_types: Vec::new(),
                description: "Test player".into(),
                keywords: Vec::new(),
                companion_clis: Vec::new(),
                is_gui: true,
                is_default: false,
                pinned: false,
                source: "xdg-user".into(),
                use_count: 0,
                verified: true,
                verified_at: chrono::Utc::now(),
            }])
            .expect("seed host app");

        let matched = match_registered_app_by_target_binary(&store, &bin.display().to_string());
        assert_eq!(matched.map(|a| a.id), Some("demo-player".to_string()));
        assert!(match_registered_app_by_target_binary(&store, &song.display().to_string()).is_none());

        let _ = std::fs::remove_dir_all(dir);
    }
}
