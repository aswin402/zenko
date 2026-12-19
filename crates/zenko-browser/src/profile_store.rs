//! Shared human + AI persistence for Zenko Browser:
//! - Persistent Bookmarks (`browser_bookmarks.json`)
//! - Sanitized Browsing History (`browser_history.json`, sensitive query tokens stripped)
//! - Encrypted Login Vault (`browser_logins.json` metadata + AES-256-GCM `SecretVault` passwords;
//!   raw passwords NEVER written to JSON, NEVER logged, and NEVER returned to LLM tool outputs)
//! - Browser Media / Codec / Profile Health Diagnostics (`browser_doctor_report`)

use crate::discovery::{
    discover_available_backends, discover_webkit_sidecar, is_webkit_lib_installed,
};
use chrono::Utc;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use zenko_core::{
    BrowserBookmark, BrowserConfig, BrowserDisplayMode, BrowserHistoryEntry, BrowserRecipe, Result,
    SavedLoginMeta, SecretVault, ZBROWSER_BATCH_MAX_STEPS, ZBROWSER_BOOKMARKS_FILENAME,
    ZBROWSER_BRIDGE_VERSION, ZBROWSER_HISTORY_FILENAME, ZBROWSER_HISTORY_MAX_ENTRIES,
    ZBROWSER_HISTORY_SENSITIVE_QUERY_KEYS, ZBROWSER_RECIPES_FILENAME,
    ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_SEARCH_BANGS, ZBROWSER_SEARCH_ENGINES,
    ZBROWSER_VAULT_LOGIN_KEY_PREFIX, ZenkoError, find_browser_search_engine,
    write_owner_only_atomic,
};

fn bookmarks_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_BOOKMARKS_FILENAME)
}

fn history_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_HISTORY_FILENAME)
}

fn logins_meta_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME)
}

fn recipes_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_RECIPES_FILENAME)
}

/// Extracts normalized lowercase host/domain from a URL or bare host string (zero regex).
pub fn extract_domain(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    let host = match host_port.starts_with('[') {
        true => host_port.find(']').map(|e| &host_port[1..e]).unwrap_or(""),
        false => host_port
            .rsplit_once(':')
            .map(|(h, _)| h)
            .unwrap_or(host_port),
    };
    host.trim()
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Strips sensitive OAuth/API/session query parameters before persisting URLs to browsing history.
pub fn sanitize_history_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    let (base, rest) = match trimmed.split_once('?') {
        Some((b, r)) => (b, r),
        None => return Some(trimmed.split('#').next().unwrap_or(trimmed).to_string()),
    };
    let query_part = rest.split('#').next().unwrap_or(rest);
    let kept: Vec<&str> = query_part
        .split('&')
        .filter(|pair| {
            let key = pair
                .split_once('=')
                .map(|(k, _)| k)
                .unwrap_or(pair)
                .trim()
                .to_ascii_lowercase();
            !key.is_empty()
                && !ZBROWSER_HISTORY_SENSITIVE_QUERY_KEYS
                    .iter()
                    .any(|s| key == *s || key.ends_with(&format!("_{s}")))
        })
        .collect();
    match kept.is_empty() {
        true => Some(base.to_string()),
        false => Some(format!("{base}?{}", kept.join("&"))),
    }
}

// ─── Bookmarks ───────────────────────────────────────────────────────────────

pub fn load_bookmarks(data_dir: &Path) -> Vec<BrowserBookmark> {
    let path = bookmarks_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserBookmark>>(&raw).unwrap_or_default()
}

fn save_bookmarks(data_dir: &Path, list: &[BrowserBookmark]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&bookmarks_path(data_dir), &bytes)?;
    Ok(())
}

pub fn list_bookmarks(data_dir: &Path, query: &str) -> Vec<BrowserBookmark> {
    let all = load_bookmarks(data_dir);
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|b| {
            b.title.to_ascii_lowercase().contains(&q)
                || b.url.to_ascii_lowercase().contains(&q)
                || b.folder.to_ascii_lowercase().contains(&q)
                || b.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

pub fn add_bookmark(
    data_dir: &Path,
    url: &str,
    title: Option<&str>,
    folder: Option<&str>,
    tags: Vec<String>,
) -> Result<BrowserBookmark> {
    let clean_url = url.trim();
    if !(clean_url.starts_with("http://") || clean_url.starts_with("https://")) {
        return Err(ZenkoError::Tool(
            "bookmark `url` must start with `http://` or `https://`".into(),
        ));
    }
    let mut list = load_bookmarks(data_dir);
    let clean_title = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            let dom = extract_domain(clean_url);
            match dom.is_empty() {
                true => clean_url.to_string(),
                false => dom,
            }
        });
    let clean_folder = folder.map(str::trim).unwrap_or("").to_string();
    let clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .take(12)
        .collect();

    if let Some(existing) = list.iter_mut().find(|b| b.url.eq_ignore_ascii_case(clean_url)) {
        existing.title = clean_title;
        if !clean_folder.is_empty() {
            existing.folder = clean_folder;
        }
        if !clean_tags.is_empty() {
            existing.tags = clean_tags;
        }
        let cloned = existing.clone();
        save_bookmarks(data_dir, &list)?;
        return Ok(cloned);
    }

    let item = BrowserBookmark {
        id: format!("bm_{}", zenko_core::new_id()),
        title: clean_title,
        url: clean_url.to_string(),
        folder: clean_folder,
        tags: clean_tags,
        created_at: Utc::now().to_rfc3339(),
    };
    list.insert(0, item.clone());
    save_bookmarks(data_dir, &list)?;
    Ok(item)
}

pub fn remove_bookmark(data_dir: &Path, id_or_url: &str) -> Result<bool> {
    let needle = id_or_url.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_bookmarks(data_dir);
    let before = list.len();
    list.retain(|b| b.id != needle && !b.url.eq_ignore_ascii_case(needle));
    let removed = list.len() < before;
    if removed {
        save_bookmarks(data_dir, &list)?;
    }
    Ok(removed)
}

// ─── Browsing History ────────────────────────────────────────────────────────

pub fn load_history(data_dir: &Path) -> Vec<BrowserHistoryEntry> {
    let Ok(raw) = std::fs::read_to_string(history_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserHistoryEntry>>(&raw).unwrap_or_default()
}

pub fn record_history_visit(data_dir: &Path, url: &str, title: &str) {
    let Some(clean_url) = sanitize_history_url(url) else {
        return;
    };
    let clean_title = title.trim();
    let now = Utc::now().to_rfc3339();
    let mut list = load_history(data_dir);
    if let Some(pos) = list.iter().position(|e| e.url == clean_url) {
        let mut entry = list.remove(pos);
        if !clean_title.is_empty() {
            entry.title = clean_title.to_string();
        }
        entry.visited_at = now;
        entry.visit_count = entry.visit_count.saturating_add(1);
        list.insert(0, entry);
    } else {
        list.insert(
            0,
            BrowserHistoryEntry {
                url: clean_url,
                title: clean_title.to_string(),
                visited_at: now,
                visit_count: 1,
            },
        );
    }
    if list.len() > ZBROWSER_HISTORY_MAX_ENTRIES {
        list.truncate(ZBROWSER_HISTORY_MAX_ENTRIES);
    }
    if let Ok(()) = std::fs::create_dir_all(data_dir)
        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
    {
        let _ = write_owner_only_atomic(&history_path(data_dir), &bytes);
    }
}

pub fn search_history(data_dir: &Path, query: &str, limit: usize) -> Vec<BrowserHistoryEntry> {
    let q = query.trim().to_ascii_lowercase();
    let cap = limit.clamp(1, 200);
    load_history(data_dir)
        .into_iter()
        .filter(|e| {
            q.is_empty()
                || e.url.to_ascii_lowercase().contains(&q)
                || e.title.to_ascii_lowercase().contains(&q)
        })
        .take(cap)
        .collect()
}

pub fn clear_history(data_dir: &Path) -> Result<usize> {
    let count = load_history(data_dir).len();
    let path = history_path(data_dir);
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    Ok(count)
}

// ─── Encrypted Saved Logins (AES-256-GCM SecretVault) ────────────────────────

pub fn load_login_metas(data_dir: &Path) -> Vec<SavedLoginMeta> {
    let Ok(raw) = std::fs::read_to_string(logins_meta_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<SavedLoginMeta>>(&raw).unwrap_or_default()
}

fn save_login_metas(data_dir: &Path, list: &[SavedLoginMeta]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&logins_meta_path(data_dir), &bytes)?;
    Ok(())
}

fn vault_key_for_login(id: &str) -> String {
    format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{id}")
}

/// Lists saved login metadata ONLY (never returns raw passwords).
pub fn list_saved_logins(data_dir: &Path, domain_or_query: &str) -> Vec<SavedLoginMeta> {
    let q = domain_or_query.trim().to_ascii_lowercase();
    let dom = extract_domain(domain_or_query);
    load_login_metas(data_dir)
        .into_iter()
        .filter(|m| {
            q.is_empty()
                || m.domain.contains(&q)
                || (!dom.is_empty() && (m.domain == dom || m.domain.ends_with(&format!(".{dom}")) || dom.ends_with(&format!(".{}", m.domain))))
                || m.username.to_ascii_lowercase().contains(&q)
                || m.label.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Encrypts `password` in Zenko's AES-256-GCM `SecretVault` and stores only non-secret metadata
/// in `browser_logins.json`. Deduplicates by `(domain, username)`.
pub fn save_encrypted_login(
    data_dir: &Path,
    vault: &SecretVault,
    domain_or_url: &str,
    username: &str,
    password: &str,
    label: Option<&str>,
    remember_session: bool,
) -> Result<SavedLoginMeta> {
    let domain = extract_domain(domain_or_url);
    if domain.is_empty() {
        return Err(ZenkoError::Tool(
            "saved login requires a valid `domain` or `url` (e.g. `youtube.com`)".into(),
        ));
    }
    let clean_user = username.trim();
    if clean_user.is_empty() {
        return Err(ZenkoError::Tool("saved login requires `username`".into()));
    }
    if password.is_empty() {
        return Err(ZenkoError::Tool("saved login requires non-empty `password`".into()));
    }
    let clean_url = match domain_or_url.trim().starts_with("http://")
        || domain_or_url.trim().starts_with("https://")
    {
        true => domain_or_url.trim().to_string(),
        false => format!("https://{domain}"),
    };
    let clean_label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("{domain} ({clean_user})"));

    let mut list = load_login_metas(data_dir);
    let now = Utc::now().to_rfc3339();
    if let Some(existing) = list
        .iter_mut()
        .find(|m| m.domain == domain && m.username.eq_ignore_ascii_case(clean_user))
    {
        vault.set(&vault_key_for_login(&existing.id), password)?;
        existing.url = clean_url;
        existing.label = clean_label;
        existing.remember_session = remember_session;
        existing.updated_at = now;
        let out = existing.clone();
        save_login_metas(data_dir, &list)?;
        return Ok(out);
    }

    let id = format!("lg_{}", zenko_core::new_id());
    vault.set(&vault_key_for_login(&id), password)?;
    let meta = SavedLoginMeta {
        id,
        domain,
        url: clean_url,
        username: clean_user.to_string(),
        label: clean_label,
        remember_session,
        updated_at: now,
    };
    list.insert(0, meta.clone());
    save_login_metas(data_dir, &list)?;
    Ok(meta)
}

pub fn delete_saved_login(
    data_dir: &Path,
    vault: &SecretVault,
    id_or_domain: &str,
) -> Result<bool> {
    let needle = id_or_domain.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let dom = extract_domain(needle);
    let mut list = load_login_metas(data_dir);
    let mut removed_ids: Vec<String> = Vec::new();
    list.retain(|m| {
        let hit = m.id == needle || (!dom.is_empty() && m.domain == dom);
        if hit {
            removed_ids.push(m.id.clone());
        }
        !hit
    });
    for rid in &removed_ids {
        let _ = vault.remove(&vault_key_for_login(rid));
    }
    if !removed_ids.is_empty() {
        save_login_metas(data_dir, &list)?;
    }
    Ok(!removed_ids.is_empty())
}

/// Resolves `(SavedLoginMeta, decrypted_password)` strictly for in-process browser autofill.
/// Callers MUST NEVER expose the returned password to LLM tool outputs or logs.
pub fn resolve_login_secret(
    data_dir: &Path,
    vault: &SecretVault,
    id_or_domain_or_url: &str,
    username_hint: Option<&str>,
) -> Result<(SavedLoginMeta, String)> {
    let needle = id_or_domain_or_url.trim();
    let dom = extract_domain(needle);
    let user_lc = username_hint
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let list = load_login_metas(data_dir);
    let matched = list
        .into_iter()
        .find(|m| {
            let id_or_dom_ok = m.id == needle
                || (!dom.is_empty()
                    && (m.domain == dom
                        || dom.ends_with(&format!(".{}", m.domain))
                        || m.domain.ends_with(&format!(".{dom}"))));
            let user_ok = user_lc
                .as_deref()
                .is_none_or(|u| m.username.to_ascii_lowercase() == u);
            id_or_dom_ok && user_ok
        })
        .ok_or_else(|| {
            ZenkoError::NotFound(format!(
                "no saved login found matching `{needle}` — save one first in WebUI Settings -> Browser or `zbrowser(action=\"credentials\", credential_op=\"save\")`"
            ))
        })?;
    let secret = vault
        .get(&vault_key_for_login(&matched.id))?
        .ok_or_else(|| {
            ZenkoError::NotFound(format!(
                "encrypted password entry for `{}` ({}) missing from SecretVault",
                matched.domain, matched.username
            ))
        })?;
    Ok((matched, secret.to_string()))
}

// ─── Deterministic Multi-Step Recipes (`browser_recipes.json`) ──────────────

pub fn load_recipes(data_dir: &Path) -> Vec<BrowserRecipe> {
    let path = recipes_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserRecipe>>(&raw).unwrap_or_default()
}

fn save_recipes(data_dir: &Path, list: &[BrowserRecipe]) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&recipes_path(data_dir), &bytes)
}

pub fn list_recipes(data_dir: &Path, query: &str) -> Vec<BrowserRecipe> {
    let q = query.trim().to_ascii_lowercase();
    load_recipes(data_dir)
        .into_iter()
        .filter(|r| {
            q.is_empty()
                || r.name.to_ascii_lowercase().contains(&q)
                || r.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn get_recipe(data_dir: &Path, id_or_name: &str) -> Option<BrowserRecipe> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    load_recipes(data_dir)
        .into_iter()
        .find(|r| r.id.eq_ignore_ascii_case(&needle) || r.name.eq_ignore_ascii_case(&needle))
}

pub fn save_recipe(
    data_dir: &Path,
    name: &str,
    description: Option<&str>,
    steps: Vec<Value>,
) -> Result<BrowserRecipe> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(ZenkoError::Tool("recipe `name` cannot be empty".into()));
    }
    if steps.is_empty() {
        return Err(ZenkoError::Tool(
            "recipe requires at least one step in `batch_steps`".into(),
        ));
    }
    if steps.len() > ZBROWSER_BATCH_MAX_STEPS {
        return Err(ZenkoError::Tool(format!(
            "recipe exceeds max {} steps (got {})",
            ZBROWSER_BATCH_MAX_STEPS,
            steps.len()
        )));
    }
    // Strip raw passwords from any saved recipe step so recipes never persist secrets on disk.
    let sanitized_steps: Vec<Value> = steps
        .into_iter()
        .map(|mut s| {
            if let Some(obj) = s.as_object_mut() {
                obj.remove("password");
            }
            s
        })
        .collect();
    let clean_desc = description.map(str::trim).unwrap_or("").to_string();
    let now = Utc::now().to_rfc3339();
    let mut list = load_recipes(data_dir);
    if let Some(existing) = list
        .iter_mut()
        .find(|r| r.name.eq_ignore_ascii_case(clean_name))
    {
        existing.description = clean_desc;
        existing.steps = sanitized_steps;
        existing.updated_at = now;
        let out = existing.clone();
        save_recipes(data_dir, &list)?;
        return Ok(out);
    }
    let recipe = BrowserRecipe {
        id: format!("rc_{}", zenko_core::new_id()),
        name: clean_name.to_string(),
        description: clean_desc,
        steps: sanitized_steps,
        created_at: now.clone(),
        updated_at: now,
        run_count: 0,
    };
    list.insert(0, recipe.clone());
    save_recipes(data_dir, &list)?;
    Ok(recipe)
}

pub fn record_recipe_run(data_dir: &Path, id_or_name: &str) {
    let needle = id_or_name.trim();
    if needle.is_empty() {
        return;
    }
    let mut list = load_recipes(data_dir);
    let mut changed = false;
    for r in &mut list {
        if r.id.eq_ignore_ascii_case(needle) || r.name.eq_ignore_ascii_case(needle) {
            r.run_count = r.run_count.saturating_add(1);
            r.updated_at = Utc::now().to_rfc3339();
            changed = true;
            break;
        }
    }
    if changed {
        let _ = save_recipes(data_dir, &list);
    }
}

pub fn delete_recipe(data_dir: &Path, id_or_name: &str) -> Result<bool> {
    let needle = id_or_name.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_recipes(data_dir);
    let before = list.len();
    list.retain(|r| !r.id.eq_ignore_ascii_case(needle) && !r.name.eq_ignore_ascii_case(needle));
    let removed = list.len() != before;
    if removed {
        save_recipes(data_dir, &list)?;
    }
    Ok(removed)
}

// ─── Browser Doctor / Diagnostics ────────────────────────────────────────────

/// Runs fast non-blocking host diagnostics for Zenko Browser (GStreamer codecs, WebKit2GTK
/// presence, profile cookie persistence, search engine, bookmarks/history/vault counts).
pub fn browser_doctor_report(data_dir: &Path, cfg: &BrowserConfig) -> Value {
    let default_mode = BrowserDisplayMode::parse(&cfg.default_mode).unwrap_or_default();
    let available_backends = discover_available_backends(cfg, default_mode);
    let webkit_sidecar = discover_webkit_sidecar().map(|p| p.display().to_string());
    let webkit_lib_installed = is_webkit_lib_installed();
    let profile_dir = data_dir
        .join(zenko_core::ZBROWSER_PROFILES_DIR_NAME)
        .join(&cfg.default_profile);
    let cookies_db = profile_dir.join("webkit_data").join("cookies.sqlite");
    let cookies_db_bytes = std::fs::metadata(&cookies_db).map(|m| m.len()).unwrap_or(0);

    let gst_codecs = probe_gstreamer_codecs();
    let search_eng = find_browser_search_engine(&cfg.search_engine);

    let mut recommendations: Vec<String> = Vec::new();
    if !webkit_lib_installed {
        recommendations.push(
            "Install `libwebkit2gtk-4.1` so Zenko Browser (`zenko-webkit`) can run natively.".into(),
        );
    }
    if gst_codecs.get("available").and_then(Value::as_bool) == Some(true) {
        if gst_codecs.get("h264").and_then(Value::as_bool) != Some(true)
            || gst_codecs.get("aac").and_then(Value::as_bool) != Some(true)
        {
            recommendations.push(
                "Install GStreamer codec packs (`gstreamer1.0-libav`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, `gstreamer1.0-plugins-ugly`) for full YouTube/H.264/AAC playback.".into(),
            );
        }
    }
    if !cfg.remember_sessions {
        recommendations.push(
            "Enable `remember_sessions` in Browser Settings so YouTube/Google logins persist across restarts.".into(),
        );
    }

    json!({
        "ok": true,
        "bridge_version": ZBROWSER_BRIDGE_VERSION,
        "configured_backend": cfg.backend,
        "priority_order": cfg.priority_order,
        "default_mode": cfg.default_mode,
        "available_backends": available_backends,
        "webkit_sidecar": webkit_sidecar,
        "webkit_lib_installed": webkit_lib_installed,
        "search_engine": {
            "id": search_eng.id,
            "label": search_eng.label,
            "home_url": search_eng.home_url,
            "privacy_note": search_eng.privacy_note,
        },
        "available_search_engines": ZBROWSER_SEARCH_ENGINES.iter().map(|e| json!({
            "id": e.id,
            "label": e.label,
            "home_url": e.home_url,
            "privacy_note": e.privacy_note,
        })).collect::<Vec<_>>(),
        "remember_sessions": cfg.remember_sessions,
        "save_history": cfg.save_history,
        "stealth_fidelity": cfg.stealth_fidelity,
        "debug_logging": cfg.debug_logging,
        "headless_fast_engine": cfg.headless_fast_engine,
        "auto_domain_routing": cfg.auto_domain_routing,
        "domain_hints_count": zenko_core::ZBROWSER_DOMAIN_ENGINE_HINTS.len(),
        "block_trackers": cfg.block_trackers,
        "mute_audio_in_gui": cfg.mute_audio_in_gui,
        "profile_dir": profile_dir.display().to_string(),
        "cookies_db_exists": cookies_db.exists(),
        "cookies_db_bytes": cookies_db_bytes,
        "bookmarks_count": load_bookmarks(data_dir).len(),
        "history_count": load_history(data_dir).len(),
        "saved_logins_count": load_login_metas(data_dir).len(),
        "recipes_count": load_recipes(data_dir).len(),
        "search_bangs_count": ZBROWSER_SEARCH_BANGS.len(),
        "gstreamer_codecs": gst_codecs,
        "recommendations": recommendations,
    })
}

fn probe_gstreamer_codecs() -> Value {
    let Ok(out) = std::process::Command::new("gst-inspect-1.0").output() else {
        return json!({ "available": false });
    };
    if !out.status.success() {
        return json!({ "available": false });
    }
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    json!({
        "available": true,
        "libav": text.contains("libav:"),
        "h264": text.contains("avdec_h264") || text.contains("openh264dec") || text.contains("vah264dec"),
        "vp9": text.contains("vp9dec") || text.contains("avdec_vp9") || text.contains("vavp9dec"),
        "aac": text.contains("avdec_aac") || text.contains("faad:"),
        "opus": text.contains("opusdec") || text.contains("avdec_opus"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_history_and_encrypted_logins_roundtrip_without_plaintext_password() {
        let tmp = std::env::temp_dir().join(format!("zenko_prof_store_{}", zenko_core::new_id()));
        let _ = std::fs::create_dir_all(&tmp);
        let vault = SecretVault::open(tmp.join("vault.enc"), tmp.join("vault.key"));

        let bm = add_bookmark(
            &tmp,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Some("Test Video"),
            Some("Media"),
            vec!["music".into()],
        )
        .expect("add bookmark");
        assert_eq!(list_bookmarks(&tmp, "media").len(), 1);
        assert!(remove_bookmark(&tmp, &bm.id).expect("remove bookmark"));
        assert!(list_bookmarks(&tmp, "").is_empty());

        record_history_visit(
            &tmp,
            "https://example.com/app?page=2&access_token=SECRET123&code=OAUTH99",
            "App Page",
        );
        let hist = search_history(&tmp, "example.com", 10);
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].url, "https://example.com/app?page=2");
        assert!(!hist[0].url.contains("SECRET123"));
        assert!(!hist[0].url.contains("OAUTH99"));

        let meta = save_encrypted_login(
            &tmp,
            &vault,
            "https://accounts.youtube.com/signin",
            "alice@example.com",
            "SuperSecretPass!99",
            Some("YouTube Main"),
            true,
        )
        .expect("save encrypted login");
        assert_eq!(meta.domain, "accounts.youtube.com");

        // Verify metadata file NEVER contains the raw password!
        let meta_raw = std::fs::read_to_string(logins_meta_path(&tmp)).expect("meta json");
        assert!(!meta_raw.contains("SuperSecretPass!99"));

        let (resolved_meta, resolved_pw) =
            resolve_login_secret(&tmp, &vault, "https://accounts.youtube.com/", None)
                .expect("resolve secret");
        assert_eq!(resolved_meta.username, "alice@example.com");
        assert_eq!(resolved_pw, "SuperSecretPass!99");

        assert!(delete_saved_login(&tmp, &vault, &meta.id).expect("delete login"));
        assert!(list_saved_logins(&tmp, "").is_empty());

        let rec = save_recipe(
            &tmp,
            "daily-check",
            Some("Open docs and read tree"),
            vec![
                json!({"action": "navigate", "url": "https://example.com", "password": "SHOULD_BE_STRIPPED"}),
                json!({"action": "tree", "axtree": true}),
            ],
        )
        .expect("save recipe");
        assert_eq!(rec.steps.len(), 2);
        assert!(rec.steps[0].get("password").is_none());
        assert_eq!(list_recipes(&tmp, "daily").len(), 1);
        record_recipe_run(&tmp, "daily-check");
        assert_eq!(get_recipe(&tmp, "daily-check").unwrap().run_count, 1);
        assert!(delete_recipe(&tmp, &rec.id).expect("delete recipe"));
        assert!(list_recipes(&tmp, "").is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
