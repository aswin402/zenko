//! CLI subcommands for Zenko's Host Environment Registry (`zenko host ...`).

use super::*;
use zenko_core::{
    HOST_DEFAULT_LIST_LIMIT, HostAppCategory, HostDirBookmark, HostDirSource, HostDirTrustTier,
    HostSnapshot, IPC_METHOD_HOST_BOOKMARK_DIR, IPC_METHOD_HOST_FORGET_PATTERN,
    IPC_METHOD_HOST_PIN_APP, IPC_METHOD_HOST_REFRESH, IPC_METHOD_HOST_REMOVE_DIR,
    IPC_METHOD_HOST_SNAPSHOT,
};

pub async fn run_host_status(config_path: &Path, refresh: bool, json_out: bool) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let method = match refresh {
        true => IPC_METHOD_HOST_REFRESH,
        false => IPC_METHOD_HOST_SNAPSHOT,
    };
    let snap: HostSnapshot = match ipc_call(&cfg, method, json!({ "ensure_fresh": true })).await {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid host snapshot from daemon")?
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            let ws = cfg.resolved_workspace_dir();
            zenko_memory::sync_host_environment(&store, &ws, refresh)?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }

    if let Some(ref p) = snap.profile {
        println!(
            "Host: {} ({}) | Distro: {} | Desktop: {} ({})",
            p.os,
            p.arch,
            if p.distro.is_empty() { "n/a" } else { &p.distro },
            if p.desktop_env.is_empty() { "n/a" } else { &p.desktop_env },
            p.display_server
        );
        println!(
            "Hardware: {} core(s) | {} MB RAM | GPU: {} | Audio: {} | Pkg: {} | Toolchains: {}",
            p.cpu_cores,
            p.total_ram_mb,
            if p.gpu_summary.is_empty() { "n/a" } else { &p.gpu_summary },
            if p.audio_stack.is_empty() { "n/a" } else { &p.audio_stack },
            if p.package_manager.is_empty() { "n/a" } else { &p.package_manager },
            p.toolchains.len()
        );
    }
    println!(
        "Registry: {} app(s) | {} directory bookmark(s) | {} learned app-task pattern(s)",
        snap.total_apps, snap.total_dirs, snap.total_patterns
    );
    if !snap.dirs.is_empty() {
        println!("\nDirectory Bookmarks:");
        for d in snap.dirs.iter().take(12) {
            println!(
                "  {:<16} -> {} [{} | {}]",
                d.alias,
                d.path,
                d.source.as_str(),
                if d.exists { "ok" } else { "missing" }
            );
        }
    }
    if !snap.patterns.is_empty() {
        println!("\nLearned App-Task Patterns:");
        for p in snap.patterns.iter().take(10) {
            println!(
                "  {:<18} -> app `{}`{} ({} ok / {} fail)",
                p.intent_key,
                p.app_id,
                p.dir_alias
                    .as_deref()
                    .map(|a| format!(" in `{a}`"))
                    .unwrap_or_default(),
                p.success_count,
                p.fail_count
            );
        }
    }
    Ok(())
}

pub async fn run_host_apps(
    config_path: &Path,
    query: Option<String>,
    category: Option<String>,
    limit: usize,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let store = SqliteStore::open(cfg.db_path())?;
    let ws = cfg.resolved_workspace_dir();
    let _ = zenko_memory::sync_host_environment(&store, &ws, false)?;
    let cat = category.as_deref().map(HostAppCategory::parse);
    let apps = store.list_host_apps(query.as_deref(), cat, limit.max(1))?;

    if json_out {
        println!("{}", serde_json::to_string_pretty(&apps)?);
        return Ok(());
    }
    println!("Host Applications ({}):", apps.len());
    for app in &apps {
        println!(
            "  {:<24} [{:<12}]{}{} -> {}",
            app.id,
            app.category.as_str(),
            if app.pinned { " [pinned]" } else { "" },
            if app.is_default { " [default]" } else { "" },
            app.exec_argv.join(" ")
        );
    }
    Ok(())
}

pub async fn run_host_bookmark_dir(
    config_path: &Path,
    alias: &str,
    path: &str,
    category: Option<String>,
    tags: Vec<String>,
    trust_tier: Option<String>,
    description: Option<String>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let cat = category.unwrap_or_else(|| "custom".into());
    let trust = trust_tier
        .as_deref()
        .map(HostDirTrustTier::parse)
        .unwrap_or(HostDirTrustTier::ReadWrite);
    let desc = description.unwrap_or_default();

    let bm: HostDirBookmark = match ipc_call(
        &cfg,
        IPC_METHOD_HOST_BOOKMARK_DIR,
        json!({
            "alias": alias,
            "path": path,
            "category": cat,
            "tags": tags,
            "trust_tier": trust.as_str(),
            "description": desc,
        }),
    )
    .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid bookmark response from daemon")?
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            let p = Path::new(path);
            if !p.is_dir() {
                anyhow::bail!("directory `{path}` does not exist on disk");
            }
            let canonical = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
            store.upsert_host_dir(&HostDirBookmark {
                alias: alias.to_string(),
                path: canonical.display().to_string(),
                category: cat,
                tags,
                trust_tier: trust,
                source: HostDirSource::User,
                description: desc,
                use_count: 1,
                exists: true,
                verified_at: Utc::now(),
            })?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&bm)?);
    } else {
        println!("Bookmarked `{}` -> {} [{}]", bm.alias, bm.path, bm.trust_tier.as_str());
    }
    Ok(())
}

pub async fn run_host_unbookmark_dir(
    config_path: &Path,
    alias: &str,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let deleted: bool = match ipc_call(&cfg, IPC_METHOD_HOST_REMOVE_DIR, json!({ "alias": alias }))
        .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            val.get("deleted").and_then(Value::as_bool).unwrap_or(false)
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            store.delete_host_dir(alias)?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&json!({ "alias": alias, "deleted": deleted }))?);
    } else if deleted {
        println!("Removed directory bookmark `{alias}`.");
    } else {
        println!("No directory bookmark found for `{alias}`.");
    }
    Ok(())
}

pub async fn run_host_pin_app(
    config_path: &Path,
    app_id: &str,
    unpin: bool,
    category: Option<String>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let pinned = !unpin;
    let res = match ipc_call(
        &cfg,
        IPC_METHOD_HOST_PIN_APP,
        json!({
            "app_id": app_id,
            "pinned": pinned,
            "category": category,
        }),
    )
    .await
    {
        Ok(resp) => unwrap_ipc_result(resp)?,
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            let ws = cfg.resolved_workspace_dir();
            let _ = zenko_memory::sync_host_environment(&store, &ws, false)?;
            let cat = category.as_deref().map(HostAppCategory::parse);
            let app = store
                .pin_host_app(app_id, pinned, cat)?
                .ok_or_else(|| anyhow::anyhow!("host app `{app_id}` not found"))?;
            serde_json::to_value(app)?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&res)?);
    } else {
        println!(
            "{} host app `{}`.",
            if pinned { "Pinned" } else { "Unpinned" },
            app_id
        );
    }
    Ok(())
}

pub async fn run_host_forget_pattern(
    config_path: &Path,
    intent_key: &str,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let deleted: bool = match ipc_call(
        &cfg,
        IPC_METHOD_HOST_FORGET_PATTERN,
        json!({ "intent_key": intent_key }),
    )
    .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            val.get("deleted").and_then(Value::as_bool).unwrap_or(false)
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            store.delete_host_app_pattern(intent_key)?
        }
    };

    let _ = HOST_DEFAULT_LIST_LIMIT;
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "intent_key": intent_key, "deleted": deleted }))?
        );
    } else if deleted {
        println!("Forgot app-task pattern `{intent_key}`.");
    } else {
        println!("No app-task pattern found for `{intent_key}`.");
    }
    Ok(())
}
