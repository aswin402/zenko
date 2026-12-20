use super::*;
use std::process::{Command, Stdio};
use zenko_browser::discovery::{
    browser_ipc_socket_path, discover_desktop_browser_binary, discover_webkit_sidecar,
};
use zenko_browser::profile_store::browser_doctor_report;
use zenko_browser::webkit::probe_standalone_browser_socket;
use zenko_core::{ZBROWSER_APP_ID, ZBROWSER_DESKTOP_BINARY, ZBROWSER_WEBKIT_SIDECAR_BINARY};

fn desktop_install_paths() -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")));
    let bin_path = home
        .as_ref()
        .map(|h| h.join(".local").join("bin").join(ZBROWSER_DESKTOP_BINARY));
    let desktop_path = xdg_data
        .as_ref()
        .map(|d| d.join("applications").join(format!("{ZBROWSER_APP_ID}.desktop")));
    let icon_path = xdg_data.as_ref().map(|d| {
        d.join("icons")
            .join("hicolor")
            .join("256x256")
            .join("apps")
            .join(format!("{ZBROWSER_APP_ID}.png"))
    });
    (bin_path, desktop_path, icon_path)
}

pub async fn run_browser_open(
    config_path: &Path,
    urls: Vec<String>,
    private: bool,
    new_window: bool,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let data_dir = cfg.resolved_data_dir();
    let bin = discover_desktop_browser_binary().ok_or_else(|| {
        anyhow::anyhow!(
            "`{ZBROWSER_DESKTOP_BINARY}` binary not found. Build it with `just build` or `just release`."
        )
    })?;

    let mut cmd = Command::new(&bin);
    cmd.arg("--standalone")
        .arg("--data-dir")
        .arg(&data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if private {
        cmd.arg("--private");
    }
    if new_window {
        cmd.arg("--new-window");
    }
    for u in &urls {
        let trimmed = u.trim();
        if !trimmed.is_empty() {
            cmd.arg(trimmed);
        }
    }

    let child = cmd
        .spawn()
        .with_context(|| format!("failed to launch {}", bin.display()))?;
    let pid = child.id();

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "binary": bin.display().to_string(),
                "pid": pid,
                "private": private,
                "new_window": new_window,
                "urls": urls,
                "socket_path": browser_ipc_socket_path(&data_dir).display().to_string(),
            }))?
        );
    } else {
        println!(
            "Launched Zenko Browser (pid={pid}, bin={})",
            bin.display()
        );
    }
    Ok(())
}

pub async fn run_browser_install(set_default: bool, json_out: bool) -> Result<()> {
    let bin = discover_desktop_browser_binary().ok_or_else(|| {
        anyhow::anyhow!(
            "`{ZBROWSER_DESKTOP_BINARY}` binary not found. Run `just release` (or `just build`) first."
        )
    })?;

    let mut cmd = Command::new(&bin);
    cmd.arg("--install-desktop");
    if set_default {
        cmd.arg("--set-default");
    }
    let output = cmd
        .output()
        .with_context(|| format!("failed to run {} --install-desktop", bin.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("desktop install failed: {}", stderr.trim());
    }
    let mut report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| json!({ "ok": true }));

    // Also mirror sibling `zenko-webkit` into `~/.local/bin` when present so standalone & sidecar stay in sync.
    if let Some(sidecar) = discover_webkit_sidecar()
        && let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
    {
        let bin_dir = home.join(".local").join("bin");
        let target_sidecar = bin_dir.join(ZBROWSER_WEBKIT_SIDECAR_BINARY);
        let src_c = std::fs::canonicalize(&sidecar).unwrap_or(sidecar);
        let dst_c = std::fs::canonicalize(&target_sidecar).ok();
        if dst_c.as_ref() != Some(&src_c) && std::fs::create_dir_all(&bin_dir).is_ok() {
            let tmp = bin_dir.join(format!(
                ".{ZBROWSER_WEBKIT_SIDECAR_BINARY}.tmp.{}",
                std::process::id()
            ));
            if std::fs::copy(&src_c, &tmp).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
                }
                if std::fs::rename(&tmp, &target_sidecar).is_ok()
                    && let Some(obj) = report.as_object_mut()
                {
                    obj.insert(
                        "sidecar_path".into(),
                        json!(target_sidecar.display().to_string()),
                    );
                }
            }
        }
    }

    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Installed Zenko Browser as a standalone Linux desktop app:");
        if let Some(p) = report.get("binary_path").and_then(Value::as_str) {
            println!("  Binary:  {p}");
        }
        if let Some(p) = report.get("desktop_file").and_then(Value::as_str) {
            println!("  Desktop: {p}");
        }
        if let Some(p) = report.get("icon_path").and_then(Value::as_str) {
            println!("  Icon:    {p}");
        }
        if set_default {
            let applied = report
                .get("set_default_applied")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            println!(
                "  Default: {}",
                match applied {
                    true => "set as default web browser",
                    false => "requested (xdg-settings unavailable or declined)",
                }
            );
        }
    }
    Ok(())
}

pub async fn run_browser_uninstall(json_out: bool) -> Result<()> {
    let mut removed = Vec::new();
    let (bin_path, desktop_path, icon_path) = desktop_install_paths();
    for path in [bin_path, desktop_path, icon_path].into_iter().flatten() {
        if path.exists() && std::fs::remove_file(&path).is_ok() {
            removed.push(path.display().to_string());
        }
    }
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "ok": true, "removed": removed }))?
        );
    } else if removed.is_empty() {
        println!("Zenko Browser desktop integration is not installed.");
    } else {
        println!("Removed Zenko Browser desktop integration (bookmarks & SecretVault preserved):");
        for r in &removed {
            println!("  - {r}");
        }
    }
    Ok(())
}

pub async fn run_browser_status(config_path: &Path, json_out: bool) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let data_dir = cfg.resolved_data_dir();
    let live = probe_standalone_browser_socket(&data_dir).await;
    let (bin_path, desktop_path, icon_path) = desktop_install_paths();
    let installed_bin = bin_path.as_ref().is_some_and(|p| p.exists());
    let installed_desktop = desktop_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|c| c.contains("Exec=") && !c.contains("NoDisplay=true"));

    let payload = json!({
        "desktop_installed": installed_bin && installed_desktop,
        "installed_binary": bin_path.map(|p| p.display().to_string()),
        "desktop_file": desktop_path.map(|p| p.display().to_string()),
        "icon_file": icon_path.map(|p| p.display().to_string()),
        "discovered_binary": discover_desktop_browser_binary().map(|p| p.display().to_string()),
        "standalone_live": live,
    });

    if json_out {
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        let running = payload["standalone_live"]["running"]
            .as_bool()
            .unwrap_or(false);
        println!(
            "Zenko Browser Desktop: {} · Live Instance: {}",
            match installed_bin && installed_desktop {
                true => "installed",
                false => "not installed (run `zenko browser install`)",
            },
            match running {
                true => "running (shared via UNIX socket)",
                false => "hibernated (0 MB RAM)",
            }
        );
        if running {
            let pid = payload["standalone_live"]["pid"]
                .as_u64()
                .map(|p| p.to_string())
                .unwrap_or_else(|| "?".into());
            let tabs = payload["standalone_live"]["tabs"]
                .as_array()
                .map(Vec::len)
                .unwrap_or(0);
            println!("  PID: {pid} · Open Tabs: {tabs}");
            if let Some(arr) = payload["standalone_live"]["tabs"].as_array() {
                for t in arr {
                    let marker = match t.get("active").and_then(Value::as_bool) {
                        Some(true) => "*",
                        _ => " ",
                    };
                    let title = t.get("title").and_then(Value::as_str).unwrap_or("");
                    let url = t.get("url").and_then(Value::as_str).unwrap_or("");
                    println!("  [{marker}] {title} — {url}");
                }
            }
        }
    }
    Ok(())
}

pub async fn run_browser_doctor(config_path: &Path, json_out: bool) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let data_dir = cfg.resolved_data_dir();
    let mut report = browser_doctor_report(&data_dir, &cfg.browser);
    let live = probe_standalone_browser_socket(&data_dir).await;
    if let Some(obj) = report.as_object_mut() {
        obj.insert("standalone_live".into(), live);
        obj.insert(
            "desktop_binary".into(),
            json!(discover_desktop_browser_binary().map(|p| p.display().to_string())),
        );
    }
    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }
    Ok(())
}
