//! `zenko-browser` — Native Rust dual-mode (Headless + GUI + Attach) agentic browser manager.
//! Features lazy on-demand launch, event-driven idle auto-hibernation to 0 MB RAM,
//! Headless <-> GUI switching with persistent profile/tab handoff, SSRF validation,
//! Vault secret scrubbing, and SPA rendering support for `zsearch`.

pub mod axtree;
pub mod backend;
pub mod bench;
pub mod bidi;
pub mod cdp;
pub mod discovery;
pub mod flow;
pub mod har;
pub mod png_diff;
pub mod profile_store;
pub mod ssrf;
pub mod webkit;

use crate::axtree::{compress_ax_tree_with_limit, diff_snapshots, fingerprint_text};
use crate::backend::{BrowserBackend, CdpEngineFlavor, LaunchSpec};
use crate::bidi::BidiBackend;
use crate::cdp::{CdpBackend, is_cdp_method_denied};
use crate::discovery::{
    discover_available_backends, discover_chromium_binary, discover_firefox_binary,
    discover_lightpanda_binary, discover_moli_binary, discover_named_chromium_binary,
    discover_obscura_binary, discover_running_cdp_endpoint, discover_safari_binary,
    discover_webkit_sidecar, is_webkit_lib_installed, is_webkit_ready,
};
use crate::har::build_har_1_2;
use crate::png_diff::{decode_png_rgba, diff_png_bytes};
use crate::ssrf::validate_browser_url;
use crate::webkit::WebKitBackend;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};
use zenko_core::{
    BrowserAction, BrowserBackendKind, BrowserConfig, BrowserDisplayMode, BrowserDownloadInfo,
    BrowserEmulateSpec, BrowserRecipe, BrowserRouteRule, BrowserRuntimeStatus, BrowserTabInfo,
    BrowserThemeColors, HUB_SUBDIR_ARTIFACTS_DOWNLOADS, HUB_SUBDIR_ARTIFACTS_STATES, Result,
    SecretVault, ZBROWSER_AUTO_SUSPEND_PSS_GUI_MB, ZBROWSER_AUTO_SUSPEND_PSS_HEADLESS_MB,
    ZBROWSER_BACKEND_FAILURE_COOLDOWN_SECS, ZBROWSER_BACKEND_ID_CDP, ZBROWSER_BACKEND_ID_FIREFOX,
    ZBROWSER_BACKEND_ID_LIGHTPANDA, ZBROWSER_BACKEND_ID_MOLI, ZBROWSER_BACKEND_ID_OBSCURA,
    ZBROWSER_BACKEND_ID_WEBKIT, ZBROWSER_DEAD_CHANNEL_MARKERS,
    ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ZBROWSER_DEFAULT_MAX_CHARS,
    ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS, ZBROWSER_DEFAULT_PRIORITY_ORDER, ZBROWSER_DEFAULT_PROFILE,
    ZBROWSER_DEFAULT_WAIT_TIMEOUT_SECS, ZBROWSER_DOMAIN_ENGINE_HINTS,
    ZBROWSER_EVAL_JS_STMT_PREFIXES, ZBROWSER_HARD_MAX_CHARS, ZBROWSER_HEADLESS_FAST_ENGINES,
    ZBROWSER_INSPECTOR_DEFAULT_LIMIT, ZBROWSER_INSPECTOR_MAX_LIMIT,
    ZBROWSER_MAX_ACTION_TIMEOUT_SECS, ZBROWSER_MAX_VIEWPORT, ZBROWSER_MIN_MAX_CHARS,
    ZBROWSER_MIN_VIEWPORT, ZBROWSER_PARALLEL_FANOUT_MAX_URLS, ZBROWSER_PROFILES_DIR_NAME,
    ZBROWSER_RECORDER_MAX_STEPS, ZBROWSER_RESOURCE_POLICY_AGENT_DEFAULT_PATTERNS, ZBROWSER_RESOURCE_POLICY_TEXT_ONLY_PATTERNS,
    ZBROWSER_SENSITIVE_ACTION_KEYWORDS, ZBROWSER_SENSITIVE_COOKIE_TOKENS, ZBROWSER_TASTE_VIEWPORTS,
    ZBROWSER_WATCHDOG_NO_CHANGE_THRESHOLD, ZBROWSER_WATCHDOG_REPEAT_THRESHOLD,
    ZBROWSER_WATCHDOG_TRACKED_METHODS, ZenkoError, sanitize_untrusted_markup, scrub_secrets,
};

#[derive(Debug, Clone)]
pub struct RenderedSpaPage {
    pub title: Option<String>,
    pub markdown: String,
    pub html: String,
}

#[derive(Debug, Clone)]
struct TabRuntimeMeta {
    workspace: String,
    isolated: bool,
    last_used: Instant,
    suspended_url: Option<String>,
    suspended_title: Option<String>,
    last_action: Option<String>,
}

/// Deterministic `browser-use`-inspired stuck-state & no-op action watchdog.
/// Tracks consecutive zero-effect actions and repeated failing target signatures per session,
/// emitting a targeted recovery hint instead of letting an agent loop blindly.
#[derive(Debug, Default, Clone)]
pub struct ActionWatchdog {
    pub consecutive_no_change: u8,
    pub repeated_sig_count: u8,
    pub last_url: String,
    pub last_action_sig: String,
}

impl ActionWatchdog {
    pub fn reset(&mut self) {
        self.consecutive_no_change = 0;
        self.repeated_sig_count = 0;
        self.last_action_sig.clear();
    }

    pub fn record_outcome(
        &mut self,
        method: &str,
        target_sig: &str,
        url: &str,
        no_change: bool,
        had_error: bool,
    ) -> Option<String> {
        let url_trimmed = url.trim();
        let url_changed =
            !url_trimmed.is_empty() && !self.last_url.is_empty() && self.last_url != url_trimmed;
        if !url_trimmed.is_empty() {
            self.last_url = url_trimmed.to_string();
        }

        if url_changed {
            self.reset();
            return None;
        }

        let sig = format!("{method}:{target_sig}");
        if !sig.is_empty() && sig == self.last_action_sig {
            self.repeated_sig_count = self.repeated_sig_count.saturating_add(1);
        } else {
            self.last_action_sig = sig;
            self.repeated_sig_count = 1;
        }

        if no_change || had_error {
            self.consecutive_no_change = self.consecutive_no_change.saturating_add(1);
        } else {
            self.consecutive_no_change = 0;
            return None;
        }

        if self.consecutive_no_change >= ZBROWSER_WATCHDOG_NO_CHANGE_THRESHOLD
            || self.repeated_sig_count >= ZBROWSER_WATCHDOG_REPEAT_THRESHOLD
        {
            let loc = match self.last_url.is_empty() {
                true => "current page",
                false => self.last_url.as_str(),
            };
            return Some(format!(
                "Watchdog: {} consecutive action(s) produced zero DOM/URL progress on {loc} (last=`{method}`). Stop repeating the same target; instead check for occluding modals/cookie banners via `page_agent(page_agent_op=\"observe\")`, inspect iframes (`frame(frame_op=\"list\")`), scroll the container, try `compositor=true` / `force=true`, or capture `screenshot(annotated=true)`.",
                self.consecutive_no_change.max(self.repeated_sig_count)
            ));
        }
        None
    }
}

struct ActiveSession {
    backend: Box<dyn BrowserBackend>,
    profile: String,
    last_used: Instant,
    last_action: Option<String>,
    tab_meta: HashMap<String, TabRuntimeMeta>,
    workspace_active_tab: HashMap<String, String>,
    ax_backend_nodes: HashMap<String, i64>,
    last_known_urls: Vec<String>,
    last_overlay_payload: Option<String>,
    watchdog: ActionWatchdog,
    recorded_steps: VecDeque<Value>,
}

/// Thread-safe, `0 MB` idle browser controller shared across `zbrowser`, `zsearch`, and WebUI.
pub struct BrowserManager {
    data_dir: PathBuf,
    downloads_dir: PathBuf,
    states_dir: PathBuf,
    config: Arc<RwLock<BrowserConfig>>,
    theme: Arc<RwLock<BrowserThemeColors>>,
    vault: Arc<SecretVault>,
    session: Arc<Mutex<Option<ActiveSession>>>,
    backend_failures: Arc<Mutex<HashMap<(BrowserBackendKind, BrowserDisplayMode), Instant>>>,
    baselines: Arc<Mutex<HashMap<String, String>>>,
    visual_baselines: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    activity_wake: Arc<Notify>,
}

impl BrowserManager {
    pub fn new(
        data_dir: PathBuf,
        config: Arc<RwLock<BrowserConfig>>,
        vault: Arc<SecretVault>,
    ) -> Arc<Self> {
        let downloads_dir = data_dir.join(HUB_SUBDIR_ARTIFACTS_DOWNLOADS);
        let states_dir = data_dir.join(HUB_SUBDIR_ARTIFACTS_STATES);
        Self::new_with_dirs(data_dir, downloads_dir, states_dir, config, vault)
    }

    pub fn new_with_hub(
        data_dir: PathBuf,
        hub_dir: PathBuf,
        config: Arc<RwLock<BrowserConfig>>,
        vault: Arc<SecretVault>,
    ) -> Arc<Self> {
        let downloads_dir = hub_dir.join(HUB_SUBDIR_ARTIFACTS_DOWNLOADS);
        let states_dir = hub_dir.join(HUB_SUBDIR_ARTIFACTS_STATES);
        Self::new_with_dirs(data_dir, downloads_dir, states_dir, config, vault)
    }

    fn new_with_dirs(
        data_dir: PathBuf,
        downloads_dir: PathBuf,
        states_dir: PathBuf,
        config: Arc<RwLock<BrowserConfig>>,
        vault: Arc<SecretVault>,
    ) -> Arc<Self> {
        let mgr = Arc::new(Self {
            data_dir,
            downloads_dir,
            states_dir,
            config,
            theme: Arc::new(RwLock::new(BrowserThemeColors::default())),
            vault,
            session: Arc::new(Mutex::new(None)),
            backend_failures: Arc::new(Mutex::new(HashMap::new())),
            baselines: Arc::new(Mutex::new(HashMap::new())),
            visual_baselines: Arc::new(Mutex::new(HashMap::new())),
            activity_wake: Arc::new(Notify::new()),
        });
        Self::spawn_idle_reaper(mgr.clone());
        mgr
    }

    pub fn current_config(&self) -> BrowserConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn current_theme(&self) -> BrowserThemeColors {
        self.theme
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Synchronously sets the initial active theme palette (used during runtime bootstrap).
    pub fn set_theme_colors(&self, theme: BrowserThemeColors) {
        if let Ok(mut guard) = self.theme.write() {
            *guard = theme;
        }
    }

    /// Updates Zenko's active theme palette for native Zenko Browser chrome & live in-page overlay.
    pub async fn update_theme(&self, theme: BrowserThemeColors) {
        if let Ok(mut guard) = self.theme.write() {
            *guard = theme.clone();
        }
        let cfg = self.current_config();
        let mut guard = self.session.lock().await;
        if let Some(active) = guard.as_mut()
            && active.backend.is_alive()
        {
            active.last_overlay_payload = None;
            let _ = active.backend.update_theme(&theme).await;
            Self::sync_overlay_locked(active, &cfg, &theme).await;
        }
    }

    /// Pushes updated `[browser].overlay` settings live into an open GUI browser session.
    pub async fn sync_overlay(&self) {
        let cfg = self.current_config();
        let theme = self.current_theme();
        let mut guard = self.session.lock().await;
        if let Some(active) = guard.as_mut()
            && active.backend.is_alive()
        {
            active.last_overlay_payload = None;
            Self::sync_overlay_locked(active, &cfg, &theme).await;
        }
    }

    fn overlay_payload(cfg: &BrowserConfig, theme: &BrowserThemeColors, active: bool) -> Value {
        json!({
            "beam_enabled": cfg.overlay.beam_enabled,
            "beam_style": cfg.overlay.beam_style,
            "beam_color_variant": cfg.overlay.beam_color_variant,
            "beam_strength": cfg.overlay.beam_strength,
            "cursor_enabled": cfg.overlay.cursor_enabled,
            "cursor_style": cfg.overlay.cursor_style,
            "cursor_size_px": cfg.overlay.cursor_size_px,
            "floating_menu_enabled": cfg.overlay.floating_menu_enabled,
            "floating_menu_position": cfg.overlay.floating_menu_position,
            "page_agent_hud": cfg.overlay.page_agent_hud,
            "theme": theme,
            "active": active,
        })
    }

    async fn sync_overlay_locked(
        active: &mut ActiveSession,
        cfg: &BrowserConfig,
        theme: &BrowserThemeColors,
    ) {
        if active.backend.mode() != BrowserDisplayMode::Gui {
            return;
        }
        let payload = Self::overlay_payload(cfg, theme, true);
        let Ok(arg_json) = serde_json::to_string(&payload) else {
            return;
        };
        if active.last_overlay_payload.as_deref() == Some(arg_json.as_str()) {
            return;
        }
        let _ = active.backend.set_overlay(&payload).await;
        // `webkit2gtk` already injects `configureOverlay` in its native `set_overlay` RPC
        // (and replays it automatically on `load-changed`); avoid a redundant second IPC eval.
        if active.backend.backend_name() != ZBROWSER_BACKEND_ID_WEBKIT {
            let _ = active
                .backend
                .eval_bridge(
                    &format!("window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({arg_json})"),
                    4,
                )
                .await;
        }
        active.last_overlay_payload = Some(arg_json);
    }

    /// Event-driven two-stage idle reaper: auto-suspends inactive background tabs after
    /// `tab_suspend_secs` (reclaiming their renderer processes) and hibernates the whole
    /// browser back to 0 MB RAM after `idle_timeout_secs` — zero busy-polling.
    fn spawn_idle_reaper(mgr: Arc<Self>) {
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        tokio::spawn(async move {
            loop {
                mgr.activity_wake.notified().await;
                let mut suspend_checked = false;
                loop {
                    let cfg = mgr.current_config();
                    let timeout_secs = cfg.idle_timeout_secs;
                    let suspend_secs = cfg.tab_suspend_secs;
                    if timeout_secs == 0 && (suspend_secs == 0 || suspend_checked) {
                        break;
                    }
                    let (next_wait, do_hibernate, do_suspend) = {
                        let guard = mgr.session.lock().await;
                        let Some(active) = guard.as_ref() else {
                            break;
                        };
                        let hibernate_wait = (timeout_secs > 0).then(|| {
                            let limit = Duration::from_secs(timeout_secs.max(30));
                            limit.saturating_sub(active.last_used.elapsed())
                        });
                        let suspend_wait = (suspend_secs > 0 && !suspend_checked)
                            .then(|| {
                                let unsuspended: Vec<Instant> = active
                                    .tab_meta
                                    .values()
                                    .filter(|m| m.suspended_url.is_none())
                                    .map(|m| m.last_used)
                                    .collect();
                                if unsuspended.len() < 2 {
                                    return None;
                                }
                                let newest = unsuspended.iter().copied().max();
                                let oldest_bg = unsuspended
                                    .into_iter()
                                    .filter(|t| Some(*t) != newest)
                                    .min()?;
                                let limit = Duration::from_secs(suspend_secs.max(15));
                                Some(limit.saturating_sub(oldest_bg.elapsed()))
                            })
                            .flatten();

                        match (hibernate_wait, suspend_wait) {
                            (Some(hw), Some(sw)) if hw <= sw => (hw, hw.is_zero(), false),
                            (Some(_), Some(sw)) => (sw, false, sw.is_zero()),
                            (Some(hw), None) => (hw, hw.is_zero(), false),
                            (None, Some(sw)) => (sw, false, sw.is_zero()),
                            (None, None) => break,
                        }
                    };
                    if do_hibernate {
                        if Self::should_defer_gui_hibernation(&mgr).await {
                            continue;
                        }
                        let _ = mgr.close().await;
                        break;
                    }
                    if do_suspend {
                        let mut guard = mgr.session.lock().await;
                        let count = match guard.as_mut() {
                            Some(active) => {
                                Self::suspend_stale_tabs_locked(active, suspend_secs.max(15)).await
                            }
                            None => break,
                        };
                        if count == 0 {
                            suspend_checked = true;
                        }
                        continue;
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(next_wait) => {
                            let (should_close, should_suspend) = {
                                let guard = mgr.session.lock().await;
                                let Some(active) = guard.as_ref() else {
                                    break;
                                };
                                let close = timeout_secs > 0
                                    && active.last_used.elapsed()
                                        >= Duration::from_secs(timeout_secs.max(30));
                                let suspend = !close
                                    && suspend_secs > 0
                                    && !suspend_checked
                                    && active
                                        .tab_meta
                                        .values()
                                        .filter(|m| m.suspended_url.is_none())
                                        .count()
                                        >= 2;
                                (close, suspend)
                            };
                            if should_close {
                                if Self::should_defer_gui_hibernation(&mgr).await {
                                    continue;
                                }
                                let _ = mgr.close().await;
                                break;
                            }
                            if should_suspend {
                                let mut guard = mgr.session.lock().await;
                                let count = match guard.as_mut() {
                                    Some(active) => {
                                        Self::suspend_stale_tabs_locked(
                                            active,
                                            suspend_secs.max(15),
                                        )
                                        .await
                                    }
                                    None => break,
                                };
                                if count == 0 {
                                    suspend_checked = true;
                                }
                            }
                        }
                        _ = mgr.activity_wake.notified() => {
                            suspend_checked = false;
                        }
                    }
                }
            }
        });
    }

    /// Keeps a visible desktop GUI browser alive while a human has taken over or a tab is
    /// actively playing audio/video (e.g. YouTube playback) instead of closing it mid-session.
    async fn should_defer_gui_hibernation(mgr: &Arc<Self>) -> bool {
        let mut guard = mgr.session.lock().await;
        let Some(active) = guard.as_mut() else {
            return false;
        };
        if active.backend.mode() != BrowserDisplayMode::Gui {
            return false;
        }
        let keep_alive = active.backend.is_human_takeover()
            || active
                .backend
                .list_tabs()
                .await
                .map(|tabs| tabs.iter().any(|t| t.playing_audio))
                .unwrap_or(false);
        if keep_alive {
            active.last_used = Instant::now();
        }
        keep_alive
    }

    fn sanitize_profile_name(raw: Option<&str>, fallback: &str) -> String {
        let src = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(fallback);
        let clean: String = src
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(40)
            .collect();
        match clean.is_empty() {
            true => ZBROWSER_DEFAULT_PROFILE.to_string(),
            false => clean,
        }
    }

    fn profile_dir_for(&self, profile: &str) -> PathBuf {
        self.data_dir
            .join(ZBROWSER_PROFILES_DIR_NAME)
            .join(profile)
    }

    fn scrub_output(&self, raw: &str) -> String {
        let secrets = self.vault.all_values();
        scrub_secrets(&sanitize_untrusted_markup(raw), &secrets)
    }

    fn touch_activity(&self) {
        self.activity_wake.notify_one();
    }

    fn sanitize_workspace(raw: Option<&str>) -> String {
        let src = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(ZBROWSER_DEFAULT_PROFILE);
        let clean: String = src
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .take(48)
            .collect();
        match clean.is_empty() {
            true => ZBROWSER_DEFAULT_PROFILE.to_string(),
            false => clean,
        }
    }

    fn remember_tabs_urls(active: &mut ActiveSession, tabs: &[BrowserTabInfo]) {
        let urls: Vec<String> = tabs
            .iter()
            .filter_map(|t| {
                let u = t.url.trim();
                (u.starts_with("http://") || u.starts_with("https://")).then(|| u.to_string())
            })
            .collect();
        if !urls.is_empty() {
            active.last_known_urls = urls;
        }
    }

    fn record_known_url(active: &mut ActiveSession, url: &str) {
        let u = url.trim();
        if !(u.starts_with("http://") || u.starts_with("https://")) {
            return;
        }
        if active.last_known_urls.is_empty() {
            active.last_known_urls.push(u.to_string());
        } else {
            active.last_known_urls[0] = u.to_string();
        }
    }

    fn record_tab_activity(
        active: &mut ActiveSession,
        tab_id: &str,
        workspace: Option<&str>,
        action_label: &str,
    ) {
        let now = Instant::now();
        active.last_used = now;
        active.last_action = Some(action_label.to_string());
        let ws_clean = workspace.map(|w| Self::sanitize_workspace(Some(w)));
        let entry = active
            .tab_meta
            .entry(tab_id.to_string())
            .or_insert_with(|| TabRuntimeMeta {
                workspace: ws_clean
                    .clone()
                    .unwrap_or_else(|| ZBROWSER_DEFAULT_PROFILE.to_string()),
                isolated: false,
                last_used: now,
                suspended_url: None,
                suspended_title: None,
                last_action: None,
            });
        if let Some(ws) = ws_clean {
            entry.workspace = ws.clone();
            active.workspace_active_tab.insert(ws, tab_id.to_string());
        }
        entry.last_used = now;
        entry.last_action = Some(action_label.to_string());
    }

    fn decorate_tabs(
        tabs: Vec<BrowserTabInfo>,
        active: &ActiveSession,
    ) -> (Vec<BrowserTabInfo>, usize, Vec<String>) {
        let mut suspended_count = 0usize;
        let mut ws_set: BTreeSet<String> = BTreeSet::new();
        let decorated = tabs
            .into_iter()
            .map(|mut t| {
                if let Some(meta) = active.tab_meta.get(&t.id) {
                    t.workspace = meta.workspace.clone();
                    t.isolated = t.isolated || meta.isolated;
                    t.last_action = meta.last_action.clone();
                    if let Some(ref saved_url) = meta.suspended_url {
                        t.suspended = true;
                        t.url = saved_url.clone();
                        if let Some(ref saved_title) = meta.suspended_title
                            && !saved_title.is_empty()
                        {
                            t.title = saved_title.clone();
                        }
                        suspended_count += 1;
                    }
                } else {
                    t.workspace = ZBROWSER_DEFAULT_PROFILE.to_string();
                }
                ws_set.insert(t.workspace.clone());
                t
            })
            .collect();
        (decorated, suspended_count, ws_set.into_iter().collect())
    }

    async fn restore_if_suspended(active: &mut ActiveSession, tab: &mut BrowserTabInfo) -> Result<()> {
        let saved_url = active
            .tab_meta
            .get_mut(&tab.id)
            .and_then(|m| m.suspended_url.take());
        if let Some(url) = saved_url {
            let (final_url, final_title) = active
                .backend
                .navigate(&url, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                .await?;
            tab.url = final_url;
            tab.title = final_title;
            tab.suspended = false;
            if let Some(meta) = active.tab_meta.get_mut(&tab.id) {
                meta.suspended_title = None;
                meta.last_used = Instant::now();
                meta.last_action = Some("restored".into());
            }
        }
        Ok(())
    }

    async fn ensure_workspace_tab_locked(
        active: &mut ActiveSession,
        workspace: Option<&str>,
    ) -> Result<Option<String>> {
        let tabs = active.backend.list_tabs().await.unwrap_or_default();
        let current_active_id = tabs.iter().find(|t| t.active).map(|t| t.id.clone());
        let Some(raw_ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(current_active_id);
        };
        let ws = Self::sanitize_workspace(Some(raw_ws));
        if let Some(target_id) = active.workspace_active_tab.get(&ws).cloned()
            && tabs.iter().any(|t| t.id == target_id)
        {
            if current_active_id.as_deref() != Some(target_id.as_str()) {
                let mut switched = active.backend.switch_tab(&target_id).await?;
                Self::restore_if_suspended(active, &mut switched).await?;
            }
            return Ok(Some(target_id));
        }
        Ok(current_active_id)
    }

    async fn suspend_stale_tabs_locked(active: &mut ActiveSession, min_idle_secs: u64) -> usize {
        let Ok(tabs) = active.backend.list_tabs().await else {
            return 0;
        };
        let mut suspended = 0usize;
        for tab in tabs {
            if tab.active || tab.playing_audio {
                continue;
            }
            let already_suspended = active
                .tab_meta
                .get(&tab.id)
                .is_some_and(|m| m.suspended_url.is_some());
            if already_suspended {
                continue;
            }
            if !(tab.url.starts_with("http://") || tab.url.starts_with("https://")) {
                continue;
            }
            let idle_secs = active
                .tab_meta
                .get(&tab.id)
                .map(|m| m.last_used.elapsed().as_secs())
                .unwrap_or_else(|| active.last_used.elapsed().as_secs());
            if idle_secs < min_idle_secs {
                continue;
            }
            if let Ok(true) = active.backend.suspend_tab_target(&tab.id).await {
                let entry = active
                    .tab_meta
                    .entry(tab.id.clone())
                    .or_insert_with(|| TabRuntimeMeta {
                        workspace: ZBROWSER_DEFAULT_PROFILE.to_string(),
                        isolated: tab.isolated,
                        last_used: Instant::now(),
                        suspended_url: None,
                        suspended_title: None,
                        last_action: None,
                    });
                entry.suspended_url = Some(tab.url);
                entry.suspended_title = Some(tab.title);
                entry.last_action = Some("suspended".into());
                suspended += 1;
            }
        }
        if suspended > 0 {
            active.last_action = Some(format!("suspended {suspended} idle tab(s)"));
        }
        suspended
    }

    /// Per-tab PSS memory governor (inspired by Obscura / Lightpanda / Netzhaut memory discipline):
    /// when total process-tree PSS exceeds the mode's budget and multiple tabs are open, suspends
    /// the oldest non-active, non-audio-playing tab (preserving URL & title) and trims caches.
    async fn enforce_pss_memory_governor_locked(active: &mut ActiveSession) -> usize {
        let Some(pid) = active.backend.process_id() else {
            return 0;
        };
        let Some((_, pss_mb, _)) = measure_process_tree_stats(pid) else {
            return 0;
        };
        let budget_mb = match active.backend.mode() {
            BrowserDisplayMode::Gui => ZBROWSER_AUTO_SUSPEND_PSS_GUI_MB,
            _ => ZBROWSER_AUTO_SUSPEND_PSS_HEADLESS_MB,
        };
        if pss_mb <= budget_mb {
            return 0;
        }
        let Ok(tabs) = active.backend.list_tabs().await else {
            return 0;
        };
        let mut candidates: Vec<(Duration, BrowserTabInfo)> = tabs
            .into_iter()
            .filter(|tab| {
                !tab.active
                    && !tab.playing_audio
                    && (tab.url.starts_with("http://") || tab.url.starts_with("https://"))
                    && !active
                        .tab_meta
                        .get(&tab.id)
                        .is_some_and(|m| m.suspended_url.is_some())
            })
            .map(|tab| {
                let age = active
                    .tab_meta
                    .get(&tab.id)
                    .map(|m| m.last_used.elapsed())
                    .unwrap_or_else(|| active.last_used.elapsed());
                (age, tab)
            })
            .collect();
        if candidates.is_empty() {
            return 0;
        }
        // Suspend oldest background tab(s) first (at most 2 per navigation to keep latency negligible).
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        let mut suspended = 0usize;
        for (_, tab) in candidates.into_iter().take(2) {
            if let Ok(true) = active.backend.suspend_tab_target(&tab.id).await {
                let entry = active
                    .tab_meta
                    .entry(tab.id.clone())
                    .or_insert_with(|| TabRuntimeMeta {
                        workspace: ZBROWSER_DEFAULT_PROFILE.to_string(),
                        isolated: tab.isolated,
                        last_used: Instant::now(),
                        suspended_url: None,
                        suspended_title: None,
                        last_action: None,
                    });
                entry.suspended_url = Some(tab.url);
                entry.suspended_title = Some(tab.title);
                entry.last_action = Some(format!("pss-governor suspended ({pss_mb}MB>{budget_mb}MB)"));
                suspended += 1;
            }
        }
        if suspended > 0 {
            let _ = active.backend.trim_memory().await;
            active.last_action = Some(format!(
                "memory governor suspended {suspended} tab(s) ({pss_mb}MB>{budget_mb}MB)"
            ));
        }
        suspended
    }

    pub async fn status(&self) -> BrowserRuntimeStatus {
        let cfg = self.current_config();
        let default_mode = BrowserDisplayMode::parse(&cfg.default_mode).unwrap_or_default();
        let configured = BrowserBackendKind::parse(&cfg.backend).unwrap_or_default();
        let available = discover_available_backends(&cfg, default_mode);
        let mut guard = self.session.lock().await;
        if let Some(active) = guard.as_mut() {
            if !active.backend.is_alive() {
                *guard = None;
            } else {
                let raw_tabs = active.backend.list_tabs().await.unwrap_or_default();
                let (tabs, suspended_tab_count, workspaces) = Self::decorate_tabs(raw_tabs, active);
                Self::remember_tabs_urls(active, &tabs);
                let active_tab = tabs.iter().find(|t| t.active).or_else(|| tabs.first());
                let active_url = active_tab.map(|t| t.url.clone());
                let active_title = active_tab.map(|t| t.title.clone());
                let backend_name = active.backend.backend_name().to_string();
                let mode = active.backend.mode();
                let profile = active.profile.clone();
                let binary_path = active.backend.binary_path().map(String::from);
                let cdp_endpoint = active.backend.cdp_endpoint().map(String::from);
                let last_action = active.last_action.clone();
                let idle_secs = active.last_used.elapsed().as_secs();
                let proc_pid = active.backend.process_id();
                let pending_dialog = active.backend.pending_dialog().await;
                let downloads_count = active.backend.list_downloads().await.len();
                let active_routes_count = active.backend.list_routes().await.len();
                drop(guard);
                let (rss_mb, pss_mb, renderer_count) = match proc_pid {
                    Some(pid) => match tokio::task::spawn_blocking(move || {
                        measure_process_tree_stats(pid)
                    })
                    .await
                    .ok()
                    .flatten()
                    {
                        Some((rss, pss, renderers)) => (Some(rss), Some(pss), Some(renderers)),
                        None => (None, None, None),
                    },
                    None => (None, None, None),
                };
                return BrowserRuntimeStatus {
                    enabled: cfg.enabled,
                    running: true,
                    backend: backend_name,
                    configured_backend: configured.as_str().to_string(),
                    available_backends: available,
                    mode,
                    profile,
                    binary_path,
                    cdp_endpoint,
                    tab_count: tabs.len(),
                    suspended_tab_count,
                    active_url,
                    active_title,
                    tabs,
                    workspaces,
                    rss_mb,
                    pss_mb,
                    renderer_count,
                    last_action,
                    pending_dialog,
                    downloads_count,
                    active_routes_count,
                    idle_secs,
                    idle_timeout_secs: cfg.idle_timeout_secs,
                };
            }
        }
        let resolved = resolve_effective_backend(configured, default_mode, &cfg);
        let (backend_id, binary_path) = match resolved {
            BrowserBackendKind::Moli => (
                ZBROWSER_BACKEND_ID_MOLI.to_string(),
                discover_moli_binary().map(|p| p.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Obscura => (
                ZBROWSER_BACKEND_ID_OBSCURA.to_string(),
                discover_obscura_binary().map(|p| p.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Lightpanda => (
                ZBROWSER_BACKEND_ID_LIGHTPANDA.to_string(),
                discover_lightpanda_binary().map(|p| p.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Webkit => (
                ZBROWSER_BACKEND_ID_WEBKIT.to_string(),
                discover_webkit_sidecar().map(|p| p.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Firefox => (
                ZBROWSER_BACKEND_ID_FIREFOX.to_string(),
                discover_firefox_binary(&cfg.binary_path).map(|p| p.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Safari => (
                "safari".to_string(),
                discover_safari_binary().map(|p| p.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Helium
            | BrowserBackendKind::Brave
            | BrowserBackendKind::Vivaldi
            | BrowserBackendKind::Edge => (
                ZBROWSER_BACKEND_ID_CDP.to_string(),
                discover_named_chromium_binary(resolved, &cfg.binary_path, default_mode)
                    .map(|d| d.path.to_string_lossy().into_owned()),
            ),
            BrowserBackendKind::Cdp | BrowserBackendKind::Auto => (
                ZBROWSER_BACKEND_ID_CDP.to_string(),
                discover_chromium_binary(&cfg.binary_path, default_mode)
                    .map(|d| d.path.to_string_lossy().into_owned()),
            ),
        };
        BrowserRuntimeStatus {
            enabled: cfg.enabled,
            running: false,
            backend: backend_id,
            configured_backend: configured.as_str().to_string(),
            available_backends: available,
            mode: default_mode,
            profile: cfg.default_profile.clone(),
            binary_path,
            cdp_endpoint: match cfg.cdp_url.trim().is_empty() {
                true => discover_running_cdp_endpoint(),
                false => Some(cfg.cdp_url.clone()),
            },
            tab_count: 0,
            suspended_tab_count: 0,
            tabs: Vec::new(),
            workspaces: Vec::new(),
            rss_mb: None,
            pss_mb: None,
            renderer_count: None,
            last_action: None,
            pending_dialog: None,
            downloads_count: 0,
            active_routes_count: 0,
            idle_secs: 0,
            idle_timeout_secs: cfg.idle_timeout_secs,
            active_url: None,
            active_title: None,
        }
    }

    pub async fn open(
        &self,
        mode_override: Option<BrowserDisplayMode>,
        backend_override: Option<BrowserBackendKind>,
        profile_override: Option<&str>,
        cdp_url_override: Option<&str>,
        viewport: Option<(u32, u32)>,
        initial_url: Option<&str>,
    ) -> Result<BrowserRuntimeStatus> {
        let cfg = self.current_config();
        if !cfg.enabled {
            return Err(ZenkoError::Tool(
                "`zbrowser` is disabled in `zenko.toml` (`[browser].enabled = false`).".into(),
            ));
        }
        if let Some(u) = initial_url.map(str::trim).filter(|s| !s.is_empty()) {
            validate_browser_url(u, &cfg).await?;
        }
        let mode = mode_override
            .or_else(|| BrowserDisplayMode::parse(&cfg.default_mode))
            .unwrap_or_default();
        let requested_backend = backend_override
            .or_else(|| BrowserBackendKind::parse(&cfg.backend))
            .unwrap_or_default();
        let candidates = {
            let failures = self.backend_failures.lock().await;
            resolve_candidate_backends(requested_backend, mode, &cfg, &failures, Instant::now())
        };
        let preferred_backend = candidates
            .first()
            .copied()
            .unwrap_or_else(|| resolve_effective_backend(requested_backend, mode, &cfg));
        let desired_backend_id = backend_id_for(preferred_backend);
        let profile = Self::sanitize_profile_name(profile_override, &cfg.default_profile);
        let (vw, vh) = viewport.unwrap_or((cfg.viewport_width, cfg.viewport_height));
        let vw = vw.clamp(ZBROWSER_MIN_VIEWPORT, ZBROWSER_MAX_VIEWPORT);
        let vh = vh.clamp(ZBROWSER_MIN_VIEWPORT, ZBROWSER_MAX_VIEWPORT);

        {
            let mut guard = self.session.lock().await;

            // Zero-state-loss in-place Headless <-> GUI reparenting when supported (e.g.
            // `zenko-webkit` moving the live `GtkNotebook` between `GtkOffscreenWindow` and
            // the visible desktop `GtkWindow` without restarting or losing DOM/video/auth state).
            let can_reparent_in_place = guard.as_mut().is_some_and(|active| {
                active.backend.is_alive()
                    && active.backend.backend_name() == desired_backend_id
                    && active.profile == profile
                    && active.backend.mode() != mode
            });
            if can_reparent_in_place
                && let Some(active) = guard.as_mut()
            {
                let mute_audio =
                    mode == BrowserDisplayMode::Headless || cfg.mute_audio_in_gui;
                if active
                    .backend
                    .set_window_mode(mode, mute_audio)
                    .await
                    .unwrap_or(false)
                {
                    active.last_used = Instant::now();
                    active.last_overlay_payload = None;
                    active.last_action = Some(format!(
                        "switched mode ({desired_backend_id}/{})",
                        mode.as_str()
                    ));
                }
            }

            let needs_relaunch = match guard.as_mut() {
                Some(active) => {
                    !active.backend.is_alive()
                        || active.backend.mode() != mode
                        || active.backend.backend_name() != desired_backend_id
                        || active.profile != profile
                }
                None => true,
            };

            if needs_relaunch {
                // Preserve open (and suspended!) HTTP(S) tab URLs AND live session cookies across
                // Headless <-> GUI, Tier-1 -> Tier-2 engine handoffs, and sidecar crashes.
                let mut carry_urls: Vec<String> = Vec::new();
                let mut carry_cookies: Vec<Value> = Vec::new();
                if let Some(mut prev) = guard.take() {
                    if prev.backend.is_alive() {
                        if let Ok(cks) = prev.backend.list_cookies().await {
                            carry_cookies = cks;
                        }
                    }
                    if let Ok(tabs) = prev.backend.list_tabs().await {
                        for t in tabs {
                            let url = prev
                                .tab_meta
                                .get(&t.id)
                                .and_then(|m| m.suspended_url.as_ref())
                                .cloned()
                                .unwrap_or(t.url);
                            if url.starts_with("http://") || url.starts_with("https://") {
                                carry_urls.push(url);
                            }
                        }
                    }
                    if carry_urls.is_empty() && !prev.last_known_urls.is_empty() {
                        carry_urls = prev.last_known_urls;
                    }
                    let _ = prev.backend.shutdown().await;
                }

                let cdp_url = cdp_url_override
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .or_else(|| {
                        let u = cfg.cdp_url.trim();
                        match u.is_empty() {
                            true => None,
                            false => Some(u.to_string()),
                        }
                    });
                let proxy_url = {
                    let p = cfg.proxy_url.trim();
                    match p.is_empty() {
                        true => None,
                        false => Some(p.to_string()),
                    }
                };
                let theme = self.current_theme();
                let mut launch_errors: Vec<String> = Vec::new();
                let mut launched: Option<(BrowserBackendKind, Box<dyn BrowserBackend>)> = None;

                for &cand in &candidates {
                    let binary_path = match cand {
                        BrowserBackendKind::Helium
                        | BrowserBackendKind::Brave
                        | BrowserBackendKind::Vivaldi
                        | BrowserBackendKind::Edge => {
                            discover_named_chromium_binary(cand, &cfg.binary_path, mode)
                                .map(|d| d.path)
                        }
                        _ => match cfg.binary_path.trim().is_empty() {
                            true => None,
                            false => Some(PathBuf::from(cfg.binary_path.trim())),
                        },
                    };
                    let flavor = match cand {
                        BrowserBackendKind::Moli => CdpEngineFlavor::Moli,
                        BrowserBackendKind::Obscura => CdpEngineFlavor::Obscura,
                        BrowserBackendKind::Lightpanda => CdpEngineFlavor::Lightpanda,
                        _ => CdpEngineFlavor::Chromium,
                    };
                    let spec = LaunchSpec {
                        mode,
                        binary_path,
                        cdp_url: cdp_url.clone(),
                        proxy_url: proxy_url.clone(),
                        profile_dir: self.profile_dir_for(&profile),
                        data_dir: self.data_dir.clone(),
                        downloads_dir: self.downloads_dir.clone(),
                        viewport_width: vw,
                        viewport_height: vh,
                        block_images: cfg.block_images_in_headless
                            && mode == BrowserDisplayMode::Headless,
                        block_trackers: cfg.block_trackers,
                        mute_audio: mode == BrowserDisplayMode::Headless || cfg.mute_audio_in_gui,
                        no_focus_steal: cfg.no_focus_steal,
                        search_engine: cfg.search_engine.clone(),
                        remember_sessions: cfg.remember_sessions,
                        restore_last_session: cfg.restore_last_session,
                        debug_logging: cfg.debug_logging,
                        allow_private_network: cfg.allow_localhost || cfg.allow_private_lan,
                        stealth_fidelity: cfg.stealth_fidelity,
                        flavor,
                        theme: theme.clone(),
                    };
                    match launch_candidate_backend(cand, spec).await {
                        Ok(be) => {
                            self.backend_failures.lock().await.remove(&(cand, mode));
                            launched = Some((cand, be));
                            break;
                        }
                        Err(err) => {
                            self.backend_failures
                                .lock()
                                .await
                                .insert((cand, mode), Instant::now());
                            launch_errors.push(format!("{}: {err}", cand.as_str()));
                        }
                    }
                }

                let (launched_kind, mut backend) = match launched {
                    Some(pair) => pair,
                    None => {
                        return Err(ZenkoError::Tool(format!(
                            "failed to launch any browser backend ({}): {}",
                            mode.as_str(),
                            launch_errors.join(" | ")
                        )));
                    }
                };
                let launched_backend_id = backend_id_for(launched_kind);

                let mut initial_overlay_payload: Option<String> = None;
                if mode == BrowserDisplayMode::Gui {
                    let overlay_val = Self::overlay_payload(&cfg, &theme, true);
                    let _ = backend.set_overlay(&overlay_val).await;
                    initial_overlay_payload = serde_json::to_string(&overlay_val).ok();
                }

                let mut initial_known_urls: Vec<String> = Vec::new();
                if !carry_cookies.is_empty() {
                    let _ = backend.set_cookies(&carry_cookies).await;
                }
                if let Some(u) = initial_url.map(str::trim).filter(|s| !s.is_empty()) {
                    // When attached to a user's live standalone desktop browser, open a new tab
                    // if their active tab already holds an HTTP(S) page so we never clobber it.
                    let open_in_new_tab = if backend.is_attached_external() {
                        backend
                            .list_tabs()
                            .await
                            .ok()
                            .and_then(|tabs| tabs.into_iter().find(|t| t.active))
                            .is_some_and(|t| {
                                t.url.starts_with("http://") || t.url.starts_with("https://")
                            })
                    } else {
                        false
                    };
                    let nav_res = match open_in_new_tab {
                        true => backend.open_tab(u).await.map(|t| (t.url, t.title)),
                        false => backend.navigate(u, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS).await,
                    };
                    let (final_u, _) = match nav_res {
                        Ok(pair) => pair,
                        Err(nav_err) => {
                            if is_dead_channel_error(&nav_err)
                                || is_recoverable_nav_timeout(&nav_err)
                            {
                                self.backend_failures
                                    .lock()
                                    .await
                                    .insert((launched_kind, mode), Instant::now());
                                let _ = backend.shutdown().await;
                            }
                            return Err(nav_err);
                        }
                    };
                    let keep = if final_u.starts_with("http://") || final_u.starts_with("https://") {
                        final_u
                    } else {
                        u.to_string()
                    };
                    initial_known_urls.push(keep);
                } else if let Some(first) = carry_urls.first() {
                    if backend.is_attached_external() {
                        for extra in &carry_urls {
                            let _ = backend.open_tab(extra).await;
                            initial_known_urls.push(extra.clone());
                        }
                    } else {
                        let _ = backend
                            .navigate(first, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                            .await;
                        initial_known_urls.push(first.clone());
                        for extra in carry_urls.iter().skip(1) {
                            let _ = backend.open_tab(extra).await;
                            initial_known_urls.push(extra.clone());
                        }
                    }
                }
                if mode == BrowserDisplayMode::Gui {
                    let overlay_json = initial_overlay_payload
                        .clone()
                        .unwrap_or_else(|| "{}".into());
                    // Single IIFE expression (`zenko-webkit` wraps in `return await (<expr>);`).
                    let _ = backend
                        .eval_bridge(
                            &format!(
                                "(() => {{ if (window.__zbrowser) {{ window.__zbrowser.configureOverlay({overlay_json}); window.__zbrowser.showBanner(true, 'Live'); }} return true; }})()"
                            ),
                            4,
                        )
                        .await;
                }

                *guard = Some(ActiveSession {
                    backend,
                    profile,
                    last_used: Instant::now(),
                    last_action: Some(format!("opened ({launched_backend_id}/{})", mode.as_str())),
                    tab_meta: HashMap::new(),
                    workspace_active_tab: HashMap::new(),
                    ax_backend_nodes: HashMap::new(),
                    last_known_urls: initial_known_urls,
                    last_overlay_payload: initial_overlay_payload,
                    watchdog: ActionWatchdog::default(),
                    recorded_steps: VecDeque::with_capacity(ZBROWSER_RECORDER_MAX_STEPS),
                });
            } else if let Some(active) = guard.as_mut() {
                active.last_used = Instant::now();
                if let Some(u) = initial_url.map(str::trim).filter(|s| !s.is_empty()) {
                    let (final_u, _) = active
                        .backend
                        .navigate(u, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                        .await?;
                    Self::record_known_url(active, if final_u.starts_with("http") { &final_u } else { u });
                    active.last_action = Some(format!("navigate {u}"));
                }
                let theme = self.current_theme();
                Self::sync_overlay_locked(active, &cfg, &theme).await;
            }
        }

        self.touch_activity();
        Ok(self.status().await)
    }

    pub async fn set_mode(&self, mode: BrowserDisplayMode) -> Result<BrowserRuntimeStatus> {
        let (profile, active_backend) = {
            let guard = self.session.lock().await;
            (
                guard.as_ref().map(|a| a.profile.clone()),
                guard
                    .as_ref()
                    .and_then(|a| BrowserBackendKind::parse(a.backend.backend_name())),
            )
        };
        // Escalate away from zero-paint engines automatically when switching to visible GUI.
        let target_backend = match (mode, active_backend) {
            (
                BrowserDisplayMode::Gui,
                Some(
                    BrowserBackendKind::Lightpanda
                    | BrowserBackendKind::Moli
                    | BrowserBackendKind::Obscura,
                ),
            ) => Some(BrowserBackendKind::Auto),
            (_, other) => other,
        };
        self.open(Some(mode), target_backend, profile.as_deref(), None, None, None)
            .await
    }

    pub async fn set_backend(&self, kind: BrowserBackendKind) -> Result<BrowserRuntimeStatus> {
        let (profile, active_mode) = {
            let guard = self.session.lock().await;
            (
                guard.as_ref().map(|a| a.profile.clone()),
                guard.as_ref().map(|a| a.backend.mode()),
            )
        };
        self.open(active_mode, Some(kind), profile.as_deref(), None, None, None)
            .await
    }

    pub async fn close(&self) -> Result<bool> {
        let mut guard = self.session.lock().await;
        if let Some(mut active) = guard.take() {
            active.backend.shutdown().await?;
            return Ok(true);
        }
        Ok(false)
    }

    async fn ensure_running(&self) -> Result<()> {
        let running = {
            let mut guard = self.session.lock().await;
            guard.as_mut().is_some_and(|a| a.backend.is_alive())
        };
        if !running {
            self.open(None, None, None, None, None, None).await?;
        }
        Ok(())
    }

    async fn ensure_visual_backend(&self, require_pdf: bool) -> Result<()> {
        self.ensure_running().await?;
        let needs_cdp = {
            let guard = self.session.lock().await;
            match guard.as_ref() {
                Some(active) => {
                    !active.backend.supports_visual_capture()
                        || (require_pdf
                            && !matches!(
                                active.backend.backend_name(),
                                ZBROWSER_BACKEND_ID_CDP
                                    | ZBROWSER_BACKEND_ID_FIREFOX
                                    | ZBROWSER_BACKEND_ID_WEBKIT
                            ))
                }
                None => false,
            }
        };
        if needs_cdp {
            let cfg = self.current_config();
            let mode = BrowserDisplayMode::parse(&cfg.default_mode).unwrap_or_default();
            // Respect user priority order (`webkit` -> `firefox` -> `helium` -> ... -> `cdp`)
            // when escalating from a Tier-1 zero-paint engine (`lightpanda` / `moli` / `obscura`)
            // so cookies and active URLs transfer seamlessly without bypassing Zenko Browser.
            let target = resolve_priority_order(&cfg)
                .into_iter()
                .filter(|k| !is_zero_paint_kind(*k))
                .find(|&k| {
                    if require_pdf && !matches!(
                        k,
                        BrowserBackendKind::Webkit
                            | BrowserBackendKind::Firefox
                            | BrowserBackendKind::Cdp
                            | BrowserBackendKind::Helium
                            | BrowserBackendKind::Brave
                            | BrowserBackendKind::Vivaldi
                            | BrowserBackendKind::Edge
                    ) {
                        return false;
                    }
                    is_backend_available(k, mode, &cfg)
                })
                .or_else(|| {
                    if !cfg.cdp_url.trim().is_empty()
                        || discover_chromium_binary(&cfg.binary_path, mode).is_some()
                    {
                        Some(BrowserBackendKind::Cdp)
                    } else if !require_pdf
                        && discover_webkit_sidecar().is_some()
                        && is_webkit_lib_installed()
                    {
                        Some(BrowserBackendKind::Webkit)
                    } else {
                        None
                    }
                });
            if let Some(kind) = target {
                let _ = self.set_backend(kind).await?;
            }
        }
        Ok(())
    }

    pub async fn navigate(
        &self,
        url: &str,
        new_tab: bool,
        workspace: Option<&str>,
        isolated: bool,
    ) -> Result<(String, String, BrowserTabInfo)> {
        let cfg = self.current_config();
        let validated = validate_browser_url(url, &cfg).await?;

        // Per-domain smart engine auto-routing when `backend = "auto"`: transparently routes
        // user-configured domains or DRM/Chrome-first studio domains (e.g. Figma, Google Flow,
        // Netflix, Spotify) to the best installed engine while preserving cookies & URLs.
        if BrowserBackendKind::parse(&cfg.backend) == Some(BrowserBackendKind::Auto) {
            let active_info = {
                let guard = self.session.lock().await;
                guard.as_ref().map(|a| {
                    (
                        a.backend.mode(),
                        a.backend.backend_name().to_string(),
                    )
                })
            };
            let mode = active_info
                .as_ref()
                .map(|(m, _)| *m)
                .or_else(|| BrowserDisplayMode::parse(&cfg.default_mode))
                .unwrap_or_default();
            if let Some(preferred) =
                resolve_domain_preferred_backend(&validated.normalized, &cfg, mode)
            {
                let want_id = backend_id_for(preferred);
                let already_on_preferred = active_info
                    .as_ref()
                    .is_some_and(|(_, cur_id)| cur_id == want_id);
                if !already_on_preferred {
                    let _ = self
                        .open(Some(mode), Some(preferred), None, None, None, None)
                        .await;
                }
            }
        }

        let mut recovery_mode: Option<BrowserDisplayMode> = None;
        for attempt in 0..2 {
            match recovery_mode {
                Some(prev_mode) => {
                    self.open(Some(prev_mode), None, None, None, None, None).await?;
                }
                None => {
                    self.ensure_running().await?;
                }
            }
            match self
                .navigate_once(&cfg, &validated.normalized, new_tab, workspace, isolated)
                .await
            {
                Ok(res) => return Ok(res),
                Err(err)
                    if attempt == 0
                        && (is_dead_channel_error(&err) || is_recoverable_nav_timeout(&err)) =>
                {
                    let failed_info = {
                        let mut guard = self.session.lock().await;
                        if let Some(mut dead) = guard.take() {
                            let kind = BrowserBackendKind::parse(dead.backend.backend_name());
                            let mode = dead.backend.mode();
                            let _ = dead.backend.shutdown().await;
                            Some((kind, mode))
                        } else {
                            None
                        }
                    };
                    if let Some((kind_opt, mode)) = failed_info {
                        recovery_mode = Some(mode);
                        if is_recoverable_nav_timeout(&err)
                            && let Some(kind) = kind_opt
                        {
                            self.backend_failures
                                .lock()
                                .await
                                .insert((kind, mode), Instant::now());
                        }
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Err(ZenkoError::Tool("browser navigation failed after recovery retry".into()))
    }

    async fn navigate_once(
        &self,
        cfg: &BrowserConfig,
        normalized_url: &str,
        new_tab: bool,
        workspace: Option<&str>,
        isolated: bool,
    ) -> Result<(String, String, BrowserTabInfo)> {
        let mut guard = self.session.lock().await;
        let active = guard
            .as_mut()
            .ok_or_else(|| ZenkoError::Tool("browser session unavailable".into()))?;
        active.last_used = Instant::now();

        let ws_clean = workspace
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|w| Self::sanitize_workspace(Some(w)));

        // Auto-isolate parallel agent workspaces AND never clobber a human's active tab in `attach` mode.
        let force_new_tab = if new_tab || isolated {
            true
        } else if let Some(ref ws) = ws_clean {
            let tabs = active.backend.list_tabs().await.unwrap_or_default();
            if let Some(existing_id) = active.workspace_active_tab.get(ws).cloned()
                && tabs.iter().any(|t| t.id == existing_id)
            {
                let cur_id = tabs.iter().find(|t| t.active).map(|t| t.id.as_str());
                if cur_id != Some(existing_id.as_str()) {
                    let mut sw = active.backend.switch_tab(&existing_id).await?;
                    Self::restore_if_suspended(active, &mut sw).await?;
                }
                false
            } else if active.backend.mode() == BrowserDisplayMode::Attach {
                true
            } else {
                tabs.iter()
                    .find(|t| t.active)
                    .and_then(|t| active.tab_meta.get(&t.id))
                    .is_some_and(|m| m.workspace != *ws && m.workspace != ZBROWSER_DEFAULT_PROFILE)
            }
        } else {
            active.backend.mode() == BrowserDisplayMode::Attach
        };

        if force_new_tab && cfg.tab_suspend_secs > 0 {
            let _ = Self::suspend_stale_tabs_locked(active, cfg.tab_suspend_secs).await;
        }

        let res = match force_new_tab {
            true => {
                let space_name = ws_clean
                    .as_deref()
                    .unwrap_or(ZBROWSER_DEFAULT_PROFILE);
                let mut tab = match isolated {
                    true => {
                        active
                            .backend
                            .open_isolated_tab(normalized_url, space_name)
                            .await?
                    }
                    false => active.backend.open_tab(normalized_url).await?,
                };
                Self::record_tab_activity(
                    active,
                    &tab.id,
                    ws_clean.as_deref(),
                    &format!(
                        "{} {}",
                        match isolated {
                            true => "open_space_tab",
                            false => "open_tab",
                        },
                        normalized_url
                    ),
                );
                if isolated && let Some(meta) = active.tab_meta.get_mut(&tab.id) {
                    meta.isolated = true;
                }
                tab.isolated = isolated || tab.isolated;
                tab.workspace = ws_clean
                    .clone()
                    .unwrap_or_else(|| ZBROWSER_DEFAULT_PROFILE.to_string());
                tab.last_action = active.last_action.clone();
                (tab.url.clone(), tab.title.clone(), tab)
            }
            false => {
                let (u, t) = active
                    .backend
                    .navigate(normalized_url, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                    .await?;
                let tabs = active.backend.list_tabs().await.unwrap_or_default();
                let mut cur = tabs
                    .into_iter()
                    .find(|x| x.active)
                    .unwrap_or(BrowserTabInfo {
                        id: "active".into(),
                        index: 0,
                        title: t.clone(),
                        url: u.clone(),
                        active: true,
                        ..BrowserTabInfo::default()
                    });
                Self::record_tab_activity(
                    active,
                    &cur.id,
                    ws_clean.as_deref(),
                    &format!("navigate {normalized_url}"),
                );
                cur.workspace = active
                    .tab_meta
                    .get(&cur.id)
                    .map(|m| m.workspace.clone())
                    .unwrap_or_else(|| ZBROWSER_DEFAULT_PROFILE.to_string());
                cur.last_action = active.last_action.clone();
                (u, t, cur)
            }
        };
        active.ax_backend_nodes.clear();
        active.watchdog.reset();
        Self::record_known_url(active, &res.0);
        Self::push_recorded_step(
            active,
            json!({
                "action": "navigate",
                "url": res.0,
            }),
        );
        let _ = Self::enforce_pss_memory_governor_locked(active).await;
        let save_hist = cfg.save_history;
        let theme = self.current_theme();
        Self::sync_overlay_locked(active, cfg, &theme).await;
        drop(guard);
        if save_hist {
            profile_store::record_history_visit(&self.data_dir, &res.0, &res.1);
        }
        self.touch_activity();
        Ok(res)
    }

    pub async fn back(&self, workspace: Option<&str>) -> Result<(String, String)> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let res = active.backend.history_delta(-1).await?;
        active.ax_backend_nodes.clear();
        active.watchdog.reset();
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "back");
        }
        drop(guard);
        self.touch_activity();
        Ok(res)
    }

    pub async fn forward(&self, workspace: Option<&str>) -> Result<(String, String)> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let res = active.backend.history_delta(1).await?;
        active.ax_backend_nodes.clear();
        active.watchdog.reset();
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "forward");
        }
        drop(guard);
        self.touch_activity();
        Ok(res)
    }

    pub async fn reload(&self, workspace: Option<&str>) -> Result<(String, String)> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let res = active.backend.reload().await?;
        active.ax_backend_nodes.clear();
        active.watchdog.reset();
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "reload");
        }
        drop(guard);
        self.touch_activity();
        Ok(res)
    }

    pub async fn list_tabs(&self) -> Result<Vec<BrowserTabInfo>> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        active.last_used = Instant::now();
        let raw_tabs = active.backend.list_tabs().await?;
        let (tabs, _, _) = Self::decorate_tabs(raw_tabs, active);
        Self::remember_tabs_urls(active, &tabs);
        drop(guard);
        self.touch_activity();
        Ok(tabs)
    }

    pub async fn switch_tab(
        &self,
        tab_ref: &str,
        workspace: Option<&str>,
    ) -> Result<BrowserTabInfo> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        active.last_used = Instant::now();

        // Allow matching by saved suspended URL substring even while underlying tab sits at about:blank.
        let resolved_ref = {
            let raw_tabs = active.backend.list_tabs().await.unwrap_or_default();
            let (decorated, _, _) = Self::decorate_tabs(raw_tabs, active);
            let needle = tab_ref.trim();
            if needle.parse::<usize>().is_ok() {
                needle.to_string()
            } else {
                decorated
                    .iter()
                    .find(|t| t.id == needle || t.url.contains(needle) || t.workspace == needle)
                    .map(|t| t.id.clone())
                    .unwrap_or_else(|| needle.to_string())
            }
        };

        let mut tab = active.backend.switch_tab(&resolved_ref).await?;
        active.ax_backend_nodes.clear();
        active.watchdog.reset();
        Self::restore_if_suspended(active, &mut tab).await?;
        Self::record_tab_activity(active, &tab.id, workspace, "switch_tab");
        if let Some(meta) = active.tab_meta.get(&tab.id) {
            tab.workspace = meta.workspace.clone();
            tab.last_action = meta.last_action.clone();
        }
        drop(guard);
        self.touch_activity();
        Ok(tab)
    }

    pub async fn close_tab(&self, tab_ref: Option<&str>) -> Result<Vec<BrowserTabInfo>> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        active.last_used = Instant::now();
        let remaining = active.backend.close_tab(tab_ref).await?;
        let live_ids: HashSet<&str> = remaining.iter().map(|t| t.id.as_str()).collect();
        active.tab_meta.retain(|id, _| live_ids.contains(id.as_str()));
        active
            .workspace_active_tab
            .retain(|_, id| live_ids.contains(id.as_str()));
        active.last_action = Some("close_tab".into());
        let (decorated, _, _) = Self::decorate_tabs(remaining, active);
        drop(guard);
        self.touch_activity();
        Ok(decorated)
    }

    pub async fn suspend_idle_tabs(&self, min_idle_secs: Option<u64>) -> Result<usize> {
        let mut guard = self.session.lock().await;
        let Some(active) = guard.as_mut() else {
            return Ok(0);
        };
        if !active.backend.is_alive() {
            *guard = None;
            return Ok(0);
        }
        let threshold = min_idle_secs.unwrap_or(0);
        let count = Self::suspend_stale_tabs_locked(active, threshold).await;
        drop(guard);
        self.touch_activity();
        Ok(count)
    }

    pub async fn trim_memory(&self) -> Result<Value> {
        let mut guard = self.session.lock().await;
        let Some(active) = guard.as_mut() else {
            return Ok(json!({ "trimmed": false, "running": false }));
        };
        if !active.backend.is_alive() {
            *guard = None;
            return Ok(json!({ "trimmed": false, "running": false }));
        }
        let res = active.backend.trim_memory().await?;
        active.last_action = Some("trimmed browser memory caches".into());
        drop(guard);
        self.touch_activity();
        Ok(res)
    }

    async fn check_human_takeover_locked(active: &mut ActiveSession, action: &str) -> Option<Value> {
        let mut paused = active.backend.is_human_takeover();
        if !paused && active.backend.mode() == BrowserDisplayMode::Gui {
            paused = active
                .backend
                .eval_bridge("Boolean(window.__zbrowser && window.__zbrowser.isPaused && window.__zbrowser.isPaused())", 3)
                .await
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        }
        match paused {
            true => Some(json!({
                "ok": false,
                "paused_by_human": true,
                "human_takeover": true,
                "error": format!(
                    "Browser automation is paused for human takeover during `{action}`. Wait for the user to click Resume (or call `page_agent(page_agent_op=\"resume\")`)."
                ),
            })),
            false => None,
        }
    }

    pub async fn call_bridge_method(
        &self,
        method: &str,
        mut payload: Value,
        timeout_secs: u64,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let cfg = self.current_config();
        let theme = self.current_theme();
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        active.last_used = Instant::now();
        let is_gui = active.backend.mode() == BrowserDisplayMode::Gui;
        let is_interactive_method = matches!(
            method,
            "click" | "clickAt" | "hover" | "type" | "fillForm" | "select" | "scroll" | "moveCursor" | "pageAgentAct"
        );
        if is_interactive_method && active.backend.is_human_takeover() {
            return Ok(json!({
                "ok": false,
                "paused_by_human": true,
                "human_takeover": true,
                "error": format!(
                    "Browser automation is paused for human takeover during `{method}`. Wait for the user to click Resume (or call `page_agent(page_agent_op=\"resume\")`)."
                ),
            }));
        }
        if is_gui
            && matches!(
                method,
                "tree"
                    | "pageAgentObserve"
                    | "click"
                    | "hover"
                    | "type"
                    | "fillForm"
                    | "select"
                    | "scroll"
                    | "moveCursor"
                    | "pageAgentAct"
            )
        {
            Self::sync_overlay_locked(active, &cfg, &theme).await;
        }
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("gui".into(), json!(is_gui));
        }
        let arg_json = serde_json::to_string(&payload)?;
        let target_sig = build_watchdog_target_sig(&payload);
        let expr = format!("window.__zbrowser.{method}({arg_json})");
        let eval_res = active
            .backend
            .eval_bridge(&expr, timeout_secs.max(ZBROWSER_DEFAULT_WAIT_TIMEOUT_SECS))
            .await;
        let mut val = match eval_res {
            Ok(v) => v,
            Err(err)
                if matches!(
                    method,
                    "click" | "hover" | "type" | "fillForm" | "select" | "waitFor"
                ) && is_navigation_context_error(&err) =>
            {
                let (url, title) = active
                    .backend
                    .wait_settle_and_url(ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                    .await?;
                let tree = active
                    .backend
                    .eval_bridge("window.__zbrowser.tree({diff:false,maxChars:3800})", 8)
                    .await
                    .unwrap_or(Value::Null);
                json!({
                    "ok": true,
                    "navigated": true,
                    "url_changed": true,
                    "url": url,
                    "title": title,
                    "ui_diff": tree.get("text").and_then(Value::as_str).unwrap_or(""),
                })
            }
            Err(err) => {
                if is_dead_channel_error(&err) || !active.backend.is_alive() {
                    *guard = None;
                }
                return Err(err);
            }
        };
        if ZBROWSER_WATCHDOG_TRACKED_METHODS.contains(&method) {
            let had_error = val.get("ok").and_then(Value::as_bool) == Some(false);
            let no_change = val
                .get("no_change_detected")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let cur_url = val.get("url").and_then(Value::as_str).unwrap_or("");
            if !had_error
                && !no_change
                && let Some(step) = build_recorded_step_from_bridge(method, &payload)
            {
                Self::push_recorded_step(active, step);
            }
            if let Some(hint) =
                active
                    .watchdog
                    .record_outcome(method, &target_sig, cur_url, no_change, had_error)
                && let Some(obj) = val.as_object_mut()
            {
                obj.insert("watchdog_hint".into(), json!(hint));
            }
        }
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, method);
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(val))
    }

    pub async fn eval_js(&self, expression: &str, workspace: Option<&str>) -> Result<Value> {
        self.eval_js_with_timeout(expression, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, workspace)
            .await
    }

    pub async fn eval_js_with_timeout(
        &self,
        expression: &str,
        timeout_secs: u64,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let normalized = normalize_eval_js_expression(expression);
        let bounded_secs = timeout_secs.clamp(2, ZBROWSER_MAX_ACTION_TIMEOUT_SECS);
        let val = active
            .backend
            .eval_bridge(&normalized, bounded_secs)
            .await?;
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "eval_js");
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(val))
    }

    pub async fn press_key(
        &self,
        key: &str,
        modifiers: u8,
        target: Option<Value>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let cfg = self.current_config();
        let theme = self.current_theme();
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        if let Some(blocked) = Self::check_human_takeover_locked(active, "press_key").await {
            return Ok(blocked);
        }
        let is_gui = active.backend.mode() == BrowserDisplayMode::Gui;
        if is_gui {
            Self::sync_overlay_locked(active, &cfg, &theme).await;
        }
        if let Some(t) = target
            && let Ok(arg_json) = serde_json::to_string(&t)
        {
            if let Ok(focused) = active
                .backend
                .eval_bridge(&format!("window.__zbrowser.focusElement({arg_json})"), 6)
                .await
                && is_gui
                && let (Some(cx), Some(cy)) = (
                    focused.get("x").and_then(Value::as_f64),
                    focused.get("y").and_then(Value::as_f64),
                )
            {
                let lbl = serde_json::to_string(&format!("Key {key}")).unwrap_or_else(|_| "\"Key\"".into());
                let _ = active
                    .backend
                    .eval_bridge(
                        &format!("window.__zbrowser.glideCursorTo({cx},{cy},{{\"gui\":true,\"mode\":\"text\",\"label\":{lbl},\"fast\":true}})"),
                        4,
                    )
                    .await;
            }
        }
        active.backend.dispatch_key(key, modifiers).await?;
        tokio::time::sleep(Duration::from_millis(260)).await;
        let diff = match active
            .backend
            .eval_bridge("window.__zbrowser.tree({diff:true,maxChars:3000})", 8)
            .await
        {
            Ok(v) => v,
            Err(err) if is_navigation_context_error(&err) => {
                let _ = active
                    .backend
                    .wait_settle_and_url(ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                    .await;
                active
                    .backend
                    .eval_bridge("window.__zbrowser.tree({diff:false,maxChars:3400})", 8)
                    .await
                    .unwrap_or(Value::Null)
            }
            Err(_) => Value::Null,
        };
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, &format!("press_key {key}"));
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(diff))
    }

    pub async fn screenshot(
        &self,
        annotated: bool,
        full_page: bool,
        workspace: Option<&str>,
    ) -> Result<(Vec<u8>, String, String, Option<String>)> {
        self.ensure_visual_backend(false).await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;

        let _ = active
            .backend
            .eval_bridge(
                "window.__zbrowser && window.__zbrowser.hideOverlayForCapture && window.__zbrowser.hideOverlayForCapture()",
                4,
            )
            .await;
        if annotated {
            let mark_expr = format!(
                "window.__zbrowser.mark(true, {{\"fullPage\":{}}})",
                full_page
            );
            let _ = active.backend.eval_bridge(&mark_expr, 6).await;
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        let png_res = active.backend.capture_png(full_page).await;
        if annotated {
            let _ = active
                .backend
                .eval_bridge("window.__zbrowser.mark(false)", 6)
                .await;
        }
        let _ = active
            .backend
            .eval_bridge(
                "window.__zbrowser && window.__zbrowser.restoreOverlayAfterCapture && window.__zbrowser.restoreOverlayAfterCapture()",
                4,
            )
            .await;
        let png = png_res?;
        let obs = active
            .backend
            .eval_bridge(
                "window.__zbrowser && window.__zbrowser.pageAgentObserve ? window.__zbrowser.pageAgentObserve({viewportOnly:true,maxItems:24}) : window.__zbrowser.info()",
                6,
            )
            .await
            .unwrap_or(Value::Null);
        let url = obs.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        let title = obs.get("title").and_then(Value::as_str).unwrap_or("").to_string();
        let visual_summary = obs
            .get("summary")
            .and_then(Value::as_str)
            .map(|s| self.scrub_output(s));
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "screenshot");
        }
        drop(guard);
        self.touch_activity();
        Ok((png, url, self.scrub_output(&title), visual_summary))
    }

    pub async fn export_pdf(&self, workspace: Option<&str>) -> Result<(Vec<u8>, String, String)> {
        self.ensure_visual_backend(true).await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let pdf = active.backend.print_pdf().await?;
        let info = active
            .backend
            .eval_bridge("window.__zbrowser.info()", 5)
            .await
            .unwrap_or(Value::Null);
        let url = info.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        let title = info.get("title").and_then(Value::as_str).unwrap_or("").to_string();
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "pdf");
        }
        drop(guard);
        self.touch_activity();
        Ok((pdf, url, self.scrub_output(&title)))
    }

    /// Builds an HTTP `Cookie:` header string for `target_url` from the live browser session's
    /// cookie jar (including `HttpOnly` cookies on CDP & WebKit).
    ///
    /// Strictly non-spawning: returns `None` immediately when the browser is hibernated (0 MB RAM)
    /// so `zcrawl` never wakes a headless browser merely to check cookies.
    pub async fn cookies_header_for_url(&self, target_url: &str) -> Option<String> {
        let (target_host, target_path, is_https) = parse_cookie_match_url(target_url)?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut()?;
        if !active.backend.is_alive() {
            return None;
        }
        let raw = active.backend.list_cookies_for_url(target_url).await.ok()?;
        format_cookie_header_for_target(&raw, &target_host, &target_path, is_https)
    }

    pub async fn cookies(
        &self,
        op: &str,
        reveal: bool,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let normalized = op.trim().to_ascii_lowercase();
        let out = match normalized.as_str() {
            "clear" | "delete" | "remove" => {
                active.backend.clear_cookies().await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, "cookies:clear");
                }
                json!({ "ok": true, "op": "clear", "cleared": true })
            }
            _ => {
                let raw = active.backend.list_cookies().await?;
                let cookies = redact_cookies(raw, reveal);
                let redacted_count = cookies
                    .iter()
                    .filter(|c| c.get("redacted").and_then(Value::as_bool) == Some(true))
                    .count();
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, "cookies:list");
                }
                json!({
                    "ok": true,
                    "op": "list",
                    "count": cookies.len(),
                    "redacted_count": redacted_count,
                    "cookies": cookies,
                })
            }
        };
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(out))
    }

    pub async fn upload_file(
        &self,
        target: Value,
        paths: &[String],
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        if let Some(blocked) = Self::check_human_takeover_locked(active, "upload_file").await {
            return Ok(blocked);
        }
        let arg_json = serde_json::to_string(&target)?;
        let tag_res = active
            .backend
            .eval_bridge(
                &format!("window.__zbrowser.tagUploadTarget({arg_json})"),
                ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
            )
            .await?;
        if tag_res.get("ok").and_then(Value::as_bool) != Some(true) {
            return Ok(self.scrub_json_value(tag_res));
        }
        let selector = tag_res
            .get("selector")
            .and_then(Value::as_str)
            .unwrap_or("[data-zbrowser-upload=\"1\"]");
        active.backend.upload_files(selector, paths).await?;
        tokio::time::sleep(Duration::from_millis(220)).await;
        let diff = active
            .backend
            .eval_bridge("window.__zbrowser.tree({diff:true,maxChars:3000})", 8)
            .await
            .unwrap_or(Value::Null);
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "upload_file");
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(json!({
            "ok": true,
            "attached_count": paths.len(),
            "target": tag_res.get("label").and_then(Value::as_str).unwrap_or(""),
            "ref": tag_res.get("ref").and_then(Value::as_str).unwrap_or(""),
            "ui_diff": diff.get("text").and_then(Value::as_str).unwrap_or(""),
        })))
    }

    pub async fn click_compositor(
        &self,
        x: f64,
        y: f64,
        button: &str,
        click_count: u8,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let cfg = self.current_config();
        let theme = self.current_theme();
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        if let Some(blocked) = Self::check_human_takeover_locked(active, "click").await {
            return Ok(blocked);
        }
        if active.backend.mode() == BrowserDisplayMode::Gui {
            Self::sync_overlay_locked(active, &cfg, &theme).await;
            let _ = active
                .backend
                .eval_bridge(
                    &format!(
                        "window.__zbrowser && window.__zbrowser.glideCursorTo && window.__zbrowser.glideCursorTo({x},{y},{{\"gui\":true,\"mode\":\"pointer\",\"label\":\"Click\",\"ripple\":true}})"
                    ),
                    4,
                )
                .await;
        }
        active
            .backend
            .dispatch_mouse_click(x, y, button, click_count)
            .await?;
        tokio::time::sleep(Duration::from_millis(zenko_core::ZBROWSER_CLICK_NAV_SETTLE_MS)).await;
        let pending_dialog = active.backend.pending_dialog().await;
        if pending_dialog.is_none() {
            let _ = active.backend.wait_settle_and_url(4).await;
        }
        let diff = match pending_dialog {
            Some(_) => Value::Null,
            None => match active
                .backend
                .eval_bridge("window.__zbrowser.tree({diff:true,maxChars:3000})", 8)
                .await
            {
                Ok(v) => v,
                Err(err) if is_navigation_context_error(&err) => {
                    let _ = active
                        .backend
                        .wait_settle_and_url(ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                        .await;
                    active
                        .backend
                        .eval_bridge("window.__zbrowser.tree({diff:false,maxChars:3400})", 8)
                        .await
                        .unwrap_or(Value::Null)
                }
                Err(_) => Value::Null,
            },
        };
        let ui_diff_txt = diff.get("text").and_then(Value::as_str).unwrap_or("");
        let diff_url = diff.get("url").and_then(Value::as_str).unwrap_or("");
        let no_change = pending_dialog.is_none()
            && ui_diff_txt.contains("(no visible UI changes since last snapshot)");
        let watchdog_hint = active.watchdog.record_outcome(
            "click",
            &format!("xy:{x:.0},{y:.0}"),
            diff_url,
            no_change,
            false,
        );
        if let Some(id) = tid {
            Self::record_tab_activity(
                active,
                &id,
                workspace,
                &format!("click_xy ({x:.0},{y:.0})"),
            );
        }
        drop(guard);
        self.touch_activity();
        let mut receipt = json!({
            "ok": true,
            "compositor": true,
            "x": x,
            "y": y,
            "button": button,
            "click_count": click_count,
            "pending_dialog": pending_dialog,
            "url": diff_url,
            "no_change_detected": no_change,
            "ui_diff": ui_diff_txt,
        });
        if let (Some(hint), Some(obj)) = (watchdog_hint, receipt.as_object_mut()) {
            obj.insert("watchdog_hint".into(), json!(hint));
        }
        Ok(self.scrub_json_value(receipt))
    }

    pub async fn click_element_compositor(
        &self,
        mut target: Value,
        button: &str,
        click_count: u8,
        workspace: Option<&str>,
    ) -> Result<Value> {
        if let Some(ax_key) = extract_ax_ref(&target) {
            return self
                .click_ax_ref(&ax_key, button, click_count, workspace)
                .await;
        }
        if let Some(obj) = target.as_object_mut() {
            obj.insert("scrollIntoView".into(), json!(true));
        }
        let inspected = self
            .call_bridge_method(
                "inspect",
                target,
                ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                workspace,
            )
            .await?;
        if inspected.get("ok").and_then(Value::as_bool) != Some(true) {
            return Ok(inspected);
        }
        let cx = inspected
            .get("rect")
            .and_then(|r| r.get("center_x"))
            .and_then(Value::as_f64)
            .ok_or_else(|| ZenkoError::Tool("element has no visible bounding box".into()))?;
        let cy = inspected
            .get("rect")
            .and_then(|r| r.get("center_y"))
            .and_then(Value::as_f64)
            .ok_or_else(|| ZenkoError::Tool("element has no visible bounding box".into()))?;
        self.click_compositor(cx, cy, button, click_count, workspace)
            .await
    }

    /// Smart click: resolves `[axN]` Accessibility Tree refs directly via CDP `DOM.getBoxModel`,
    /// uses trusted compositor pointer clicks by default on CDP/BiDi backends when the element is
    /// visible & unoccluded (granting real User Activation for media/popups), and falls back cleanly
    /// to bridge DOM click on WebKit or off-screen elements.
    pub async fn click_smart(
        &self,
        mut target: Value,
        button: &str,
        click_count: u8,
        compositor_override: Option<bool>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        if let Some(ax_key) = extract_ax_ref(&target) {
            return self
                .click_ax_ref(&ax_key, button, click_count, workspace)
                .await;
        }
        let force_comp = compositor_override == Some(true)
            || click_count > 1
            || !button.eq_ignore_ascii_case("left");
        if force_comp {
            return self
                .click_element_compositor(target, button, click_count, workspace)
                .await;
        }
        let prefers_comp = match compositor_override {
            Some(false) => false,
            _ => {
                self.ensure_running().await?;
                let guard = self.session.lock().await;
                guard
                    .as_ref()
                    .is_some_and(|a| a.backend.prefers_compositor_click())
            }
        };
        let force_click = target
            .get("force")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if prefers_comp {
            let mut inspect_target = target.clone();
            if let Some(obj) = inspect_target.as_object_mut() {
                obj.insert("scrollIntoView".into(), json!(true));
            }
            if let Ok(inspected) = self
                .call_bridge_method(
                    "inspect",
                    inspect_target,
                    ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                    workspace,
                )
                .await
                && inspected.get("ok").and_then(Value::as_bool) == Some(true)
            {
                if !force_click && inspected.get("disabled").and_then(Value::as_bool) == Some(true)
                {
                    return Ok(json!({
                        "ok": false,
                        "disabled": true,
                        "error": "Click refused: target element is disabled. Pass force=true to override.",
                    }));
                }
                if !force_click && inspected.get("occluded").and_then(Value::as_bool) == Some(true)
                {
                    let blocker = inspected
                        .get("occluded_by")
                        .and_then(Value::as_str)
                        .unwrap_or("covering element");
                    return Ok(json!({
                        "ok": false,
                        "intercepted": true,
                        "intercepted_by": blocker,
                        "error": format!("Click intercepted by {blocker} — dismiss covering overlay/banner, refresh tree, or pass force=true."),
                    }));
                }
                if let Some(rect) = inspected.get("rect")
                    && rect.get("in_viewport").and_then(Value::as_bool) == Some(true)
                    && rect.get("width").and_then(Value::as_f64).unwrap_or(0.0) >= 2.0
                    && rect.get("height").and_then(Value::as_f64).unwrap_or(0.0) >= 2.0
                    && let (Some(cx), Some(cy)) = (
                        rect.get("center_x").and_then(Value::as_f64),
                        rect.get("center_y").and_then(Value::as_f64),
                    )
                    && let Ok(res) = self
                        .click_compositor(cx, cy, button, click_count, workspace)
                        .await
                {
                    return Ok(res);
                }
            }
        }
        if let Some(obj) = target.as_object_mut() {
            obj.remove("scrollIntoView");
        }
        self.call_bridge_method("click", target, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, workspace)
            .await
    }

    async fn click_ax_ref(
        &self,
        ax_key: &str,
        button: &str,
        click_count: u8,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let (cx, cy) = {
            let mut guard = self.session.lock().await;
            let active = guard
                .as_mut()
                .ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
            let _ = Self::ensure_workspace_tab_locked(active, workspace).await?;
            let bid = active.ax_backend_nodes.get(ax_key).copied().ok_or_else(|| {
                ZenkoError::NotFound(format!(
                    "AXTree ref `{ax_key}` not found -- call `tree(axtree=true)` first"
                ))
            })?;
            active.backend.resolve_backend_node_center(bid).await?
        };
        self.click_compositor(cx, cy, button, click_count, workspace)
            .await
    }

    pub async fn drag_drop(
        &self,
        mut from_target: Value,
        from_xy: Option<(f64, f64)>,
        mut to_target: Value,
        to_xy: Option<(f64, f64)>,
        steps: u8,
        workspace: Option<&str>,
    ) -> Result<Value> {
        let (x1, y1) = match from_xy {
            Some(pt) => pt,
            None => {
                if let Some(obj) = from_target.as_object_mut() {
                    obj.insert("scrollIntoView".into(), json!(true));
                }
                let info = self
                    .call_bridge_method(
                        "inspect",
                        from_target,
                        ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                        workspace,
                    )
                    .await?;
                if info.get("ok").and_then(Value::as_bool) != Some(true) {
                    return Ok(info);
                }
                let rect = info.get("rect");
                (
                    rect.and_then(|r| r.get("center_x"))
                        .and_then(Value::as_f64)
                        .ok_or_else(|| ZenkoError::Tool("drag source has no bounding box".into()))?,
                    rect.and_then(|r| r.get("center_y"))
                        .and_then(Value::as_f64)
                        .ok_or_else(|| ZenkoError::Tool("drag source has no bounding box".into()))?,
                )
            }
        };
        let (x2, y2) = match to_xy {
            Some(pt) => pt,
            None => {
                if let Some(obj) = to_target.as_object_mut() {
                    obj.insert("scrollIntoView".into(), json!(true));
                }
                let info = self
                    .call_bridge_method(
                        "inspect",
                        to_target,
                        ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                        workspace,
                    )
                    .await?;
                if info.get("ok").and_then(Value::as_bool) != Some(true) {
                    return Ok(info);
                }
                let rect = info.get("rect");
                (
                    rect.and_then(|r| r.get("center_x"))
                        .and_then(Value::as_f64)
                        .ok_or_else(|| ZenkoError::Tool("drop target has no bounding box".into()))?,
                    rect.and_then(|r| r.get("center_y"))
                        .and_then(Value::as_f64)
                        .ok_or_else(|| ZenkoError::Tool("drop target has no bounding box".into()))?,
                )
            }
        };

        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        if let Some(blocked) = Self::check_human_takeover_locked(active, "drag_drop").await {
            return Ok(blocked);
        }
        active
            .backend
            .dispatch_drag_drop(x1, y1, x2, y2, steps)
            .await?;
        tokio::time::sleep(Duration::from_millis(240)).await;
        let diff = active
            .backend
            .eval_bridge("window.__zbrowser.tree({diff:true,maxChars:3000})", 8)
            .await
            .unwrap_or(Value::Null);
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "drag_drop");
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(json!({
            "ok": true,
            "from": [x1, y1],
            "to": [x2, y2],
            "steps": steps,
            "url": diff.get("url").and_then(Value::as_str).unwrap_or(""),
            "ui_diff": diff.get("text").and_then(Value::as_str).unwrap_or(""),
        })))
    }

    pub async fn move_cursor(
        &self,
        mut target: Value,
        xy: Option<(f64, f64)>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let cfg = self.current_config();
        let theme = self.current_theme();
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        if let Some(blocked) = Self::check_human_takeover_locked(active, "move_cursor").await {
            return Ok(blocked);
        }
        let is_gui = active.backend.mode() == BrowserDisplayMode::Gui;
        if is_gui {
            Self::sync_overlay_locked(active, &cfg, &theme).await;
        }
        if let Some((x, y)) = xy
            && let Some(obj) = target.as_object_mut()
        {
            obj.insert("x".into(), json!(x));
            obj.insert("y".into(), json!(y));
        }
        if let Some(obj) = target.as_object_mut() {
            obj.insert("gui".into(), json!(is_gui));
        }
        let arg_json = serde_json::to_string(&target)?;
        let res = active
            .backend
            .eval_bridge(&format!("window.__zbrowser.moveCursor({arg_json})"), 8)
            .await?;
        if let (Some(cx), Some(cy)) = (
            res.get("x").and_then(Value::as_f64),
            res.get("y").and_then(Value::as_f64),
        ) {
            let _ = active.backend.dispatch_mouse_move(cx, cy).await;
        }
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "move_cursor");
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(res))
    }

    pub async fn devtools(&self, op: &str, workspace: Option<&str>) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let res = active.backend.toggle_devtools(op).await?;
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, &format!("devtools:{op}"));
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(res))
    }

    pub async fn page_agent(
        &self,
        op: &str,
        mut payload: Value,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let cfg = self.current_config();
        let theme = self.current_theme();
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let is_gui = active.backend.mode() == BrowserDisplayMode::Gui;
        if is_gui {
            Self::sync_overlay_locked(active, &cfg, &theme).await;
        }
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("gui".into(), json!(is_gui));
        }
        let norm = op.trim().to_ascii_lowercase();
        let res = match norm.as_str() {
            "pause" => {
                active.backend.set_human_takeover(true);
                active
                    .backend
                    .eval_bridge("window.__zbrowser.setHumanTakeover(true)", 6)
                    .await?
            }
            "resume" => {
                active.backend.set_human_takeover(false);
                active
                    .backend
                    .eval_bridge("window.__zbrowser.setHumanTakeover(false)", 6)
                    .await?
            }
            "highlight" | "marks" => {
                let enable = payload
                    .get("enable")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                active
                    .backend
                    .eval_bridge(&format!("window.__zbrowser.pageAgentHighlight({enable})"), 8)
                    .await?
            }
            "act" | "run" | "execute" => {
                if let Some(blocked) = Self::check_human_takeover_locked(active, "page_agent:act").await {
                    blocked
                } else {
                    let arg = serde_json::to_string(&payload)?;
                    active
                        .backend
                        .eval_bridge(&format!("window.__zbrowser.pageAgentAct({arg})"), 30)
                        .await?
                }
            }
            "tools" | "webmcp" | "list_tools" => {
                active
                    .backend
                    .eval_bridge("window.__zbrowser.discoverWebMcpTools()", 8)
                    .await?
            }
            "call_tool" | "invoke_tool" => {
                if let Some(blocked) =
                    Self::check_human_takeover_locked(active, "page_agent:call_tool").await
                {
                    blocked
                } else {
                    let arg = serde_json::to_string(&payload)?;
                    active
                        .backend
                        .eval_bridge(&format!("window.__zbrowser.invokeWebMcpTool({arg})"), 20)
                        .await?
                }
            }
            "status" => {
                let info = active
                    .backend
                    .eval_bridge("window.__zbrowser.info()", 6)
                    .await?;
                let page_paused = info
                    .get("human_takeover")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                json!({
                    "ok": true,
                    "backend": active.backend.backend_name(),
                    "mode": active.backend.mode().as_str(),
                    "human_takeover": active.backend.is_human_takeover() || page_paused,
                    "overlay": cfg.overlay,
                    "page": info,
                })
            }
            _ => {
                let arg = serde_json::to_string(&payload)?;
                active
                    .backend
                    .eval_bridge(&format!("window.__zbrowser.pageAgentObserve({arg})"), 10)
                    .await?
            }
        };
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, &format!("page_agent:{norm}"));
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(res))
    }

    pub async fn dialog(
        &self,
        op: &str,
        prompt_text: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let norm = op.trim().to_ascii_lowercase();
        let val = match norm.as_str() {
            "accept" | "ok" => {
                let prev = active.backend.pending_dialog().await;
                active.backend.handle_dialog(true, prompt_text).await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, "dialog:accept");
                }
                json!({"ok": true, "op": "accept", "handled": prev})
            }
            "dismiss" | "cancel" => {
                let prev = active.backend.pending_dialog().await;
                active.backend.handle_dialog(false, None).await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, "dialog:dismiss");
                }
                json!({"ok": true, "op": "dismiss", "handled": prev})
            }
            _ => {
                let pending = active.backend.pending_dialog().await;
                json!({"ok": true, "op": "status", "pending": pending})
            }
        };
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(val))
    }

    pub async fn downloads(&self) -> Result<Vec<BrowserDownloadInfo>> {
        let guard = self.session.lock().await;
        let Some(active) = guard.as_ref() else {
            return Ok(Vec::new());
        };
        Ok(active.backend.list_downloads().await)
    }

    pub async fn snapshot_axtree(
        &self,
        query: &str,
        role: &str,
        max_chars: usize,
        wait_stable: bool,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.snapshot_axtree_with_limit(query, role, max_chars, None, wait_stable, workspace)
            .await
    }

    pub async fn snapshot_axtree_with_limit(
        &self,
        query: &str,
        role: &str,
        max_chars: usize,
        limit: Option<usize>,
        wait_stable: bool,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let attempts = match wait_stable {
            true => 4usize,
            false => 1usize,
        };
        let mut prev_fp: Option<u64> = None;
        let mut latest = Value::Null;
        for step in 0..attempts {
            let info = active
                .backend
                .eval_bridge("window.__zbrowser.info()", 5)
                .await
                .unwrap_or(Value::Null);
            let url = info.get("url").and_then(Value::as_str).unwrap_or("");
            let title = info.get("title").and_then(Value::as_str).unwrap_or("");
            let snap = match active.backend.accessibility_tree().await? {
                Some(nodes) => {
                    compress_ax_tree_with_limit(&nodes, url, title, query, role, max_chars, limit)
                }
                None => {
                    let arg_json = serde_json::to_string(&json!({
                        "diff": false,
                        "query": query,
                        "role": role,
                        "maxChars": max_chars,
                        "limit": limit,
                    }))?;
                    active
                        .backend
                        .eval_bridge(&format!("window.__zbrowser.tree({arg_json})"), 10)
                        .await?
                }
            };
            let fp = fingerprint_text(snap.get("text").and_then(Value::as_str).unwrap_or(""));
            latest = snap;
            if prev_fp == Some(fp) {
                break;
            }
            prev_fp = Some(fp);
            if step + 1 < attempts {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        }
        if let Some(map) = latest.get("ax_backend_ids").and_then(Value::as_object) {
            active.ax_backend_nodes.clear();
            for (k, v) in map {
                if let Some(bid) = v.as_i64() {
                    active.ax_backend_nodes.insert(k.clone(), bid);
                }
            }
        }
        if let Some(obj) = latest.as_object_mut() {
            obj.remove("ax_backend_ids");
        }
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "tree:axtree");
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(latest))
    }

    pub async fn diff(
        &self,
        op: &str,
        baseline_name: &str,
        axtree: bool,
        max_chars: usize,
        workspace: Option<&str>,
    ) -> Result<Value> {
        let name = Self::sanitize_workspace(Some(baseline_name));
        let snap = match axtree {
            true => {
                self.snapshot_axtree("", "", max_chars, true, workspace)
                    .await?
            }
            false => {
                self.call_bridge_method(
                    "tree",
                    json!({"diff": false, "maxChars": max_chars}),
                    ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                    workspace,
                )
                .await?
            }
        };
        let current_text = snap
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match op.trim().to_ascii_lowercase().as_str() {
            "baseline" | "save" | "record" => {
                let fp = fingerprint_text(&current_text);
                let mut map = self.baselines.lock().await;
                map.insert(name.clone(), current_text.clone());
                Ok(json!({
                    "ok": true,
                    "op": "baseline",
                    "baseline": name,
                    "chars": current_text.len(),
                    "fingerprint": format!("{fp:016x}"),
                }))
            }
            _ => {
                let before = {
                    let map = self.baselines.lock().await;
                    map.get(&name).cloned()
                }
                .ok_or_else(|| {
                    ZenkoError::NotFound(format!(
                        "snapshot baseline `{name}` not found — record it first with `diff(diff_op=\"baseline\", name=\"{name}\")`"
                    ))
                })?;
                Ok(diff_snapshots(&name, &before, &current_text, max_chars))
            }
        }
    }

    pub async fn state(
        &self,
        op: &str,
        raw_name: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        let norm = op.trim().to_ascii_lowercase();
        let slug = Self::sanitize_profile_name(raw_name, ZBROWSER_DEFAULT_PROFILE);
        tokio::fs::create_dir_all(&self.states_dir).await?;

        match norm.as_str() {
            "list" => {
                let mut entries: Vec<Value> = Vec::new();
                if let Ok(mut rd) = tokio::fs::read_dir(&self.states_dir).await {
                    while let Ok(Some(dent)) = rd.next_entry().await {
                        let p = dent.path();
                        if p.extension().and_then(|e| e.to_str()) == Some("json")
                            && let Some(fname) = p.file_name().and_then(|n| n.to_str())
                        {
                            let stem = fname.trim_end_matches(".json");
                            let bytes = dent.metadata().await.map(|m| m.len()).unwrap_or(0);
                            entries.push(json!({
                                "name": stem,
                                "hub_path": format!("hub:{HUB_SUBDIR_ARTIFACTS_STATES}/{fname}"),
                                "bytes": bytes,
                            }));
                        }
                    }
                }
                Ok(json!({ "ok": true, "op": "list", "states": entries }))
            }
            "save" => {
                self.ensure_running().await?;
                let mut guard = self.session.lock().await;
                let active =
                    guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
                let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
                let cookies = active.backend.list_cookies().await.unwrap_or_default();
                let storage = active
                    .backend
                    .eval_bridge(
                        r#"(() => {
                            const ls = {};
                            const ss = {};
                            try { for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); ls[k] = localStorage.getItem(k); } } catch (_) {}
                            try { for (let i = 0; i < sessionStorage.length; i++) { const k = sessionStorage.key(i); ss[k] = sessionStorage.getItem(k); } } catch (_) {}
                            return { url: location.href, origin: location.origin, local_storage: ls, session_storage: ss };
                        })()"#,
                        8,
                    )
                    .await
                    .unwrap_or_else(|_| json!({}));
                let url = storage
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let origin = storage
                    .get("origin")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let ls_len = storage
                    .get("local_storage")
                    .and_then(Value::as_object)
                    .map(|m| m.len())
                    .unwrap_or(0);
                let ss_len = storage
                    .get("session_storage")
                    .and_then(Value::as_object)
                    .map(|m| m.len())
                    .unwrap_or(0);
                let cookies_count = cookies.len();
                let payload = json!({
                    "version": 1,
                    "name": slug,
                    "url": url,
                    "origin": origin,
                    "cookies": cookies,
                    "local_storage": storage.get("local_storage").cloned().unwrap_or_else(|| json!({})),
                    "session_storage": storage.get("session_storage").cloned().unwrap_or_else(|| json!({})),
                });
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, &format!("state:save {slug}"));
                }
                // Release the browser session mutex before performing disk persistence.
                drop(guard);
                let file_path = self.states_dir.join(format!("{slug}.json"));
                let bytes = serde_json::to_vec_pretty(&payload)?;
                tokio::task::spawn_blocking(move || {
                    zenko_core::write_owner_only_atomic(&file_path, &bytes)
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("browser state write join error: {e}")))??;
                self.touch_activity();
                Ok(json!({
                    "ok": true,
                    "op": "save",
                    "name": slug,
                    "hub_path": format!("hub:{HUB_SUBDIR_ARTIFACTS_STATES}/{slug}.json"),
                    "url": url,
                    "origin": origin,
                    "cookies_count": cookies_count,
                    "local_storage_keys": ls_len,
                    "session_storage_keys": ss_len,
                }))
            }
            "load" | "restore" => {
                let file_path = self.states_dir.join(format!("{slug}.json"));
                let raw = match tokio::fs::read_to_string(&file_path).await {
                    Ok(s) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Err(ZenkoError::NotFound(format!(
                            "saved browser state `{slug}` not found at {}",
                            file_path.display()
                        )));
                    }
                    Err(e) => return Err(e.into()),
                };
                let parsed: Value = serde_json::from_str(&raw)
                    .map_err(|e| ZenkoError::Tool(format!("corrupt state file `{slug}`: {e}")))?;
                let saved_url = parsed
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| s.starts_with("http://") || s.starts_with("https://"));
                let cfg = self.current_config();
                if let Some(u) = saved_url {
                    validate_browser_url(u, &cfg).await?;
                }
                self.ensure_running().await?;
                let mut guard = self.session.lock().await;
                let active =
                    guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
                let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
                let cookies = parsed
                    .get("cookies")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let supports_native_pre_nav_cookies = matches!(
                    active.backend.backend_name(),
                    ZBROWSER_BACKEND_ID_CDP
                        | ZBROWSER_BACKEND_ID_WEBKIT
                        | ZBROWSER_BACKEND_ID_FIREFOX
                );
                let restored_cookies = match supports_native_pre_nav_cookies {
                    true => {
                        let count = active.backend.set_cookies(&cookies).await.unwrap_or(0);
                        if let Some(u) = saved_url {
                            let _ = active
                                .backend
                                .navigate(u, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                                .await?;
                        }
                        count
                    }
                    false => {
                        // BiDi / non-native backends restore cookies via `document.cookie`, which
                        // requires navigating to the target origin BEFORE setting cookies.
                        if let Some(u) = saved_url {
                            let _ = active
                                .backend
                                .navigate(u, ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS)
                                .await?;
                        }
                        active.backend.set_cookies(&cookies).await.unwrap_or(0)
                    }
                };
                let ls_val = parsed
                    .get("local_storage")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let ss_val = parsed
                    .get("session_storage")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let restore_js = format!(
                    r#"((ls, ss) => {{
                        let lc = 0, sc = 0;
                        try {{ for (const [k, v] of Object.entries(ls || {{}})) {{ localStorage.setItem(k, String(v)); lc++; }} }} catch (_) {{}}
                        try {{ for (const [k, v] of Object.entries(ss || {{}})) {{ sessionStorage.setItem(k, String(v)); sc++; }} }} catch (_) {{}}
                        return {{ local_storage_restored: lc, session_storage_restored: sc }};
                    }})({}, {})"#,
                    serde_json::to_string(&ls_val)?,
                    serde_json::to_string(&ss_val)?
                );
                let storage_res = active
                    .backend
                    .eval_bridge(&restore_js, 8)
                    .await
                    .unwrap_or_else(|_| json!({}));
                if !supports_native_pre_nav_cookies && saved_url.is_some() && restored_cookies > 0 {
                    let _ = active.backend.reload().await;
                }
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, &format!("state:load {slug}"));
                }
                drop(guard);
                self.touch_activity();
                Ok(json!({
                    "ok": true,
                    "op": "load",
                    "name": slug,
                    "url": saved_url.unwrap_or(""),
                    "cookies_restored": restored_cookies,
                    "local_storage_restored": storage_res.get("local_storage_restored").and_then(Value::as_u64).unwrap_or(0),
                    "session_storage_restored": storage_res.get("session_storage_restored").and_then(Value::as_u64).unwrap_or(0),
                }))
            }
            other => Err(ZenkoError::Tool(format!(
                "invalid `state_op` `{other}` (expected save, load, or list)"
            ))),
        }
    }

    pub async fn route(
        &self,
        op: &str,
        pattern: Option<&str>,
        status: u16,
        content_type: Option<&str>,
        body: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let out = match op.trim().to_ascii_lowercase().as_str() {
            "block" => {
                let pat = pattern
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`route(block)` requires `pattern`".into()))?;
                let rule = BrowserRouteRule {
                    id: format!("blk_{}", fingerprint_text(pat)),
                    pattern: pat.to_string(),
                    action: "block".into(),
                    status: 0,
                    content_type: String::new(),
                    body: String::new(),
                };
                active.backend.add_route(rule.clone()).await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, &format!("route:block {pat}"));
                }
                json!({"ok": true, "op": "block", "rule": rule})
            }
            "mock" => {
                let pat = pattern
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`route(mock)` requires `pattern`".into()))?;
                let rule = BrowserRouteRule {
                    id: format!("mock_{}", fingerprint_text(pat)),
                    pattern: pat.to_string(),
                    action: "mock".into(),
                    status: match status {
                        0 => 200,
                        s => s,
                    },
                    content_type: content_type
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("application/json")
                        .to_string(),
                    body: body.unwrap_or("{}").to_string(),
                };
                active.backend.add_route(rule.clone()).await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, &format!("route:mock {pat}"));
                }
                json!({"ok": true, "op": "mock", "rule": rule})
            }
            "clear" => {
                let cleared = active.backend.clear_routes().await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, "route:clear");
                }
                json!({"ok": true, "op": "clear", "cleared": cleared})
            }
            _ => {
                let rules = active.backend.list_routes().await;
                json!({"ok": true, "op": "list", "count": rules.len(), "routes": rules})
            }
        };
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(out))
    }

    pub async fn visual_diff(
        &self,
        op: &str,
        baseline_name: &str,
        full_page: bool,
        tolerance: u8,
        workspace: Option<&str>,
    ) -> Result<(Value, Option<Vec<u8>>)> {
        let name = Self::sanitize_workspace(Some(baseline_name));
        let (png, url, title, _) = self.screenshot(false, full_page, workspace).await?;
        match op.trim().to_ascii_lowercase().as_str() {
            "baseline" | "save" | "record" => {
                let png_for_decode = png.clone();
                let decoded = tokio::task::spawn_blocking(move || decode_png_rgba(&png_for_decode))
                    .await
                    .map_err(|e| ZenkoError::Tool(format!("PNG decode join error: {e}")))??;
                let mut map = self.visual_baselines.lock().await;
                map.insert(name.clone(), png.clone());
                Ok((
                    json!({
                        "ok": true,
                        "visual": true,
                        "op": "baseline",
                        "baseline": name,
                        "width": decoded.width,
                        "height": decoded.height,
                        "bytes": png.len(),
                        "url": url,
                        "title": title,
                    }),
                    None,
                ))
            }
            _ => {
                let before = {
                    let map = self.visual_baselines.lock().await;
                    map.get(&name).cloned()
                }
                .ok_or_else(|| {
                    ZenkoError::NotFound(format!(
                        "visual baseline `{name}` not found -- record it first with `diff(visual=true, diff_op=\"baseline\", name=\"{name}\")`"
                    ))
                })?;
                let (report, diff_png) = tokio::task::spawn_blocking(move || {
                    diff_png_bytes(&before, &png, tolerance)
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("PNG diff join error: {e}")))??;
                Ok((
                    json!({
                        "ok": true,
                        "visual": true,
                        "op": "compare",
                        "baseline": name,
                        "url": url,
                        "title": title,
                        "report": report,
                    }),
                    Some(diff_png),
                ))
            }
        }
    }

    pub async fn emulate(
        &self,
        spec: &BrowserEmulateSpec,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let res = active.backend.emulate(spec).await?;
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, "emulate");
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(res))
    }

    /// Applies a live `flashbrowse`-style resource load policy (`agent_default`, `text_only`,
    /// or `full_render`) by updating active browser route rules cleanly without restarting.
    pub async fn apply_resource_policy(
        &self,
        raw_policy: &str,
        workspace: Option<&str>,
    ) -> Result<Value> {
        let norm = raw_policy.trim().to_ascii_lowercase().replace('-', "_");
        let (canonical, patterns): (&str, &[&str]) = match norm.as_str() {
            "full_render" | "full" => ("full_render", &[]),
            "text_only" | "text" => ("text_only", ZBROWSER_RESOURCE_POLICY_TEXT_ONLY_PATTERNS),
            "agent_default" | "default" => {
                ("agent_default", ZBROWSER_RESOURCE_POLICY_AGENT_DEFAULT_PATTERNS)
            }
            other => {
                return Err(ZenkoError::Tool(format!(
                    "unknown resource_policy `{other}` (valid: agent_default, text_only, full_render)"
                )));
            }
        };
        {
            self.ensure_running().await?;
            let mut guard = self.session.lock().await;
            if let Some(active) = guard.as_mut() {
                let _ = active.backend.set_resource_policy(canonical).await;
            }
        }
        let _ = self.route("clear", None, 200, None, None, workspace).await?;
        for pat in patterns {
            let _ = self
                .route("block", Some(pat), 200, None, None, workspace)
                .await?;
        }
        Ok(json!({
            "ok": true,
            "resource_policy": canonical,
            "blocked_patterns_count": patterns.len(),
        }))
    }

    /// Runs the Frontend Taste & Visual Finish Gate across all 4 declarative responsive
    /// breakpoints (`1440x900`, `1024x768`, `768x1024`, `390x844`) and restores the viewport.
    pub async fn taste_audit_responsive(
        &self,
        max_findings: usize,
        min_normal: f64,
        min_large: f64,
        workspace: Option<&str>,
    ) -> Result<Value> {
        let mut reports: Vec<Value> = Vec::with_capacity(ZBROWSER_TASTE_VIEWPORTS.len());
        let mut all_passed = true;
        let mut total_issues = 0u64;
        let mut total_high = 0u64;

        for &(label, width, height) in ZBROWSER_TASTE_VIEWPORTS {
            let spec = BrowserEmulateSpec {
                device: None,
                viewport_width: Some(width),
                viewport_height: Some(height),
                device_scale_factor: Some(match width <= 480 {
                    true => 2.0,
                    false => 1.0,
                }),
                mobile: Some(width <= 480),
                timezone: None,
                locale: None,
                latitude: None,
                longitude: None,
                accuracy: None,
                color_scheme: None,
                reduced_motion: None,
                reset: false,
            };
            let _ = self.emulate(&spec, workspace).await?;
            tokio::time::sleep(Duration::from_millis(zenko_core::ZBROWSER_VIEWPORT_SETTLE_MS)).await;
            let audit = self
                .call_bridge_method(
                    "tasteAudit",
                    json!({
                        "maxFindings": max_findings,
                        "minContrastNormal": min_normal,
                        "minContrastLarge": min_large,
                    }),
                    ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                    workspace,
                )
                .await?;
            let passed = audit.get("passed").and_then(Value::as_bool).unwrap_or(false);
            let issues = audit.get("total_issues").and_then(Value::as_u64).unwrap_or(0);
            let high = audit.get("high_issues").and_then(Value::as_u64).unwrap_or(0);
            if !passed {
                all_passed = false;
            }
            total_issues += issues;
            total_high += high;
            reports.push(json!({
                "breakpoint": label,
                "width": width,
                "height": height,
                "measured_viewport": audit.get("viewport").cloned().unwrap_or(Value::Null),
                "passed": passed,
                "total_issues": issues,
                "high_issues": high,
                "counts": audit.get("counts").cloned().unwrap_or(Value::Null),
                "findings": audit.get("findings").cloned().unwrap_or_else(|| json!([])),
            }));
        }

        let reset_spec = BrowserEmulateSpec {
            device: None,
            viewport_width: None,
            viewport_height: None,
            device_scale_factor: None,
            mobile: None,
            timezone: None,
            locale: None,
            latitude: None,
            longitude: None,
            accuracy: None,
            color_scheme: None,
            reduced_motion: None,
            reset: true,
        };
        let _ = self.emulate(&reset_spec, workspace).await;

        Ok(json!({
            "ok": true,
            "audit": true,
            "audit_mode": "taste_responsive",
            "passed": all_passed,
            "total_issues": total_issues,
            "high_issues": total_high,
            "viewports": reports,
        }))
    }

    /// Discovers candidate first-party API endpoints from the browser's captured network ring.
    pub async fn discover_flows(
        &self,
        filter: &str,
        limit: u64,
        workspace: Option<&str>,
    ) -> Result<(String, Vec<flow::DiscoveredApiEndpoint>)> {
        let net = self
            .call_bridge_method(
                "network",
                json!({"limit": limit.max(60), "filter": filter, "clear": false}),
                ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                workspace,
            )
            .await?;
        let info = self
            .call_bridge_method("info", json!({}), 8, workspace)
            .await
            .unwrap_or(Value::Null);
        let page_url = info
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let entries = net
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let discovered = flow::discover_api_flows(&page_url, &entries, filter);
        Ok((page_url, discovered))
    }

    /// Scrubs active Vault secrets from external response payloads (e.g. direct-HTTP flow replay).
    pub fn scrub_text(&self, raw: &str) -> String {
        self.scrub_output(raw)
    }

    // ─── Shared Human + AI Bookmarks, History, Encrypted Logins & Doctor ─────

    pub fn bookmarks_list(&self, query: &str) -> Vec<zenko_core::BrowserBookmark> {
        profile_store::list_bookmarks(&self.data_dir, query)
    }

    pub fn bookmarks_add(
        &self,
        url: &str,
        title: Option<&str>,
        folder: Option<&str>,
        tags: Vec<String>,
    ) -> Result<zenko_core::BrowserBookmark> {
        profile_store::add_bookmark(&self.data_dir, url, title, folder, tags)
    }

    pub fn bookmarks_remove(&self, id_or_url: &str) -> Result<bool> {
        profile_store::remove_bookmark(&self.data_dir, id_or_url)
    }

    pub fn history_list(&self, query: &str, limit: usize) -> Vec<zenko_core::BrowserHistoryEntry> {
        profile_store::search_history(&self.data_dir, query, limit)
    }

    pub fn history_clear(&self) -> Result<usize> {
        profile_store::clear_history(&self.data_dir)
    }

    pub fn saved_logins_list(&self, query: &str) -> Vec<zenko_core::SavedLoginMeta> {
        profile_store::list_saved_logins(&self.data_dir, query)
    }

    pub fn saved_logins_save(
        &self,
        domain_or_url: &str,
        username: &str,
        password: &str,
        label: Option<&str>,
        remember_session: bool,
    ) -> Result<zenko_core::SavedLoginMeta> {
        profile_store::save_encrypted_login(
            &self.data_dir,
            &self.vault,
            domain_or_url,
            username,
            password,
            label,
            remember_session,
        )
    }

    pub fn saved_logins_delete(&self, id_or_domain: &str) -> Result<bool> {
        profile_store::delete_saved_login(&self.data_dir, &self.vault, id_or_domain)
    }

    /// Injects an AES-256-GCM encrypted saved login directly into the active browser page's
    /// login inputs without EVER exposing the raw password to LLM outputs, logs, or metadata.
    pub async fn autofill_saved_login(
        &self,
        id_or_domain: Option<&str>,
        username_hint: Option<&str>,
        submit: bool,
        workspace: Option<&str>,
    ) -> Result<Value> {
        let lookup_key = match id_or_domain.map(str::trim).filter(|s| !s.is_empty()) {
            Some(k) => k.to_string(),
            None => {
                let info = self
                    .call_bridge_method("info", json!({}), 6, workspace)
                    .await
                    .unwrap_or(Value::Null);
                info.get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
        };
        if lookup_key.is_empty() {
            return Err(ZenkoError::Tool(
                "`credentials(autofill)` requires an active page URL or `name`/`url` domain".into(),
            ));
        }
        let (meta, secret_pw) =
            profile_store::resolve_login_secret(&self.data_dir, &self.vault, &lookup_key, username_hint)?;
        let res = self
            .call_bridge_method(
                "autofillCredentials",
                json!({
                    "username": meta.username,
                    "password": secret_pw,
                    "submit": submit,
                }),
                ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                workspace,
            )
            .await?;
        let mut out = self.scrub_json_value(res);
        if let Some(obj) = out.as_object_mut() {
            obj.insert("domain".into(), json!(meta.domain));
            obj.insert("username".into(), json!(meta.username));
            obj.insert("label".into(), json!(meta.label));
            obj.insert("remember_session".into(), json!(meta.remember_session));
        }
        Ok(out)
    }

    pub fn recipes_list(&self, query: &str) -> Vec<BrowserRecipe> {
        profile_store::list_recipes(&self.data_dir, query)
    }

    pub fn recipes_get(&self, id_or_name: &str) -> Option<BrowserRecipe> {
        profile_store::get_recipe(&self.data_dir, id_or_name)
    }

    pub fn recipes_save(
        &self,
        name: &str,
        description: Option<&str>,
        steps: Vec<Value>,
    ) -> Result<BrowserRecipe> {
        profile_store::save_recipe(&self.data_dir, name, description, steps)
    }

    pub fn recipes_record_run(&self, id_or_name: &str) {
        profile_store::record_recipe_run(&self.data_dir, id_or_name);
    }

    pub fn recipes_delete(&self, id_or_name: &str) -> Result<bool> {
        profile_store::delete_recipe(&self.data_dir, id_or_name)
    }

    fn push_recorded_step(active: &mut ActiveSession, mut step: Value) {
        if let Some(obj) = step.as_object_mut() {
            obj.remove("password");
            obj.remove("gui");
        }
        // Collapse consecutive identical navigate steps so compiled recipes stay tight.
        if active.recorded_steps.back().is_some_and(|prev| prev == &step) {
            return;
        }
        if active.recorded_steps.len() >= ZBROWSER_RECORDER_MAX_STEPS {
            active.recorded_steps.pop_front();
        }
        active.recorded_steps.push_back(step);
    }

    /// Lightpanda PandaScript-inspired auto-compiler: converts the active session's verified,
    /// non-noop action trace into a deterministic 0-token `BrowserRecipe` on disk (stripping secrets).
    pub async fn compile_recent_recipe(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<BrowserRecipe> {
        let steps: Vec<Value> = {
            let guard = self.session.lock().await;
            let active = guard.as_ref().ok_or_else(|| {
                ZenkoError::Tool(
                    "no active browser session with recorded steps to compile".into(),
                )
            })?;
            active
                .recorded_steps
                .iter()
                .rev()
                .take(zenko_core::ZBROWSER_BATCH_MAX_STEPS)
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        };
        if steps.is_empty() {
            return Err(ZenkoError::Tool(
                "no verified browser actions recorded yet in this session".into(),
            ));
        }
        profile_store::save_recipe(&self.data_dir, name, description, steps)
    }

    /// Parallel multi-tab fan-out extractor: validates all URLs upfront via SSRF guard, opens
    /// up to `ZBROWSER_PARALLEL_FANOUT_MAX_URLS` tabs rapidly so the browser engine loads them
    /// concurrently, extracts compact title/markdown per page, and closes temporary worker tabs.
    pub async fn parallel_fanout_extract(
        &self,
        raw_urls: &[String],
        max_chars_per_page: usize,
        format: &str,
    ) -> Result<Value> {
        if raw_urls.is_empty() {
            return Err(ZenkoError::Tool(
                "`parallel_urls` cannot be empty".into(),
            ));
        }
        let cfg = self.current_config();
        let bounded: Vec<&str> = raw_urls
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(ZBROWSER_PARALLEL_FANOUT_MAX_URLS)
            .collect();
        if bounded.is_empty() {
            return Err(ZenkoError::Tool(
                "`parallel_urls` contained no valid URLs".into(),
            ));
        }
        let mut validated_urls: Vec<String> = Vec::with_capacity(bounded.len());
        for u in &bounded {
            let v = validate_browser_url(u, &cfg).await?;
            validated_urls.push(v.normalized);
        }

        self.ensure_running().await?;
        let started = Instant::now();
        let per_page_chars = max_chars_per_page.clamp(400, 6_000);
        let extract_fmt = match format.trim().to_ascii_lowercase().as_str() {
            "text" | "plain" => "text",
            _ => "markdown",
        };
        let mut guard = self.session.lock().await;
        let active = guard
            .as_mut()
            .ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let prev_active_tab = active
            .backend
            .list_tabs()
            .await
            .ok()
            .and_then(|tabs| tabs.into_iter().find(|t| t.active).map(|t| t.id));

        let mut opened: Vec<(String, String)> = Vec::with_capacity(validated_urls.len());
        let mut results: Vec<Value> = Vec::with_capacity(validated_urls.len());
        for u in &validated_urls {
            match active.backend.open_tab(u).await {
                Ok(tab) => opened.push((tab.id, u.clone())),
                Err(err) => results.push(json!({
                    "url": u,
                    "ok": false,
                    "error": err.to_string(),
                })),
            }
        }

        let extract_arg = serde_json::to_string(&json!({
            "format": extract_fmt,
            "maxChars": per_page_chars,
        }))?;
        let extract_expr = format!("window.__zbrowser.extract({extract_arg})");

        for (tab_id, orig_url) in &opened {
            let sw = active.backend.switch_tab(tab_id).await;
            if let Err(err) = sw {
                results.push(json!({
                    "url": orig_url,
                    "ok": false,
                    "error": err.to_string(),
                }));
                continue;
            }
            let _ = active.backend.wait_settle_and_url(12).await;
            match active.backend.eval_bridge(&extract_expr, 12).await {
                Ok(val) => {
                    let title = val
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let final_url = val
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or(orig_url)
                        .to_string();
                    let content = val
                        .get("markdown")
                        .or_else(|| val.get("text"))
                        .or_else(|| val.get("content"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    results.push(json!({
                        "url": final_url,
                        "title": title,
                        "ok": true,
                        "chars": content.len(),
                        "content": content,
                    }));
                }
                Err(err) => results.push(json!({
                    "url": orig_url,
                    "ok": false,
                    "error": err.to_string(),
                })),
            }
        }

        // Clean up temporary fan-out tabs & restore the caller's original tab so RAM stays lean.
        for (tab_id, _) in opened.iter().rev() {
            let _ = active.backend.close_tab(Some(tab_id)).await;
        }
        if let Some(prev_id) = prev_active_tab {
            let _ = active.backend.switch_tab(&prev_id).await;
        }
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let ok_count = results
            .iter()
            .filter(|r| r.get("ok").and_then(Value::as_bool) == Some(true))
            .count();
        active.last_action = Some(format!(
            "parallel fan-out {ok_count}/{} page(s) in {elapsed_ms}ms",
            validated_urls.len()
        ));
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(json!({
            "ok": ok_count > 0,
            "fetched": ok_count,
            "total": validated_urls.len(),
            "elapsed_ms": elapsed_ms,
            "pages": results,
        })))
    }

    /// Runs comprehensive browser health diagnostics (GStreamer codecs, WebKit2GTK, cookies DB,
    /// search engines, bookmarks/history/vault counts, and live media/fidelity probe if running).
    pub async fn doctor_report(&self) -> Value {
        let cfg = self.current_config();
        let mut report = profile_store::browser_doctor_report(&self.data_dir, &cfg);
        let live_media = {
            let mut guard = self.session.lock().await;
            match guard.as_mut() {
                Some(active) => {
                    if active.backend.is_alive() {
                        active
                            .backend
                            .eval_bridge("window.__zbrowser && window.__zbrowser.getMediaDiagnostics && window.__zbrowser.getMediaDiagnostics()", 5)
                            .await
                            .ok()
                    } else {
                        None
                    }
                }
                None => None,
            }
        };
        if let (Some(live), Some(obj)) = (live_media, report.as_object_mut()) {
            obj.insert("live_media_diagnostics".into(), self.scrub_json_value(live));
        }
        report
    }

    /// Non-spawning live snapshot for the Zenko WebUI Browser Inspector: returns active status,
    /// tabs, human-takeover state, and scrubbed network/console rings without waking a hibernated browser.
    pub async fn inspector_snapshot(&self, limit: usize) -> Value {
        let clamped_limit = match limit {
            0 => ZBROWSER_INSPECTOR_DEFAULT_LIMIT,
            n => n.clamp(1, ZBROWSER_INSPECTOR_MAX_LIMIT),
        };
        let status = self.status().await;
        if !status.running {
            return json!({
                "ok": true,
                "running": false,
                "status": status,
                "paused_by_human": false,
                "supports_visual_capture": false,
                "network": { "inflight": 0, "total": 0, "entries": [] },
                "console": { "total": 0, "entries": [] },
            });
        }
        let (supports_visual, backend_paused, probe) = {
            let mut guard = self.session.lock().await;
            let Some(active) = guard.as_mut() else {
                return json!({
                    "ok": true,
                    "running": false,
                    "status": status,
                    "paused_by_human": false,
                    "supports_visual_capture": false,
                    "network": { "inflight": 0, "total": 0, "entries": [] },
                    "console": { "total": 0, "entries": [] },
                });
            };
            if !active.backend.is_alive() {
                *guard = None;
                return json!({
                    "ok": true,
                    "running": false,
                    "status": status,
                    "paused_by_human": false,
                    "supports_visual_capture": false,
                    "network": { "inflight": 0, "total": 0, "entries": [] },
                    "console": { "total": 0, "entries": [] },
                });
            }
            let vis = active.backend.supports_visual_capture();
            let paused = active.backend.is_human_takeover();
            let expr = format!(
                "(() => {{ const zb = window.__zbrowser; if (!zb) return null; return {{ paused: Boolean(zb.isPaused && zb.isPaused()), network: zb.network ? zb.network({{limit:{clamped_limit}}}) : {{inflight:0,total:0,entries:[]}}, console: zb.console ? zb.console({{limit:{clamped_limit}}}) : {{total:0,entries:[]}} }}; }})()"
            );
            let res = active.backend.eval_bridge(&expr, 5).await.ok();
            (vis, paused, res)
        };
        let scrubbed = probe.map(|v| self.scrub_json_value(v)).unwrap_or(Value::Null);
        let page_paused = scrubbed
            .get("paused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let network = scrubbed
            .get("network")
            .cloned()
            .unwrap_or_else(|| json!({ "inflight": 0, "total": 0, "entries": [] }));
        let console = scrubbed
            .get("console")
            .cloned()
            .unwrap_or_else(|| json!({ "total": 0, "entries": [] }));
        json!({
            "ok": true,
            "running": true,
            "status": status,
            "paused_by_human": backend_paused || page_paused,
            "supports_visual_capture": supports_visual,
            "network": network,
            "console": console,
        })
    }

    /// Non-spawning viewport PNG capture for the WebUI Live Browser Inspector.
    /// Returns `Ok(None)` if the browser is hibernated (`0 MB` RAM preserved).
    pub async fn live_preview_screenshot(&self) -> Result<Option<Value>> {
        use base64::Engine as _;

        let mut guard = self.session.lock().await;
        let Some(active) = guard.as_mut() else {
            return Ok(None);
        };
        if !active.backend.is_alive() {
            *guard = None;
            return Ok(None);
        }
        let backend_name = active.backend.backend_name().to_string();
        if !active.backend.supports_visual_capture() {
            return Ok(Some(json!({
                "supported": false,
                "backend": backend_name,
            })));
        }
        let _ = active
            .backend
            .eval_bridge(
                "window.__zbrowser && window.__zbrowser.hideOverlayForCapture && window.__zbrowser.hideOverlayForCapture()",
                4,
            )
            .await;
        let png_res = active.backend.capture_png(false).await;
        let _ = active
            .backend
            .eval_bridge(
                "window.__zbrowser && window.__zbrowser.restoreOverlayAfterCapture && window.__zbrowser.restoreOverlayAfterCapture()",
                4,
            )
            .await;
        let png = png_res?;
        let tabs = active.backend.list_tabs().await.unwrap_or_default();
        let active_tab = tabs.iter().find(|t| t.active).or_else(|| tabs.first());
        let active_url = active_tab
            .map(|t| self.scrub_output(&t.url))
            .unwrap_or_default();
        let active_title = active_tab
            .map(|t| self.scrub_output(&t.title))
            .unwrap_or_default();
        let encoded = base64::engine::general_purpose::STANDARD.encode(&png);
        Ok(Some(json!({
            "supported": true,
            "backend": backend_name,
            "mime": "image/png",
            "bytes": png.len(),
            "data_url": format!("data:image/png;base64,{encoded}"),
            "url": active_url,
            "title": active_title,
        })))
    }

    /// Non-spawning 1-click Human Takeover Pause/Resume toggle for the WebUI Inspector.
    pub async fn set_human_takeover(&self, paused: bool) -> Result<Value> {
        let mut guard = self.session.lock().await;
        let Some(active) = guard.as_mut() else {
            return Ok(json!({
                "ok": false,
                "running": false,
                "paused_by_human": false,
            }));
        };
        if !active.backend.is_alive() {
            *guard = None;
            return Ok(json!({
                "ok": false,
                "running": false,
                "paused_by_human": false,
            }));
        }
        active.backend.set_human_takeover(paused);
        let _ = active
            .backend
            .eval_bridge(
                &format!(
                    "window.__zbrowser && window.__zbrowser.setHumanTakeover && window.__zbrowser.setHumanTakeover({paused})"
                ),
                5,
            )
            .await;
        active.last_used = Instant::now();
        active.last_action = Some(match paused {
            true => "human_takeover:paused".into(),
            false => "human_takeover:resumed".into(),
        });
        drop(guard);
        self.touch_activity();
        Ok(json!({
            "ok": true,
            "running": true,
            "paused_by_human": paused,
        }))
    }

    /// Switches tabs only if a live session is already open (never wakes a hibernated browser).
    pub async fn switch_tab_if_running(&self, tab_ref: &str) -> Result<Option<BrowserTabInfo>> {
        let is_running = {
            let mut guard = self.session.lock().await;
            guard.as_mut().is_some_and(|a| a.backend.is_alive())
        };
        if !is_running {
            return Ok(None);
        }
        self.switch_tab(tab_ref, None).await.map(Some)
    }

    /// Closes a tab only if a live session is already open (never wakes a hibernated browser).
    pub async fn close_tab_if_running(
        &self,
        tab_ref: Option<&str>,
    ) -> Result<Option<Vec<BrowserTabInfo>>> {
        let is_running = {
            let mut guard = self.session.lock().await;
            guard.as_mut().is_some_and(|a| a.backend.is_alive())
        };
        if !is_running {
            return Ok(None);
        }
        self.close_tab(tab_ref).await.map(Some)
    }

    pub async fn frames(
        &self,
        op: &str,
        target: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<Value> {
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let norm = op.trim().to_ascii_lowercase();
        let out = match norm.as_str() {
            "select" | "switch" => {
                let selected = active.backend.select_frame(target).await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(
                        active,
                        &id,
                        workspace,
                        &format!("frame:select {}", selected.frame_id),
                    );
                }
                json!({"ok": true, "op": "select", "frame": selected})
            }
            "main" | "top" | "reset" => {
                let selected = active.backend.select_frame(None).await?;
                if let Some(id) = tid {
                    Self::record_tab_activity(active, &id, workspace, "frame:main");
                }
                json!({"ok": true, "op": "main", "frame": selected})
            }
            _ => {
                let list = active.backend.list_frames().await?;
                json!({"ok": true, "op": "list", "count": list.len(), "frames": list})
            }
        };
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(out))
    }

    pub async fn export_network_har(
        &self,
        query: &str,
        limit: u64,
        clear: bool,
        workspace: Option<&str>,
    ) -> Result<(Value, usize, String)> {
        let net = self
            .call_bridge_method(
                "network",
                json!({"limit": limit, "filter": query, "clear": clear}),
                ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                workspace,
            )
            .await?;
        let info = self
            .call_bridge_method("info", json!({}), 8, workspace)
            .await
            .unwrap_or(Value::Null);
        let url = info.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        let title = info.get("title").and_then(Value::as_str).unwrap_or("");
        let entries = net
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let count = entries.len();
        let har = self.scrub_json_value(build_har_1_2(&url, title, &entries));
        Ok((har, count, url))
    }

    pub async fn raw_cdp(
        &self,
        method: &str,
        params: Value,
        workspace: Option<&str>,
    ) -> Result<Value> {
        if is_cdp_method_denied(method) {
            return Err(ZenkoError::Tool(format!(
                "CDP method `{method}` is blocked by Zenko's security policy; use the jailed `zbrowser` actions instead."
            )));
        }
        self.ensure_running().await?;
        let mut guard = self.session.lock().await;
        let active = guard.as_mut().ok_or_else(|| ZenkoError::Tool("browser closed".into()))?;
        let tid = Self::ensure_workspace_tab_locked(active, workspace).await?;
        let res = active.backend.raw_cdp(method, params).await?;
        if let Some(id) = tid {
            Self::record_tab_activity(active, &id, workspace, &format!("cdp:{method}"));
        }
        drop(guard);
        self.touch_activity();
        Ok(self.scrub_json_value(res))
    }

    /// Automatic JS-SPA escalation hook used by `zsearch(read_top=...)`:
    /// opens an ephemeral headless render when static HTTP receives an empty JS shell,
    /// extracts clean rendered Markdown, and returns `(title, markdown)`.
    pub async fn render_spa_markdown(
        &self,
        url: &str,
        max_chars: usize,
    ) -> Result<(Option<String>, String)> {
        let rendered = self
            .render_spa_page_ex(url, max_chars, false, 0, "zsearch_spa")
            .await?;
        Ok((rendered.title, rendered.markdown))
    }

    /// Extended SPA render supporting Crawl4AI-style virtual scroll capture, rendered DOM HTML
    /// extraction (so `zcrawl` CSS schemas/adaptive selectors work on JS SPAs), and named worker
    /// tab slots for Kitesurf-style bounded parallel browser crawling.
    pub async fn render_spa_page_ex(
        &self,
        url: &str,
        max_chars: usize,
        virtual_scroll: bool,
        scroll_steps: usize,
        slot_name: &str,
    ) -> Result<RenderedSpaPage> {
        let cfg = self.current_config();
        if !cfg.enabled || !cfg.auto_escalate_spa {
            return Err(ZenkoError::Tool("SPA browser escalation disabled".into()));
        }
        validate_browser_url(url, &cfg).await?;
        self.ensure_running().await?;

        let cap = max_chars.clamp(ZBROWSER_MIN_MAX_CHARS, ZBROWSER_HARD_MAX_CHARS);
        let ws = Some(slot_name);
        let (_, _, tab) = self.navigate(url, true, ws, false).await?;
        let _ = self
            .call_bridge_method(
                "waitFor",
                json!({"networkIdle": true, "timeoutMs": 5000}),
                8,
                ws,
            )
            .await;
        if virtual_scroll {
            let steps = scroll_steps.clamp(1, 20);
            let _ = self
                .call_bridge_method(
                    "scroll",
                    json!({"virtualScroll": true, "steps": steps, "settleMs": 260}),
                    ((steps as u64) * 2).clamp(10, 30),
                    ws,
                )
                .await;
        }
        let extracted = self
            .call_bridge_method("extract", json!({"maxChars": cap}), 10, ws)
            .await;
        let html_val = self
            .call_bridge_method("pageHtml", json!({"maxBytes": 512 * 1024}), 8, ws)
            .await
            .unwrap_or(Value::Null);
        let _ = self.close_tab(Some(&tab.id)).await;

        let val = extracted?;
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let md = val
            .get("markdown")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let html = html_val
            .get("html")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok(RenderedSpaPage {
            title,
            markdown: md,
            html,
        })
    }

    /// Checks whether a click/submit target looks like an irreversible financial or destructive action.
    pub fn looks_sensitive_action(label: &str) -> bool {
        let lower = label.to_ascii_lowercase();
        ZBROWSER_SENSITIVE_ACTION_KEYWORDS
            .iter()
            .any(|kw| lower.contains(kw))
    }

    fn scrub_json_value(&self, val: Value) -> Value {
        let secrets = self.vault.all_values();
        scrub_value_recursive(val, &secrets)
    }
}

fn build_watchdog_target_sig(payload: &Value) -> String {
    for key in ["ref", "selector", "name", "text", "placeholder", "direction"] {
        if let Some(val) = payload
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return format!("{key}={}", &val[..val.floor_char_boundary(val.len().min(48))]);
        }
    }
    if let Some(idx) = payload.get("index").and_then(Value::as_u64) {
        return format!("index={idx}");
    }
    if let (Some(x), Some(y)) = (
        payload.get("x").and_then(Value::as_f64),
        payload.get("y").and_then(Value::as_f64),
    ) {
        return format!("xy={x:.0},{y:.0}");
    }
    String::new()
}

fn scrub_value_recursive(val: Value, secrets: &[String]) -> Value {
    match val {
        Value::String(s) => Value::String(scrub_secrets(&sanitize_untrusted_markup(&s), secrets)),
        Value::Array(arr) => Value::Array(
            arr.into_iter()
                .map(|v| scrub_value_recursive(v, secrets))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, scrub_value_recursive(v, secrets)))
                .collect(),
        ),
        other => other,
    }
}

pub fn clamp_browser_chars(raw: Option<u64>) -> usize {
    raw.map(|n| n as usize)
        .unwrap_or(ZBROWSER_DEFAULT_MAX_CHARS)
        .clamp(ZBROWSER_MIN_MAX_CHARS, ZBROWSER_HARD_MAX_CHARS)
}

fn parse_cookie_match_url(raw: &str) -> Option<(String, String, bool)> {
    let trimmed = raw.trim();
    let (is_https, rest) = match trimmed.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("https") => (true, r),
        Some((s, r)) if s.eq_ignore_ascii_case("http") => (false, r),
        _ => return None,
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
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
    }
    .trim()
    .to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let tail = &rest[authority_end..];
    let raw_path = tail.split(['?', '#']).next().unwrap_or("/");
    let path = match raw_path.starts_with('/') {
        true => raw_path.to_string(),
        false => "/".to_string(),
    };
    Some((host, path, is_https))
}

fn cookie_domain_matches(cookie_domain: &str, target_host: &str) -> bool {
    let dom = cookie_domain.trim().trim_start_matches('.').to_ascii_lowercase();
    if dom.is_empty() {
        return true;
    }
    if target_host == dom {
        return true;
    }
    target_host
        .strip_suffix(&dom)
        .is_some_and(|prefix| prefix.ends_with('.'))
}

fn cookie_path_matches(cookie_path: &str, target_path: &str) -> bool {
    let cp = match cookie_path.trim() {
        "" => "/",
        p => p,
    };
    if target_path == cp || cp == "/" {
        return true;
    }
    match target_path.strip_prefix(cp) {
        Some(rest) => cp.ends_with('/') || rest.is_empty() || rest.starts_with('/'),
        None => false,
    }
}

fn format_cookie_header_for_target(
    cookies: &[Value],
    target_host: &str,
    target_path: &str,
    is_https: bool,
) -> Option<String> {
    let mut pairs: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for c in cookies {
        if pairs.len() >= 24 {
            break;
        }
        let Some(name) = c
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
        else {
            continue;
        };
        let value = c.get("value").and_then(Value::as_str).unwrap_or("");
        if value.len() > 512 {
            continue;
        }
        let secure = c.get("secure").and_then(Value::as_bool).unwrap_or(false);
        if secure && !is_https {
            continue;
        }
        let domain = c.get("domain").and_then(Value::as_str).unwrap_or("");
        if !cookie_domain_matches(domain, target_host) {
            continue;
        }
        let path = c.get("path").and_then(Value::as_str).unwrap_or("/");
        if !cookie_path_matches(path, target_path) {
            continue;
        }
        if seen.insert(name.to_string()) {
            pairs.push(format!("{name}={value}"));
        }
    }
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

fn redact_cookies(cookies: Vec<Value>, reveal: bool) -> Vec<Value> {
    cookies
        .into_iter()
        .map(|mut item| {
            if let Some(obj) = item.as_object_mut() {
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let is_sensitive = ZBROWSER_SENSITIVE_COOKIE_TOKENS
                    .iter()
                    .any(|tok| name.contains(tok));
                if !reveal && is_sensitive {
                    obj.insert("value".into(), json!("[REDACTED]"));
                    obj.insert("redacted".into(), json!(true));
                } else {
                    obj.insert("redacted".into(), json!(false));
                }
            }
            item
        })
        .collect()
}

/// Measures `(rss_mb, pss_mb, renderer_count)` across `root_pid` and all descendant processes
/// from Linux `/proc` (`status` + `smaps_rollup` + `comm`/`cmdline`).
#[cfg(target_os = "linux")]
pub fn measure_process_tree_stats(root_pid: u32) -> Option<(u64, u64, usize)> {
    let entries = std::fs::read_dir("/proc").ok()?;
    let mut rss_kb: HashMap<u32, u64> = HashMap::new();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();

    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(String::from) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let mut ppid: Option<u32> = None;
        let mut vm_rss: u64 = 0;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("PPid:") {
                ppid = rest.trim().parse::<u32>().ok();
            } else if let Some(rest) = line.strip_prefix("VmRSS:") {
                vm_rss = rest
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<u64>().ok())
                    .unwrap_or(0);
            }
        }
        rss_kb.insert(pid, vm_rss);
        if let Some(parent) = ppid {
            children.entry(parent).or_default().push(pid);
        }
    }

    if !rss_kb.contains_key(&root_pid) {
        return None;
    }
    let mut total_rss_kb: u64 = 0;
    let mut total_pss_kb: u64 = 0;
    let mut renderers: usize = 0;
    let mut visited: HashSet<u32> = HashSet::new();
    let mut queue: VecDeque<u32> = VecDeque::from([root_pid]);
    while let Some(pid) = queue.pop_front() {
        if !visited.insert(pid) {
            continue;
        }
        let proc_rss = rss_kb.get(&pid).copied().unwrap_or(0);
        total_rss_kb = total_rss_kb.saturating_add(proc_rss);
        let pss_val = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
            .ok()
            .and_then(|s| {
                s.lines().find_map(|ln| {
                    ln.strip_prefix("Pss:")
                        .and_then(|r| r.split_whitespace().next())
                        .and_then(|n| n.parse::<u64>().ok())
                })
            })
            .unwrap_or(proc_rss);
        total_pss_kb = total_pss_kb.saturating_add(pss_val);

        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        let comm_t = comm.trim();
        let is_renderer = comm_t.starts_with("WebKitWebProce")
            || comm_t.starts_with("Isolated Web Co")
            || comm_t == "Web Content"
            || std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
                .map(|c| c.contains("--type=renderer"))
                .unwrap_or(false);
        if is_renderer {
            renderers += 1;
        }

        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                queue.push_back(kid);
            }
        }
    }
    Some((
        total_rss_kb.div_ceil(1024),
        total_pss_kb.div_ceil(1024),
        renderers,
    ))
}

#[cfg(not(target_os = "linux"))]
pub fn measure_process_tree_stats(_root_pid: u32) -> Option<(u64, u64, usize)> {
    None
}

/// Sums `VmRSS` across `root_pid` and all descendant processes from Linux `/proc/<pid>/status`.
pub fn measure_process_tree_rss_mb(root_pid: u32) -> Option<u64> {
    measure_process_tree_stats(root_pid).map(|(rss, _, _)| rss)
}

fn extract_ax_ref(target: &Value) -> Option<String> {
    let raw = target.get("ref").and_then(Value::as_str)?.trim();
    let norm = raw.strip_prefix('@').unwrap_or(raw).to_ascii_lowercase();
    let digits = norm.strip_prefix("ax")?;
    match !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        true => Some(norm),
        false => None,
    }
}

fn is_backend_available(
    kind: BrowserBackendKind,
    mode: BrowserDisplayMode,
    cfg: &BrowserConfig,
) -> bool {
    match kind {
        BrowserBackendKind::Webkit => is_webkit_ready(mode),
        BrowserBackendKind::Firefox => discover_firefox_binary(&cfg.binary_path).is_some(),
        BrowserBackendKind::Helium
        | BrowserBackendKind::Brave
        | BrowserBackendKind::Vivaldi
        | BrowserBackendKind::Edge => {
            discover_named_chromium_binary(kind, "", mode).is_some()
        }
        BrowserBackendKind::Safari => {
            mode == BrowserDisplayMode::Gui && discover_safari_binary().is_some()
        }
        BrowserBackendKind::Cdp => discover_chromium_binary(&cfg.binary_path, mode).is_some(),
        BrowserBackendKind::Moli => {
            mode == BrowserDisplayMode::Headless && discover_moli_binary().is_some()
        }
        BrowserBackendKind::Obscura => {
            mode == BrowserDisplayMode::Headless && discover_obscura_binary().is_some()
        }
        BrowserBackendKind::Lightpanda => {
            mode == BrowserDisplayMode::Headless && discover_lightpanda_binary().is_some()
        }
        BrowserBackendKind::Auto => false,
    }
}

fn resolve_priority_order(cfg: &BrowserConfig) -> Vec<BrowserBackendKind> {
    let mut order: Vec<BrowserBackendKind> = cfg
        .priority_order
        .iter()
        .filter_map(|raw| BrowserBackendKind::parse(raw))
        .filter(|&k| k != BrowserBackendKind::Auto)
        .collect();
    if order.is_empty() {
        order = ZBROWSER_DEFAULT_PRIORITY_ORDER
            .iter()
            .filter_map(|raw| BrowserBackendKind::parse(raw))
            .collect();
    }
    order
}

fn select_first_available(
    priority: &[BrowserBackendKind],
    mode: BrowserDisplayMode,
    cfg: &BrowserConfig,
) -> BrowserBackendKind {
    priority
        .iter()
        .copied()
        .find(|&kind| is_backend_available(kind, mode, cfg))
        .unwrap_or(BrowserBackendKind::Cdp)
}

fn backend_id_for(kind: BrowserBackendKind) -> &'static str {
    match kind {
        BrowserBackendKind::Moli => ZBROWSER_BACKEND_ID_MOLI,
        BrowserBackendKind::Obscura => ZBROWSER_BACKEND_ID_OBSCURA,
        BrowserBackendKind::Lightpanda => ZBROWSER_BACKEND_ID_LIGHTPANDA,
        BrowserBackendKind::Webkit => ZBROWSER_BACKEND_ID_WEBKIT,
        BrowserBackendKind::Firefox => ZBROWSER_BACKEND_ID_FIREFOX,
        BrowserBackendKind::Helium
        | BrowserBackendKind::Safari
        | BrowserBackendKind::Brave
        | BrowserBackendKind::Vivaldi
        | BrowserBackendKind::Edge
        | BrowserBackendKind::Cdp
        | BrowserBackendKind::Auto => ZBROWSER_BACKEND_ID_CDP,
    }
}

pub fn is_zero_paint_kind(kind: BrowserBackendKind) -> bool {
    matches!(
        kind,
        BrowserBackendKind::Lightpanda | BrowserBackendKind::Moli | BrowserBackendKind::Obscura
    )
}

/// Deterministic capability classifier deciding whether an active Tier-1 zero-paint backend
/// (`lightpanda` / `moli` / `obscura`) must escalate to a Tier-2 full renderer (`webkit` / `cdp`).
pub fn classify_tier_escalation(
    active_backend_id: &str,
    action: BrowserAction,
    mode: BrowserDisplayMode,
) -> bool {
    let is_tier1 = matches!(
        active_backend_id,
        ZBROWSER_BACKEND_ID_LIGHTPANDA | ZBROWSER_BACKEND_ID_MOLI | ZBROWSER_BACKEND_ID_OBSCURA
    );
    if !is_tier1 {
        return false;
    }
    mode == BrowserDisplayMode::Gui
        || matches!(
            action,
            BrowserAction::Screenshot
                | BrowserAction::Pdf
                | BrowserAction::Show
                | BrowserAction::DragDrop
                | BrowserAction::DevTools
        )
}

fn domain_suffix_match(host: &str, domain: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let d = domain.trim().trim_start_matches('.').to_ascii_lowercase();
    !h.is_empty() && !d.is_empty() && (h == d || h.ends_with(&format!(".{d}")))
}

/// Pure deterministic per-domain engine hint lookup (longest suffix match, zero regex).
/// Checks user `[browser].domain_backends` first, then `ZBROWSER_DOMAIN_ENGINE_HINTS`
/// when `cfg.auto_domain_routing = true`.
pub fn resolve_domain_hint_kind(url: &str, cfg: &BrowserConfig) -> Option<BrowserBackendKind> {
    let host = profile_store::extract_domain(url);
    if host.is_empty() {
        return None;
    }
    let mut best_user: Option<(usize, BrowserBackendKind)> = None;
    for (dom, raw_be) in &cfg.domain_backends {
        if domain_suffix_match(&host, dom)
            && let Some(kind) = BrowserBackendKind::parse(raw_be)
            && kind != BrowserBackendKind::Auto
        {
            let score = dom.trim().len();
            if best_user.is_none_or(|(prev, _)| score > prev) {
                best_user = Some((score, kind));
            }
        }
    }
    if let Some((_, kind)) = best_user {
        return Some(kind);
    }
    if !cfg.auto_domain_routing {
        return None;
    }
    let mut best_hint: Option<(usize, BrowserBackendKind)> = None;
    for &(dom, raw_be) in ZBROWSER_DOMAIN_ENGINE_HINTS {
        if domain_suffix_match(&host, dom)
            && let Some(kind) = BrowserBackendKind::parse(raw_be)
        {
            let score = dom.len();
            if best_hint.is_none_or(|(prev, _)| score > prev) {
                best_hint = Some((score, kind));
            }
        }
    }
    best_hint.map(|(_, k)| k)
}

/// Resolves an installed, available per-domain preferred engine for `url` in `mode`.
/// If the domain hints `cdp` (Chromium/Blink), prefers any installed Chromium-family browser
/// in user priority order (`helium` -> `brave` -> `vivaldi` -> `edge` -> `cdp`).
pub fn resolve_domain_preferred_backend(
    url: &str,
    cfg: &BrowserConfig,
    mode: BrowserDisplayMode,
) -> Option<BrowserBackendKind> {
    let hinted = resolve_domain_hint_kind(url, cfg)?;
    if is_backend_available(hinted, mode, cfg) {
        return Some(hinted);
    }
    if hinted == BrowserBackendKind::Cdp {
        for cand in [
            BrowserBackendKind::Helium,
            BrowserBackendKind::Brave,
            BrowserBackendKind::Vivaldi,
            BrowserBackendKind::Edge,
            BrowserBackendKind::Cdp,
            BrowserBackendKind::Firefox,
        ] {
            if is_backend_available(cand, mode, cfg) {
                return Some(cand);
            }
        }
    }
    None
}

fn build_recorded_step_from_bridge(method: &str, payload: &Value) -> Option<Value> {
    let action_name = match method {
        "click" => "click",
        "type" => "type",
        "fillForm" => "fill_form",
        "select" => "select",
        "scroll" => "scroll",
        "waitFor" => "wait_for",
        _ => return None,
    };
    let mut map = payload.as_object()?.clone();
    map.remove("gui");
    map.remove("password");
    map.insert("action".into(), json!(action_name));
    Some(Value::Object(map))
}

async fn launch_candidate_backend(
    kind: BrowserBackendKind,
    spec: LaunchSpec,
) -> Result<Box<dyn BrowserBackend>> {
    match kind {
        BrowserBackendKind::Webkit => Ok(Box::new(WebKitBackend::launch(spec).await?)),
        BrowserBackendKind::Firefox => Ok(Box::new(BidiBackend::launch(spec).await?)),
        BrowserBackendKind::Safari => Err(ZenkoError::Config(
            "Safari WebDriver automation is only available on macOS; pick Zenko Browser (`webkit`), Firefox, Helium, or Chrome in Settings."
                .into(),
        )),
        BrowserBackendKind::Moli
        | BrowserBackendKind::Obscura
        | BrowserBackendKind::Lightpanda
        | BrowserBackendKind::Helium
        | BrowserBackendKind::Brave
        | BrowserBackendKind::Vivaldi
        | BrowserBackendKind::Edge
        | BrowserBackendKind::Cdp
        | BrowserBackendKind::Auto => Ok(Box::new(CdpBackend::launch(spec).await?)),
    }
}

/// Resolves an ordered multi-engine candidate pool for launch fallback.
/// In `Auto` mode (or zero-paint engines escalated to GUI), returns every available engine
/// in `priority_order`, moving recently failed engines within `ZBROWSER_BACKEND_FAILURE_COOLDOWN_SECS`
/// to the end so fallback happens automatically without permanently bricking any backend.
fn resolve_candidate_backends(
    requested: BrowserBackendKind,
    mode: BrowserDisplayMode,
    cfg: &BrowserConfig,
    failures: &HashMap<(BrowserBackendKind, BrowserDisplayMode), Instant>,
    now: Instant,
) -> Vec<BrowserBackendKind> {
    if mode == BrowserDisplayMode::Attach || !cfg.cdp_url.trim().is_empty() {
        return vec![BrowserBackendKind::Cdp];
    }
    let use_priority_pool = matches!(
        (requested, mode),
        (BrowserBackendKind::Auto, _)
            | (
                BrowserBackendKind::Moli
                    | BrowserBackendKind::Obscura
                    | BrowserBackendKind::Lightpanda,
                BrowserDisplayMode::Gui | BrowserDisplayMode::Attach
            )
    );
    if !use_priority_pool {
        return vec![requested];
    }
    let cooldown = Duration::from_secs(ZBROWSER_BACKEND_FAILURE_COOLDOWN_SECS);
    let mut priority: Vec<BrowserBackendKind> = Vec::new();
    // Tier-1 zero-paint / structure-first headless fast path (`lightpanda` / `moli` / `obscura`)
    // runs ahead of full renderers in `auto` headless mode when enabled, cutting RAM 4-8x
    // and auto-escalating seamlessly on visual/GUI operations.
    if requested == BrowserBackendKind::Auto
        && mode == BrowserDisplayMode::Headless
        && cfg.headless_fast_engine
    {
        for raw in ZBROWSER_HEADLESS_FAST_ENGINES {
            if let Some(k) = BrowserBackendKind::parse(raw) {
                priority.push(k);
            }
        }
    }
    priority.extend(resolve_priority_order(cfg));
    let mut healthy: Vec<BrowserBackendKind> = Vec::new();
    let mut cooled: Vec<BrowserBackendKind> = Vec::new();
    for kind in priority {
        if healthy.contains(&kind) || cooled.contains(&kind) {
            continue;
        }
        if !is_backend_available(kind, mode, cfg) {
            continue;
        }
        let in_cooldown = failures
            .get(&(kind, mode))
            .is_some_and(|failed_at| now.saturating_duration_since(*failed_at) < cooldown);
        match in_cooldown {
            true => cooled.push(kind),
            false => healthy.push(kind),
        }
    }
    healthy.extend(cooled);
    if healthy.is_empty() {
        healthy.push(BrowserBackendKind::Cdp);
    }
    healthy
}

fn resolve_effective_backend(
    requested: BrowserBackendKind,
    mode: BrowserDisplayMode,
    cfg: &BrowserConfig,
) -> BrowserBackendKind {
    if mode == BrowserDisplayMode::Attach || !cfg.cdp_url.trim().is_empty() {
        return BrowserBackendKind::Cdp;
    }
    let priority = resolve_priority_order(cfg);
    match (requested, mode) {
        (
            BrowserBackendKind::Moli | BrowserBackendKind::Obscura | BrowserBackendKind::Lightpanda,
            BrowserDisplayMode::Headless,
        ) => requested,
        (
            BrowserBackendKind::Moli | BrowserBackendKind::Obscura | BrowserBackendKind::Lightpanda,
            BrowserDisplayMode::Gui | BrowserDisplayMode::Attach,
        ) => select_first_available(&priority, mode, cfg),
        (BrowserBackendKind::Auto, _) => select_first_available(&priority, mode, cfg),
        (explicit, _) => explicit,
    }
}

fn is_navigation_context_error(err: &ZenkoError) -> bool {
    let lower = err.to_string().to_ascii_lowercase();
    zenko_core::ZBROWSER_NAV_CONTEXT_ERROR_MARKERS
        .iter()
        .any(|needle| lower.contains(needle))
}

fn is_dead_channel_error(err: &ZenkoError) -> bool {
    let lower = err.to_string().to_ascii_lowercase();
    ZBROWSER_DEAD_CHANNEL_MARKERS
        .iter()
        .any(|needle| lower.contains(needle))
}

fn is_recoverable_nav_timeout(err: &ZenkoError) -> bool {
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("rpc `navigate` timed out")
        || lower.contains("cdp `page.navigate` timed out")
        || lower.contains("bidi `browsingcontext.navigate` timed out")
}

/// Normalizes raw `eval_js` code into a single async-awaitable expression so multi-statement
/// scripts (`const v = ...; return v;`) execute cleanly across WebKit, CDP, and BiDi without
/// triggering `SyntaxError` inside `return await (<expr>);` wrappers (zero regex).
fn normalize_eval_js_expression(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "null".to_string();
    }
    let starts_with_stmt = ZBROWSER_EVAL_JS_STMT_PREFIXES
        .iter()
        .any(|prefix| trimmed.starts_with(prefix));
    let starts_like_expr = matches!(trimmed.as_bytes().first(), Some(b'(' | b'[' | b'{'));
    let is_stmt_block = starts_with_stmt || (!starts_like_expr && trimmed.contains(';'));
    match is_stmt_block {
        true => format!("(async () => {{\n{trimmed}\n}})()"),
        false => trimmed.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssrf::parse_nav_url;

    #[test]
    fn navigation_context_error_classifier_matches_cdp_and_webkit_navigation_races() {
        assert!(is_navigation_context_error(&ZenkoError::Tool(
            "CDP error: Inspected target navigated or closed".into()
        )));
        assert!(is_navigation_context_error(&ZenkoError::Tool(
            "Execution context was destroyed.".into()
        )));
        assert!(is_navigation_context_error(&ZenkoError::Tool(
            "JavaScript evaluation was cancelled".into()
        )));
        assert!(is_navigation_context_error(&ZenkoError::Tool(
            "Completion handler no longer reachable".into()
        )));
        assert!(!is_navigation_context_error(&ZenkoError::Tool(
            "Element not found for click target".into()
        )));
    }

    #[test]
    fn backend_selector_resolves_attach_and_explicit_kinds_deterministically() {
        let cfg = BrowserConfig::default();
        assert_eq!(
            resolve_effective_backend(BrowserBackendKind::Webkit, BrowserDisplayMode::Attach, &cfg),
            BrowserBackendKind::Cdp
        );
        assert_eq!(
            resolve_effective_backend(BrowserBackendKind::Webkit, BrowserDisplayMode::Headless, &cfg),
            BrowserBackendKind::Webkit
        );
        assert_eq!(
            resolve_effective_backend(BrowserBackendKind::Cdp, BrowserDisplayMode::Headless, &cfg),
            BrowserBackendKind::Cdp
        );
        assert_eq!(
            resolve_effective_backend(
                BrowserBackendKind::Lightpanda,
                BrowserDisplayMode::Headless,
                &cfg
            ),
            BrowserBackendKind::Lightpanda
        );
        assert_ne!(
            resolve_effective_backend(BrowserBackendKind::Lightpanda, BrowserDisplayMode::Gui, &cfg),
            BrowserBackendKind::Lightpanda
        );
        assert_eq!(BrowserBackendKind::parse("webkit2gtk"), Some(BrowserBackendKind::Webkit));
        assert_eq!(BrowserBackendKind::parse("cdp_chromium"), Some(BrowserBackendKind::Cdp));
        assert_eq!(BrowserBackendKind::parse("lightpanda"), Some(BrowserBackendKind::Lightpanda));
        assert_eq!(BrowserBackendKind::parse("moli"), Some(BrowserBackendKind::Moli));
        assert_eq!(BrowserBackendKind::parse("obscura"), Some(BrowserBackendKind::Obscura));
        assert_eq!(
            resolve_effective_backend(BrowserBackendKind::Moli, BrowserDisplayMode::Headless, &cfg),
            BrowserBackendKind::Moli
        );
        assert_eq!(
            resolve_effective_backend(
                BrowserBackendKind::Obscura,
                BrowserDisplayMode::Headless,
                &cfg
            ),
            BrowserBackendKind::Obscura
        );
        assert_ne!(
            resolve_effective_backend(BrowserBackendKind::Moli, BrowserDisplayMode::Gui, &cfg),
            BrowserBackendKind::Moli
        );
        assert_ne!(
            resolve_effective_backend(BrowserBackendKind::Obscura, BrowserDisplayMode::Gui, &cfg),
            BrowserBackendKind::Obscura
        );
    }

    #[test]
    fn allowed_domains_guard_enforces_exact_and_subdomain_matching() {
        use crate::ssrf::is_host_in_allowed_domains;
        let rules = vec!["https://example.com/path".to_string(), "*.github.com".to_string()];
        assert!(is_host_in_allowed_domains("example.com", &rules));
        assert!(is_host_in_allowed_domains("app.example.com", &rules));
        assert!(is_host_in_allowed_domains("api.github.com", &rules));
        assert!(!is_host_in_allowed_domains("notexample.com", &rules));
        assert!(!is_host_in_allowed_domains("evil.org", &rules));
        assert!(is_host_in_allowed_domains("anything.org", &[]));
    }

    #[test]
    fn cdp_security_denylist_blocks_jail_escape_methods_and_allows_safe_overrides() {
        assert!(is_cdp_method_denied("DOM.setFileInputFiles"));
        assert!(is_cdp_method_denied("browser.setDownloadBehavior"));
        assert!(is_cdp_method_denied("Page.setDownloadBehavior"));
        assert!(is_cdp_method_denied("IO.read"));
        assert!(is_cdp_method_denied("FileSystem.getDirectory"));
        assert!(!is_cdp_method_denied("Emulation.setTimezoneOverride"));
        assert!(!is_cdp_method_denied("Accessibility.getFullAXTree"));
    }

    #[test]
    fn cookie_redactor_masks_sensitive_tokens_by_default_and_preserves_benign_cookies() {
        let input = vec![
            json!({"name": "session_id", "value": "secret-abc-123"}),
            json!({"name": "theme", "value": "obsidian"}),
            json!({"name": "XSRF-TOKEN", "value": "csrf-xyz"}),
        ];
        let masked = redact_cookies(input.clone(), false);
        assert_eq!(masked[0]["value"], "[REDACTED]");
        assert_eq!(masked[0]["redacted"], true);
        assert_eq!(masked[1]["value"], "obsidian");
        assert_eq!(masked[1]["redacted"], false);
        assert_eq!(masked[2]["value"], "[REDACTED]");
        assert_eq!(masked[2]["redacted"], true);

        let revealed = redact_cookies(input, true);
        assert_eq!(revealed[0]["value"], "secret-abc-123");
        assert_eq!(revealed[0]["redacted"], false);
    }

    #[test]
    fn mutating_classifier_distinguishes_read_only_vs_mutating_browser_actions() {
        use zenko_core::is_zbrowser_args_mutating;
        assert!(!is_zbrowser_args_mutating(&json!({"action": "pdf"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "suspend_idle"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "inspect"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "diff"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "downloads"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "state", "state_op": "list"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "state", "state_op": "save"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "state", "state_op": "load"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "route", "route_op": "list"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "route", "route_op": "mock"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "route", "route_op": "block"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "dialog"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "dialog", "dialog_op": "status"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "dialog", "dialog_op": "accept"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "dialog", "dialog_op": "dismiss"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "drag_drop"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "cdp"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "cookies"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "cookies", "cookie_op": "list"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "cookies", "cookie_op": "clear"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "hover"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "upload_file"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "page_agent", "page_agent_op": "observe"})));
        assert!(!is_zbrowser_args_mutating(&json!({"action": "page_agent", "page_agent_op": "tools"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "page_agent", "page_agent_op": "act"})));
        assert!(is_zbrowser_args_mutating(&json!({"action": "page_agent", "page_agent_op": "call_tool"})));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn process_tree_rss_measures_current_process_on_linux() {
        let rss = measure_process_tree_rss_mb(std::process::id());
        assert!(rss.is_some_and(|mb| mb > 0));
    }

    #[tokio::test]
    #[ignore = "launches real headless Chromium against localhost test server"]
    async fn live_phase7_cdp_e2e_verifies_inspect_compositor_dialog_downloads_spaces_and_cdp() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let server_task = tokio::spawn(async move {
            let html = r#"<!doctype html><html><head><meta name="viewport" content="width=device-width, initial-scale=1"><title>Zenko Phase 7 E2E</title><style>
body{margin:0;padding:24px;font-family:sans-serif}
#clear-btn{position:fixed;left:40px;top:40px;width:140px;height:44px}
#covered-btn{position:fixed;left:40px;top:120px;width:140px;height:44px}
#blocker-overlay{position:fixed;left:35px;top:115px;width:155px;height:55px;background:rgba(0,0,0,0.5);z-index:99}
#drag-zone{position:fixed;left:260px;top:40px;width:300px;height:160px;border:1px solid #888}
#dl-link{position:fixed;left:40px;top:210px}
</style></head><body>
<button id="clear-btn" onclick="window.__clicks=(window.__clicks||0)+1">Clear Action</button>
<button id="covered-btn">Covered Action</button>
<div id="blocker-overlay">Modal Overlay</div>
<div id="drag-zone">Drag Zone</div>
<a id="dl-link" href="/file" download="zenko_phase7_check.txt">Download File</a>
<p id="low-c" style="position:fixed;left:40px;top:250px;color:#d0d0d0;background:#ffffff;font-size:14px">Faint Contrast</p>
<iframe name="child_frame" src="/child" style="position:fixed;left:40px;top:300px;width:240px;height:80px"></iframe>
<script>
window.__dragLog = { down: 0, moves: 0, up: 0, endX: 0, endY: 0 };
document.addEventListener('pointerdown', () => { window.__dragLog.down++; });
document.addEventListener('pointermove', (e) => { if (e.buttons === 1) { window.__dragLog.moves++; window.__dragLog.endX = Math.round(e.clientX); window.__dragLog.endY = Math.round(e.clientY); } });
document.addEventListener('pointerup', (e) => { window.__dragLog.up++; window.__dragLog.endX = Math.round(e.clientX); window.__dragLog.endY = Math.round(e.clientY); });
</script></body></html>"#;
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first = req.lines().next().unwrap_or("");
                    let resp = if first.starts_with("GET /file ") {
                        let body = "zenko-phase7-ok";
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Disposition: attachment; filename=\"zenko_phase7_check.txt\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                    } else if first.starts_with("GET /child ") {
                        let child_html = "<!doctype html><html><body><button id=\"inner-btn\">Inside Frame</button></body></html>";
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            child_html.len(),
                            child_html
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            html.len(),
                            html
                        )
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let tmp = std::env::temp_dir().join(format!("zenko_phase7_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        let hub_dir = tmp.join("hub");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        std::fs::create_dir_all(&hub_dir).expect("mkdir hub");

        let cfg = Arc::new(RwLock::new(BrowserConfig {
            backend: "cdp".into(),
            default_mode: "headless".into(),
            allow_localhost: true,
            ..BrowserConfig::default()
        }));
        let vault = Arc::new(SecretVault::open(
            data_dir.join("vault.enc"),
            data_dir.join("vault.key"),
        ));
        let mgr = BrowserManager::new_with_hub(data_dir, hub_dir.clone(), cfg, vault);

        let base_url = format!("http://127.0.0.1:{port}/");
        let (_, title, _) = mgr
            .navigate(&base_url, false, Some("main_ws"), false)
            .await
            .expect("navigate");
        assert_eq!(title, "Zenko Phase 7 E2E");

        // 1. Inspect clear vs occluded elements
        let clear = mgr
            .call_bridge_method("inspect", json!({"selector": "#clear-btn"}), 10, Some("main_ws"))
            .await
            .expect("inspect clear");
        assert_eq!(clear["ok"], true);
        assert_eq!(clear["occluded"], false);
        let cx = clear["rect"]["center_x"].as_f64().expect("cx");
        let cy = clear["rect"]["center_y"].as_f64().expect("cy");

        let covered = mgr
            .call_bridge_method("inspect", json!({"selector": "#covered-btn"}), 10, Some("main_ws"))
            .await
            .expect("inspect covered");
        assert_eq!(covered["ok"], true);
        assert_eq!(covered["occluded"], true);
        assert!(
            covered["occluded_by"]
                .as_str()
                .unwrap_or("")
                .contains("blocker-overlay"),
            "expected blocker-overlay occlusion, got {covered}"
        );

        // 2. Compositor coordinate click
        let clk = mgr
            .click_compositor(cx, cy, "left", 1, Some("main_ws"))
            .await
            .expect("compositor click");
        assert_eq!(clk["ok"], true);
        let clicks = mgr
            .eval_js("window.__clicks", Some("main_ws"))
            .await
            .expect("clicks");
        assert_eq!(clicks, json!(1));

        // 3. Event-driven JS dialog capture + accept
        let _ = mgr
            .eval_js(
                "setTimeout(() => { window.__dlg = confirm('Zenko Phase 7?'); }, 40); true",
                Some("main_ws"),
            )
            .await
            .expect("trigger confirm");
        tokio::time::sleep(Duration::from_millis(250)).await;
        let dlg_status = mgr
            .dialog("status", None, Some("main_ws"))
            .await
            .expect("dialog status");
        assert_eq!(dlg_status["pending"]["dialog_type"], "confirm");
        assert_eq!(dlg_status["pending"]["message"], "Zenko Phase 7?");
        let _ = mgr
            .dialog("accept", None, Some("main_ws"))
            .await
            .expect("dialog accept");
        tokio::time::sleep(Duration::from_millis(120)).await;
        let dlg_val = mgr
            .eval_js("window.__dlg", Some("main_ws"))
            .await
            .expect("dlg val");
        assert_eq!(dlg_val, json!(true));

        // 4. Managed jailed download into hub:artifacts/downloads/
        let _ = mgr
            .call_bridge_method("click", json!({"selector": "#dl-link"}), 10, Some("main_ws"))
            .await
            .expect("click download");
        let mut completed_dl = None;
        for _ in 0..20 {
            let dls = mgr.downloads().await.expect("downloads");
            if let Some(done) = dls.into_iter().find(|d| d.state == "completed") {
                completed_dl = Some(done);
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let dl = completed_dl.expect("download did not complete");
        assert_eq!(dl.filename, "zenko_phase7_check.txt");
        assert_eq!(
            dl.hub_path.as_deref(),
            Some("hub:artifacts/downloads/zenko_phase7_check.txt")
        );
        let saved_body = std::fs::read_to_string(
            hub_dir
                .join(HUB_SUBDIR_ARTIFACTS_DOWNLOADS)
                .join("zenko_phase7_check.txt"),
        )
        .expect("read downloaded file");
        assert_eq!(saved_body, "zenko-phase7-ok");

        // 5. Smooth compositor drag_drop
        let dnd = mgr
            .drag_drop(
                json!({}),
                Some((280.0, 70.0)),
                json!({}),
                Some((490.0, 140.0)),
                6,
                Some("main_ws"),
            )
            .await
            .expect("drag_drop");
        assert_eq!(dnd["ok"], true);
        let drag_log = mgr
            .eval_js("window.__dragLog", Some("main_ws"))
            .await
            .expect("drag_log");
        assert!(drag_log["down"].as_u64().unwrap_or(0) >= 1);
        assert!(drag_log["moves"].as_u64().unwrap_or(0) >= 4);
        assert!(drag_log["up"].as_u64().unwrap_or(0) >= 1);

        // 6. Isolated BrowserContext Space cookie isolation
        let _ = mgr
            .eval_js("document.cookie = 'default_only=visible_here; path=/'", Some("main_ws"))
            .await
            .expect("set default cookie");
        let (_, _, space_tab) = mgr
            .navigate(&base_url, false, Some("clean_space"), true)
            .await
            .expect("open isolated space");
        assert!(space_tab.isolated);
        let space_cookie = mgr
            .eval_js("document.cookie", Some("clean_space"))
            .await
            .expect("read isolated space cookie");
        assert_eq!(space_cookie, json!(""));

        // 7. Raw CDP escape hatch + security denylist
        let _ = mgr
            .raw_cdp(
                "Emulation.setTimezoneOverride",
                json!({"timezoneId": "Asia/Tokyo"}),
                Some("clean_space"),
            )
            .await
            .expect("timezone override");
        let tz = mgr
            .eval_js(
                "Intl.DateTimeFormat().resolvedOptions().timeZone",
                Some("clean_space"),
            )
            .await
            .expect("tz");
        assert_eq!(tz, json!("Asia/Tokyo"));
        assert!(
            mgr.raw_cdp(
                "Browser.setDownloadBehavior",
                json!({"behavior": "allow", "downloadPath": "/tmp"}),
                Some("clean_space"),
            )
            .await
            .is_err()
        );

        // 8. Phase 8 + 12: Native CDP AXTree compression + direct `[axN]` clickable ref!
        let ax = mgr
            .snapshot_axtree("", "", 4000, true, Some("main_ws"))
            .await
            .expect("axtree");
        assert_eq!(ax["mode"], "axtree");
        let ax_txt = ax["text"].as_str().unwrap_or("");
        assert!(ax_txt.contains("Clear Action"));
        if let Some(ax_line) = ax_txt.lines().find(|l| l.contains("button \"Clear Action\""))
            && let Some(start) = ax_line.find("[ax")
            && let Some(end) = ax_line[start..].find(']')
        {
            let ax_ref = &ax_line[start + 1..start + end];
            let ax_clk = mgr
                .click_smart(json!({"ref": ax_ref}), "left", 1, None, Some("main_ws"))
                .await
                .expect("direct axN ref click");
            assert_eq!(ax_clk["ok"], true);
            let clicks_after_ax = mgr
                .eval_js("window.__clicks", Some("main_ws"))
                .await
                .expect("clicks after ax");
            assert_eq!(clicks_after_ax, json!(2));
        }

        // 9. Phase 8: Named snapshot diff (baseline -> mutate DOM -> compare)
        let base = mgr
            .diff("baseline", "before_edit", true, 4000, Some("main_ws"))
            .await
            .expect("diff baseline");
        assert_eq!(base["ok"], true);
        let _ = mgr
            .eval_js(
                "document.getElementById('clear-btn').textContent = 'Updated Phase 8 Action'; true",
                Some("main_ws"),
            )
            .await
            .expect("mutate button");
        let cmp = mgr
            .diff("compare", "before_edit", true, 4000, Some("main_ws"))
            .await
            .expect("diff compare");
        assert_eq!(cmp["changed"], true);
        assert!(cmp["text"].as_str().unwrap_or("").contains("Updated Phase 8 Action"));

        // 10. Phase 8: Event-driven CDP Fetch route mocking
        let _ = mgr
            .route(
                "mock",
                Some("*/api/zenko-mock*"),
                200,
                Some("application/json"),
                Some(r#"{"mocked":true,"engine":"zenko"}"#),
                Some("main_ws"),
            )
            .await
            .expect("add mock route");
        let mock_resp = mgr
            .eval_js(
                "fetch('/api/zenko-mock?v=8').then(r => r.json())",
                Some("main_ws"),
            )
            .await
            .expect("fetch mocked");
        assert_eq!(mock_resp["mocked"], true);
        assert_eq!(mock_resp["engine"], "zenko");
        let cleared_routes = mgr
            .route("clear", None, 0, None, None, Some("main_ws"))
            .await
            .expect("clear routes");
        assert_eq!(cleared_routes["cleared"], 1);

        // 11. Phase 8: Portable session state save -> clear -> load roundtrip
        let _ = mgr
            .eval_js(
                "localStorage.setItem('zenko_k', 'persisted_v8'); document.cookie='pref=vermilion; path=/'; true",
                Some("main_ws"),
            )
            .await
            .expect("seed state");
        let saved_st = mgr
            .state("save", Some("e2e_session"), Some("main_ws"))
            .await
            .expect("state save");
        assert_eq!(saved_st["ok"], true);
        let _ = mgr
            .eval_js("localStorage.clear(); true", Some("main_ws"))
            .await
            .expect("clear ls");
        let _ = mgr.cookies("clear", false, Some("main_ws")).await.expect("clear cookies");
        let loaded_st = mgr
            .state("load", Some("e2e_session"), Some("main_ws"))
            .await
            .expect("state load");
        assert_eq!(loaded_st["ok"], true);
        let restored_ls = mgr
            .eval_js("localStorage.getItem('zenko_k')", Some("main_ws"))
            .await
            .expect("verify ls");
        assert_eq!(restored_ls, json!("persisted_v8"));

        // 12. Phase 11: First-class device & dark-mode emulation + reset
        let emu = mgr
            .emulate(
                &BrowserEmulateSpec {
                    device: Some("mobile".into()),
                    color_scheme: Some("dark".into()),
                    timezone: Some("Europe/London".into()),
                    ..BrowserEmulateSpec::default()
                },
                Some("main_ws"),
            )
            .await
            .expect("emulate mobile");
        assert_eq!(emu["ok"], true);
        let dark_w = mgr
            .eval_js(
                "({w: window.innerWidth, dark: matchMedia('(prefers-color-scheme: dark)').matches})",
                Some("main_ws"),
            )
            .await
            .expect("verify emulation");
        assert_eq!(dark_w["w"], json!(390));
        assert_eq!(dark_w["dark"], json!(true));
        let _ = mgr
            .emulate(
                &BrowserEmulateSpec {
                    reset: true,
                    ..BrowserEmulateSpec::default()
                },
                Some("main_ws"),
            )
            .await
            .expect("reset emulate");

        // 13. Phase 11: Netzhaut page-wide layout & WCAG contrast audit
        let audit = mgr
            .call_bridge_method(
                "auditLayout",
                json!({"maxFindings": 40, "minContrastNormal": 4.5, "minContrastLarge": 3.0}),
                10,
                Some("main_ws"),
            )
            .await
            .expect("audit layout");
        assert_eq!(audit["ok"], true);
        assert!(
            audit["counts"]["low_contrast"].as_u64().unwrap_or(0) >= 1,
            "expected low contrast finding, got {audit}"
        );

        // 14. Phase 11: Pure-Rust visual PNG pixel-diff (baseline -> mutate -> compare)
        let (vbase, _) = mgr
            .visual_diff("baseline", "p11_vis", false, 12, Some("main_ws"))
            .await
            .expect("visual baseline");
        assert_eq!(vbase["ok"], true);
        let _ = mgr
            .eval_js(
                "document.body.style.background = '#141417'; true",
                Some("main_ws"),
            )
            .await
            .expect("mutate bg");
        let (vcmp, diff_png) = mgr
            .visual_diff("compare", "p11_vis", false, 12, Some("main_ws"))
            .await
            .expect("visual compare");
        assert!(
            vcmp["report"]["changed_pixels"].as_u64().unwrap_or(0) > 100,
            "expected changed pixels, got {vcmp}"
        );
        assert!(diff_png.as_ref().is_some_and(|b| b.len() > 64));

        // 15. Phase 11: Nested iframe list -> select -> interact -> main
        let flist = mgr
            .frames("list", None, Some("main_ws"))
            .await
            .expect("list frames");
        assert!(flist["count"].as_u64().unwrap_or(0) >= 2, "got {flist}");
        let fsel = mgr
            .frames("select", Some("child_frame"), Some("main_ws"))
            .await
            .expect("select child frame");
        assert_eq!(fsel["frame"]["name"], "child_frame");
        let inner_txt = mgr
            .eval_js(
                "document.getElementById('inner-btn').textContent",
                Some("main_ws"),
            )
            .await
            .expect("inner frame js");
        assert_eq!(inner_txt, json!("Inside Frame"));
        let _ = mgr
            .frames("main", None, Some("main_ws"))
            .await
            .expect("back to main frame");

        // 16. Phase 11: HAR 1.2 network export
        let _ = mgr
            .eval_js("fetch('/file?har=1').then(r => r.text())", Some("main_ws"))
            .await
            .expect("fetch for har");
        let (har, har_count, _) = mgr
            .export_network_har("", 60, false, Some("main_ws"))
            .await
            .expect("export har");
        assert_eq!(har["log"]["version"], "1.2");
        assert!(har_count >= 1);

        // 17. Phase 13: MoveCursor + PageAgent Observe/Act + Screenshot visual summary
        let mv = mgr
            .move_cursor(json!({}), Some((120.0, 90.0)), Some("main_ws"))
            .await
            .expect("move cursor");
        assert_eq!(mv["ok"], true);
        let obs = mgr
            .page_agent("observe", json!({"viewportOnly": false}), Some("main_ws"))
            .await
            .expect("page agent observe");
        assert_eq!(obs["ok"], true);
        assert!(
            obs["summary"]
                .as_str()
                .unwrap_or("")
                .contains("PageAgent Observe:"),
            "expected PageAgent summary, got {obs}"
        );
        let (shot_png, _, _, shot_summary) = mgr
            .screenshot(false, false, Some("main_ws"))
            .await
            .expect("screenshot with summary");
        assert!(shot_png.len() > 200);
        assert!(
            shot_summary
                .as_deref()
                .unwrap_or("")
                .contains("PageAgent Observe:")
        );

        // 18. Clean close -> 0 MB RAM
        let closed = mgr.close().await.expect("close");
        assert!(closed);
        let st = mgr.status().await;
        assert!(!st.running);

        server_task.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    #[ignore = "launches real headless zenko-webkit under Xvfb against localhost test server"]
    async fn live_phase13_webkit_e2e_verifies_click_cursor_page_agent_axtree_dialog_and_pdf() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let html = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Zenko WebKit Parity</title></head>
<body style="margin:0;background:#0a0a0b;color:#f5f5f6;font:14px sans-serif">
  <form id="sf" onsubmit="event.preventDefault(); document.getElementById('out').textContent='SUBMITTED:' + document.getElementById('q').value;">
    <input id="q" role="combobox" aria-label="Search" placeholder="Search" />
    <button id="go" type="submit" aria-label="Search">Search</button>
  </form>
  <button id="dlg" onclick="window.__dlg = confirm('Proceed WebKit?');">Open Confirm</button>
  <div id="out">IDLE</div>
</body></html>"#;

        let server_task = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let body = html.as_bytes().to_vec();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = sock.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });

        let tmp = std::env::temp_dir().join(format!("zenko_wk_p13_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let cfg = Arc::new(RwLock::new(BrowserConfig {
            backend: "webkit".into(),
            default_mode: "headless".into(),
            allow_localhost: true,
            ..BrowserConfig::default()
        }));
        let vault = Arc::new(SecretVault::open(tmp.join("vault.enc"), tmp.join("vault.key")));
        let mgr = BrowserManager::new_with_hub(tmp.clone(), tmp.clone(), cfg, vault);

        let url = format!("http://127.0.0.1:{port}/");
        let (final_url, title, _) = mgr.navigate(&url, false, None, false).await.expect("nav");
        assert!(final_url.contains(&format!("127.0.0.1:{port}")));
        assert_eq!(title, "Zenko WebKit Parity");

        // 1. Page-Agent Observe + MoveCursor
        let obs = mgr
            .page_agent("observe", json!({"viewportOnly": false}), None)
            .await
            .expect("observe");
        assert_eq!(obs["ok"], true);
        let mv = mgr
            .move_cursor(json!({"selector": "#q"}), None, None)
            .await
            .expect("move_cursor");
        assert_eq!(mv["ok"], true);

        // 2. FillForm + press_key(Enter, ref=...) fixes session 01M8PG5VVKDKETMC232GANR06Y Bug A!
        let _ = mgr
            .call_bridge_method(
                "fillForm",
                json!({"fields": [{"selector": "#q", "value": "dance monkey"}]}),
                10,
                None,
            )
            .await
            .expect("fillForm");
        let _ = mgr
            .press_key("Enter", 0, Some(json!({"selector": "#q"})), None)
            .await
            .expect("press Enter");
        let out_txt = mgr
            .eval_js("document.getElementById('out').textContent", None)
            .await
            .expect("read out");
        assert_eq!(out_txt, json!("SUBMITTED:dance monkey"));

        // 3. AXTree + direct [axN] click on WebKit!
        let ax = mgr
            .snapshot_axtree("Search", "", 4000, false, None)
            .await
            .expect("axtree");
        let ax_text = ax["text"].as_str().unwrap_or("");
        assert!(ax_text.contains("[ax"), "expected [axN] on WebKit, got {ax_text}");

        // 4. In-memory Cairo PDF export + PNG screenshot with Page-Agent summary!
        let (png, _, _, summary) = mgr.screenshot(false, false, None).await.expect("screenshot");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(summary.as_deref().unwrap_or("").contains("PageAgent Observe:"));
        let (pdf, _, _) = mgr.export_pdf(None).await.expect("export_pdf");
        assert!(pdf.starts_with(b"%PDF-"), "expected valid PDF header from WebKit");
        // Verify export_pdf stayed on webkit2gtk and did not switch away to CDP.
        let st_after_pdf = mgr.status().await;
        assert_eq!(st_after_pdf.backend, ZBROWSER_BACKEND_ID_WEBKIT);

        let closed = mgr.close().await.expect("close");
        assert!(closed);
        server_task.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    #[ignore = "launches real zenko-webkit under Xvfb with strict TrustedHTML CSP and GTK3 GUI HeaderBar click precision"]
    async fn live_phase14_webkit_trusted_html_and_gui_headerbar_click_precision_e2e() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        if !is_webkit_ready(BrowserDisplayMode::Headless) {
            eprintln!("skipping live_phase14_webkit_e2e: zenko-webkit or Xvfb not available");
            return;
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        // Serve page with strict YouTube-style Trusted Types CSP (`require-trusted-types-for 'script'`)
        // AND two vertically stacked buttons 42px apart to detect any GTK3 HeaderBar/CSD click offset!
        let html = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>TrustedHTML + Click Precision</title></head>
<body style="margin:0;padding:16px;background:#0a0a0b;color:#f5f5f6;font:14px sans-serif">
  <form id="sf" onsubmit="event.preventDefault(); document.getElementById('out').textContent='SEARCH:' + document.getElementById('q').value;">
    <input id="q" role="combobox" aria-label="Search" placeholder="Search" style="width:260px;height:32px" />
  </form>
  <div style="margin-top:24px;display:flex;flex-direction:column;gap:8px;width:240px">
    <button id="btn-top" type="button" style="height:36px" onclick="document.getElementById('hit').textContent='TOP:' + event.isTrusted;">Top Button</button>
    <button id="btn-bottom" type="button" style="height:36px" onclick="document.getElementById('hit').textContent='BOTTOM:' + event.isTrusted;">Bottom Button</button>
  </div>
  <div id="out">IDLE</div>
  <div id="hit">NONE</div>
</body></html>"#;

        let server_task = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let body = html.as_bytes().to_vec();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = sock.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: require-trusted-types-for 'script'\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });

        // Spawn a private Xvfb display and launch `zenko-webkit` in real GUI mode (`--mode gui`)
        // so `attach_minimal_chrome` (GtkHeaderBar + CSD) is actually realized and tested!
        let xvfb_bin = crate::discovery::discover_xvfb_binary().expect("xvfb");
        let mut xvfb = tokio::process::Command::new(&xvfb_bin)
            .args(["-displayfd", "1", "-screen", "0", "1280x840x24", "-nolisten", "tcp", "-noreset"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("spawn xvfb");
        use tokio::io::AsyncBufReadExt;
        let mut disp_lines = tokio::io::BufReader::new(xvfb.stdout.take().expect("stdout")).lines();
        let disp_num = disp_lines.next_line().await.expect("line").expect("num").trim().to_string();
        let disp = format!(":{disp_num}");

        // SAFETY: isolated single-threaded test setting DISPLAY for our child GUI webkit process.
        let prev_display = std::env::var_os("DISPLAY");
        let prev_wayland = std::env::var_os("WAYLAND_DISPLAY");
        let prev_gdk = std::env::var_os("GDK_BACKEND");
        unsafe {
            std::env::set_var("DISPLAY", &disp);
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::set_var("GDK_BACKEND", "x11");
        }

        let tmp = std::env::temp_dir().join(format!("zenko_wk_p14_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let mut bcfg = BrowserConfig {
            backend: "webkit".into(),
            default_mode: "gui".into(),
            allow_localhost: true,
            ..BrowserConfig::default()
        };
        bcfg.overlay.beam_style = "aura".into();
        bcfg.overlay.cursor_style = "bibata_modern_ice".into();
        let cfg = Arc::new(RwLock::new(bcfg));
        let vault = Arc::new(SecretVault::open(tmp.join("vault.enc"), tmp.join("vault.key")));
        let mgr = BrowserManager::new_with_hub(tmp.clone(), tmp.clone(), cfg.clone(), vault);

        let url = format!("http://127.0.0.1:{port}/");
        let _ = mgr
            .open(
                Some(BrowserDisplayMode::Gui),
                Some(BrowserBackendKind::Webkit),
                None,
                None,
                None,
                Some(&url),
            )
            .await
            .expect("open gui webkit");

        // 1. Verify overlay (authentic Libraries.dev 3-layer aura + Bibata Cursor + Floating Menu)
        //    mounted cleanly under TrustedHTML CSP AND applied customized `aura` + `bibata_modern_ice` immediately on `open()`!
        let overlay_check = mgr
            .eval_js(
                "(() => { const h = document.getElementById('__zbrowser_overlay_host'); const sr = h && h.shadowRoot; const css = sr && sr.querySelector('style') ? sr.querySelector('style').textContent : ''; const ov = window.__zbrowser && window.__zbrowser.configureOverlay ? window.__zbrowser.configureOverlay({}).overlay : {}; return { svg: Boolean(sr && sr.querySelector('.zb-cursor-svg svg')), hasBloom: Boolean(sr && sr.querySelector('.zb-beam-bloom')), hasBoxSizing: css.includes('box-sizing:border-box'), hasAura: css.includes('box-shadow:inset 0 0') && css.includes('zb-breathe'), beamStyle: ov.beam_style, cursorStyle: ov.cursor_style }; })()",
                None,
            )
            .await
            .expect("check overlay");
        assert_eq!(overlay_check["svg"], json!(true), "Bibata SVG must mount under strict TrustedHTML CSP: {overlay_check}");
        assert_eq!(overlay_check["hasBloom"], json!(true), "Libraries.dev bloom layer must mount: {overlay_check}");
        assert_eq!(overlay_check["hasBoxSizing"], json!(true), "overlay CSS must use border-box: {overlay_check}");
        assert_eq!(overlay_check["hasAura"], json!(true), "authentic Libraries.dev organic aura must apply on open(): {overlay_check}");
        assert_eq!(overlay_check["beamStyle"], json!("aura"));
        assert_eq!(overlay_check["cursorStyle"], json!("bibata_modern_ice"));

        // 1b. Verify live customization switch to `corners` updates the Shadow DOM CSS immediately!
        if let Ok(mut w) = cfg.write() {
            w.overlay.beam_style = "corners".into();
        }
        mgr.sync_overlay().await;
        let corners_check = mgr
            .eval_js(
                "(() => { const h = document.getElementById('__zbrowser_overlay_host'); const css = h && h.shadowRoot && h.shadowRoot.querySelector('style') ? h.shadowRoot.querySelector('style').textContent : ''; const ov = window.__zbrowser.configureOverlay({}).overlay; return { hasCorners: css.includes('left top/42px 3.5px'), beamStyle: ov.beam_style }; })()",
                None,
            )
            .await
            .expect("check corners");
        assert_eq!(corners_check["hasCorners"], json!(true), "live switch to corners must update Shadow DOM CSS: {corners_check}");
        assert_eq!(corners_check["beamStyle"], json!("corners"));

        // 2. Verify fill_form + type + Enter NEVER throw TrustedHTML!
        let fill = mgr
            .call_bridge_method(
                "fillForm",
                json!({"fields": [{"selector": "#q", "value": "dance monkey"}]}),
                10,
                None,
            )
            .await
            .expect("fillForm under TrustedHTML");
        assert_eq!(fill["ok"], true);
        let _ = mgr
            .press_key("Enter", 0, Some(json!({"selector": "#q"})), None)
            .await
            .expect("press Enter");
        let out_txt = mgr
            .eval_js("document.getElementById('out').textContent", None)
            .await
            .expect("read out");
        assert_eq!(out_txt, json!("SEARCH:dance monkey"));

        // 3. Verify GUI click with GTK3 HeaderBar hits #btn-bottom (EXACT pixel, NOT #btn-top 44px above!)
        let click_res = mgr
            .click_smart(json!({"selector": "#btn-bottom"}), "left", 1, None, None)
            .await
            .expect("click #btn-bottom");
        assert_eq!(click_res["ok"], true);
        let hit_txt = mgr
            .eval_js("document.getElementById('hit').textContent", None)
            .await
            .expect("read hit");
        assert_eq!(
            hit_txt,
            json!("BOTTOM:true"),
            "GUI click with GTK3 HeaderBar must hit exact #btn-bottom with isTrusted=true, got {hit_txt}"
        );

        let _ = mgr.close().await;
        let _ = xvfb.kill().await;
        server_task.abort();
        unsafe {
            match prev_display {
                Some(v) => std::env::set_var("DISPLAY", v),
                None => std::env::remove_var("DISPLAY"),
            }
            match prev_wayland {
                Some(v) => std::env::set_var("WAYLAND_DISPLAY", v),
                None => std::env::remove_var("WAYLAND_DISPLAY"),
            }
            match prev_gdk {
                Some(v) => std::env::set_var("GDK_BACKEND", v),
                None => std::env::remove_var("GDK_BACKEND"),
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn browser_ssrf_blocks_schemes_and_metadata_while_allowing_localhost_when_configured() {
        assert!(parse_nav_url("file:///etc/passwd").is_err());
        assert!(parse_nav_url("chrome://settings").is_err());
        assert!(parse_nav_url("javascript:alert(1)").is_err());
        assert!(parse_nav_url("https://example.com/app").is_ok());

        let rt = tokio::runtime::Runtime::new().expect("rt");
        let cfg_default = BrowserConfig::default();
        assert!(rt.block_on(validate_browser_url("http://169.254.169.254/latest/meta-data", &cfg_default)).is_err());
        assert!(rt.block_on(validate_browser_url("http://metadata.google.internal/", &cfg_default)).is_err());
        assert!(rt.block_on(validate_browser_url("http://10.0.0.5/admin", &cfg_default)).is_err());
        assert!(rt.block_on(validate_browser_url("http://127.0.0.1:7878/", &cfg_default)).is_ok());

        let mut cfg_strict = BrowserConfig::default();
        cfg_strict.allow_localhost = false;
        assert!(rt.block_on(validate_browser_url("http://127.0.0.1:7878/", &cfg_strict)).is_err());
    }

    #[test]
    fn sensitive_action_detector_and_profile_sanitizer_work_deterministically() {
        assert!(BrowserManager::looks_sensitive_action("Complete Purchase ($99)"));
        assert!(BrowserManager::looks_sensitive_action("Permanently Delete Account"));
        assert!(!BrowserManager::looks_sensitive_action("Search Quotes"));
        assert_eq!(
            BrowserManager::sanitize_profile_name(Some("../evil/../../work_1"), "default"),
            "evilwork_1"
        );
        assert_eq!(
            BrowserManager::sanitize_profile_name(Some("   "), "default"),
            "default"
        );
    }

    #[test]
    fn browser_priority_order_defaults_to_zenko_firefox_user_choice_chrome_and_extracts_ax_refs() {
        let cfg = BrowserConfig::default();
        let order = resolve_priority_order(&cfg);
        assert_eq!(order[0], BrowserBackendKind::Webkit);
        assert_eq!(order[1], BrowserBackendKind::Firefox);
        assert_eq!(order[2], BrowserBackendKind::Helium);
        assert_eq!(order[3], BrowserBackendKind::Safari);
        assert_eq!(*order.last().expect("last"), BrowserBackendKind::Cdp);
        assert!(!cfg.mute_audio_in_gui);

        assert_eq!(extract_ax_ref(&json!({"ref": "ax14"})).as_deref(), Some("ax14"));
        assert_eq!(extract_ax_ref(&json!({"ref": "@ax7"})).as_deref(), Some("ax7"));
        assert_eq!(extract_ax_ref(&json!({"ref": "@e12"})), None);
    }

    #[test]
    fn normalize_eval_js_wraps_statement_blocks_and_preserves_expressions() {
        assert_eq!(normalize_eval_js_expression("document.title"), "document.title");
        assert_eq!(
            normalize_eval_js_expression("(() => { const x = 1; return x; })()"),
            "(() => { const x = 1; return x; })()"
        );
        let wrapped = normalize_eval_js_expression("const v = document.querySelector('video'); return !!v;");
        assert!(wrapped.starts_with("(async () => {"));
        assert!(wrapped.ends_with("})()"));
        assert_eq!(normalize_eval_js_expression("   "), "null");
    }

    #[test]
    fn candidate_pool_demotes_backends_within_failure_cooldown_and_restores_after_expiry() {
        let cfg = BrowserConfig::default();
        let now = Instant::now();
        let mut failures = HashMap::new();
        let baseline = resolve_candidate_backends(
            BrowserBackendKind::Auto,
            BrowserDisplayMode::Headless,
            &cfg,
            &failures,
            now,
        );
        assert!(!baseline.is_empty());
        if baseline.len() >= 2 {
            let first = baseline[0];
            failures.insert((first, BrowserDisplayMode::Headless), now);
            let demoted = resolve_candidate_backends(
                BrowserBackendKind::Auto,
                BrowserDisplayMode::Headless,
                &cfg,
                &failures,
                now + Duration::from_secs(5),
            );
            assert_eq!(demoted.last().copied(), Some(first));
            assert_ne!(demoted[0], first);

            let recovered = resolve_candidate_backends(
                BrowserBackendKind::Auto,
                BrowserDisplayMode::Headless,
                &cfg,
                &failures,
                now + Duration::from_secs(ZBROWSER_BACKEND_FAILURE_COOLDOWN_SECS + 1),
            );
            assert_eq!(recovered[0], first);
        }
    }

    #[test]
    fn upload_mime_lookup_and_declarative_tables_are_sorted_and_accurate() {
        use std::path::Path;
        use zenko_core::{ZBROWSER_TRACKER_DOMAINS, ZBROWSER_UPLOAD_MIME_TYPES};

        assert!(
            ZBROWSER_UPLOAD_MIME_TYPES
                .windows(2)
                .all(|w| w[0].0 < w[1].0),
            "ZBROWSER_UPLOAD_MIME_TYPES must remain strictly sorted for binary_search"
        );
        assert!(
            ZBROWSER_TRACKER_DOMAINS
                .windows(2)
                .all(|w| w[0] < w[1]),
            "ZBROWSER_TRACKER_DOMAINS must remain strictly sorted"
        );
        assert_eq!(crate::webkit::infer_upload_mime(Path::new("report.pdf")), "application/pdf");
        assert_eq!(crate::webkit::infer_upload_mime(Path::new("photo.PNG")), "image/png");
        assert_eq!(crate::webkit::infer_upload_mime(Path::new("data.json")), "application/json");
        assert_eq!(
            crate::webkit::infer_upload_mime(Path::new("archive.unknownext")),
            "application/octet-stream"
        );
        assert!(is_dead_channel_error(&ZenkoError::Tool(
            "zenko-webkit sidecar disconnected (stderr: broken)".into()
        )));
        assert!(!is_dead_channel_error(&ZenkoError::Tool(
            "Element not found".into()
        )));
    }

    #[test]
    fn cookie_header_bridge_matches_domain_path_secure_and_preserves_httponly() {
        let (host, path, is_https) =
            parse_cookie_match_url("https://docs.example.com:8443/app/v2?tab=1").expect("url");
        assert_eq!(host, "docs.example.com");
        assert_eq!(path, "/app/v2");
        assert!(is_https);

        let cookies = vec![
            json!({"name": "sid", "value": "secret123", "domain": ".example.com", "path": "/app", "secure": true, "httpOnly": true}),
            json!({"name": "other", "value": "nope", "domain": "evil.com", "path": "/", "secure": false}),
            json!({"name": "wrongpath", "value": "nope", "domain": "docs.example.com", "path": "/admin", "secure": false}),
            json!({"name": "pref", "value": "dark", "domain": "docs.example.com", "path": "/", "secure": false}),
        ];
        let hdr = format_cookie_header_for_target(&cookies, &host, &path, is_https).expect("hdr");
        assert_eq!(hdr, "sid=secret123; pref=dark");

        // On plain HTTP, Secure cookies must be withheld!
        let http_hdr = format_cookie_header_for_target(&cookies, &host, &path, false).expect("http");
        assert_eq!(http_hdr, "pref=dark");
    }

    #[test]
    fn nav_timeout_classifier_and_gui_vs_headless_engine_profiles_are_consistent() {
        assert!(is_recoverable_nav_timeout(&ZenkoError::Tool(
            "zenko-webkit RPC `navigate` timed out after 35s".into()
        )));
        assert!(is_recoverable_nav_timeout(&ZenkoError::Tool(
            "CDP `Page.navigate` timed out after 30s".into()
        )));
        assert!(is_recoverable_nav_timeout(&ZenkoError::Tool(
            "WebDriver BiDi `browsingContext.navigate` timed out after 30s".into()
        )));
        assert!(!is_recoverable_nav_timeout(&ZenkoError::Tool(
            "Element not found".into()
        )));
        assert_eq!(BrowserBackendKind::parse("zenko"), Some(BrowserBackendKind::Webkit));
        assert_eq!(BrowserBackendKind::parse("firefox"), Some(BrowserBackendKind::Firefox));
        assert_eq!(BrowserBackendKind::parse("chrome"), Some(BrowserBackendKind::Cdp));
        assert!(zenko_core::ZBROWSER_CHROMIUM_GUI_HEAP_FLAGS
            .iter()
            .any(|f| f.contains("max-old-space-size=768")));
        assert!(zenko_core::ZBROWSER_FIREFOX_GUI_PREFS
            .iter()
            .any(|&(k, v)| k == "dom.ipc.processCount" && v == "4"));
    }

    #[tokio::test]
    async fn inspector_and_takeover_are_non_spawning_when_browser_is_hibernated() {
        let tmp = std::env::temp_dir().join(format!("zenko_insp_idle_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let cfg = Arc::new(RwLock::new(BrowserConfig::default()));
        let vault = Arc::new(SecretVault::open(tmp.join("vault.enc"), tmp.join("vault.key")));
        let mgr = BrowserManager::new_with_hub(tmp.clone(), tmp.clone(), cfg, vault);

        let snap = mgr.inspector_snapshot(0).await;
        assert_eq!(snap["ok"], json!(true));
        assert_eq!(snap["running"], json!(false));
        assert_eq!(snap["paused_by_human"], json!(false));
        assert_eq!(snap["network"]["entries"], json!([]));
        assert_eq!(snap["console"]["entries"], json!([]));

        let shot = mgr.live_preview_screenshot().await.expect("shot");
        assert!(shot.is_none(), "preview must not launch hibernated browser");

        let takeover = mgr.set_human_takeover(true).await.expect("takeover");
        assert_eq!(takeover["running"], json!(false));

        assert!(mgr.switch_tab_if_running("0").await.expect("switch").is_none());
        assert!(mgr.close_tab_if_running(Some("0")).await.expect("close").is_none());
        assert!(!mgr.status().await.running);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
