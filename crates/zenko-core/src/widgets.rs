//! Pure-Rust declarative Right Sidebar Widgets & Generative AI Widgets engine (`ZWidgets`).
//!
//! Stores user & AI-created widget manifests atomically under `<data_dir>/widgets/registry.json`,
//! exposes a declarative static catalog (Weather, Stocks, Focus Clock, Music Player, System Pulse,
//! Quick Notes), supports sandboxed generative HTML/SVG/JS widgets and declarative KPI/chart specs,
//! and provides deterministic zero-regex `{{secret:KEY}}` resolution isolated inside Zenko's
//! encrypted `SecretVault` under the `widget_secret.` namespace.

use crate::constants::{
    WIDGET_DEFAULT_REFRESH_SECS, WIDGET_MAX_HTML_BYTES, WIDGET_MAX_INSTALLED,
    WIDGET_MAX_REFRESH_SECS, WIDGET_MIN_REFRESH_SECS, WIDGET_SECRET_PLACEHOLDER_CLOSE,
    WIDGET_SECRET_PLACEHOLDER_OPEN, WIDGET_SECRET_VAULT_PREFIX, WIDGETS_DIR_NAME,
    WIDGETS_REGISTRY_FILE,
};
use crate::error::{Result, ZenkoError};
use crate::vault::write_owner_only_atomic;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Semantic widget family used for declarative icon & renderer dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Weather,
    Stocks,
    FocusClock,
    MusicPlayer,
    SystemPulse,
    QuickNotes,
    #[default]
    Generative,
    Custom,
}

/// Visual rendering engine for a widget card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WidgetRenderer {
    /// Native animated React renderer mapped cleanly by `WidgetKind`.
    Builtin,
    /// Declarative JSON layout spec (`metrics`, `sparkline`, `bars`, `rows`, `actions`, `badge`).
    #[default]
    Declarative,
    /// Sandboxed interactive HTML/CSS/SVG/JS widget (`<iframe sandbox="allow-scripts">`)
    /// that automatically receives Zenko's live 60/30/10 CSS variables & fetched JSON data.
    SandboxHtml,
}

/// Compactness footprint inside the Right Widget Sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WidgetSize {
    Compact,
    #[default]
    Standard,
    Expanded,
}

/// Provenance of an installed widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WidgetCreatedBy {
    Catalog,
    Agent,
    #[default]
    User,
}

/// Declarative live data provider executed by the Rust backend on refresh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WidgetDataSource {
    /// Handled directly by Zenko's built-in Rust provider matching `WidgetKind`.
    Builtin,
    /// Pure client/stateful widget with no external refresh needed.
    #[default]
    Static,
    /// Authenticated HTTP JSON fetch supporting deterministic `{{secret:KEY}}` placeholders
    /// in URL, headers, and body (resolved server-side from `SecretVault` — never sent to client).
    HttpJson {
        url: String,
        #[serde(default = "default_http_method")]
        method: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        body: Option<String>,
        /// Optional dot-separated path into the returned JSON object (e.g. `data.rates`).
        #[serde(default)]
        json_path: Option<String>,
    },
    /// Safe direct binary execution (no shell interpolation) for local OS integrations
    /// such as `playerctl`, `uptime`, `sensors`, or `git`.
    LocalCommand {
        program: String,
        #[serde(default)]
        args: Vec<String>,
    },
}

fn default_http_method() -> String {
    "GET".into()
}

/// Secret / API key required by a widget, stored encrypted in Zenko's `SecretVault`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSecretRequirement {
    /// Logical key identifier referenced via `{{secret:<key>}}` (e.g. `alphavantage_api_key`).
    pub key: String,
    /// Human-readable label displayed in the inline encrypted Vault setup prompt.
    pub label: String,
    /// Short explanation of why the widget needs this credential.
    #[serde(default)]
    pub description: String,
    /// Optional documentation or key signup URL.
    #[serde(default)]
    pub docs_url: Option<String>,
}

/// Persisted manifest for an installed Right Sidebar Widget.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetManifest {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_widget_icon")]
    pub icon: String,
    #[serde(default)]
    pub kind: WidgetKind,
    #[serde(default)]
    pub renderer: WidgetRenderer,
    #[serde(default)]
    pub size: WidgetSize,
    #[serde(default = "default_refresh_secs")]
    pub refresh_secs: u32,
    #[serde(default = "default_true_flag")]
    pub enabled: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub order: u32,
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub data_source: WidgetDataSource,
    #[serde(default)]
    pub required_secrets: Vec<WidgetSecretRequirement>,
    #[serde(default)]
    pub declarative_spec: Option<Value>,
    #[serde(default)]
    pub html_template: Option<String>,
    #[serde(default)]
    pub state: Value,
    #[serde(default)]
    pub cached_data: Option<Value>,
    #[serde(default)]
    pub last_refreshed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub created_by: WidgetCreatedBy,
    #[serde(default = "Utc::now")]
    pub created_at: DateTime<Utc>,
    #[serde(default = "Utc::now")]
    pub updated_at: DateTime<Utc>,
}

fn default_widget_icon() -> String {
    "sparkles".into()
}
fn default_refresh_secs() -> u32 {
    WIDGET_DEFAULT_REFRESH_SECS
}
fn default_true_flag() -> bool {
    true
}

/// Static declarative descriptor for every built-in catalog widget served via `/api/widgets`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct WidgetCatalogEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub refresh_secs: u32,
    pub requires_key: bool,
}

/// Declarative built-in widget catalog (zero hardcoded frontend lists).
pub const WIDGET_CATALOG: &[WidgetCatalogEntry] = &[
    WidgetCatalogEntry {
        id: "weather",
        title: "Weather",
        subtitle: "Live forecast & hourly curve",
        description: "Real-time temperature, conditions, wind, humidity, and 12-hour sparkline via keyless Open-Meteo.",
        category: "Environment",
        icon: "cloud_sun",
        kind: WidgetKind::Weather,
        size: WidgetSize::Standard,
        refresh_secs: 600,
        requires_key: false,
    },
    WidgetCatalogEntry {
        id: "stocks",
        title: "Markets",
        subtitle: "Live tickers & mini sparklines",
        description: "Track stocks, indices, and crypto symbols with live price deltas and intraday sparkline curves.",
        category: "Finance",
        icon: "trending_up",
        kind: WidgetKind::Stocks,
        size: WidgetSize::Standard,
        refresh_secs: 180,
        requires_key: false,
    },
    WidgetCatalogEntry {
        id: "focus_clock",
        title: "Focus & Clock",
        subtitle: "Live clock & Pomodoro ring",
        description: "Crisp live clock paired with an animated Pomodoro focus timer ring and session tracker.",
        category: "Productivity",
        icon: "timer",
        kind: WidgetKind::FocusClock,
        size: WidgetSize::Standard,
        refresh_secs: 0,
        requires_key: false,
    },
    WidgetCatalogEntry {
        id: "music_player",
        title: "Now Playing",
        subtitle: "Native desktop media deck",
        description: "Controls Spotify, YouTube, Firefox, or any MPRIS media player with animated equalizer bars.",
        category: "Media",
        icon: "music",
        kind: WidgetKind::MusicPlayer,
        size: WidgetSize::Standard,
        refresh_secs: 15,
        requires_key: false,
    },
    WidgetCatalogEntry {
        id: "system_pulse",
        title: "System Pulse",
        subtitle: "Zenko engine & host vitals",
        description: "Live Zenko sessions, active background tasks, host CPU load, and memory utilization meters.",
        category: "System",
        icon: "activity",
        kind: WidgetKind::SystemPulse,
        size: WidgetSize::Compact,
        refresh_secs: 30,
        requires_key: false,
    },
    WidgetCatalogEntry {
        id: "quick_notes",
        title: "Scratchpad",
        subtitle: "Persistent quick notes",
        description: "Instant local scratchpad and mini checklist saved straight into your Zenko widgets folder.",
        category: "Productivity",
        icon: "sticky_note",
        kind: WidgetKind::QuickNotes,
        size: WidgetSize::Standard,
        refresh_secs: 0,
        requires_key: false,
    },
];

/// Starter widget IDs seeded automatically when a user opens the Right Widget Sidebar for the first time.
pub const DEFAULT_STARTER_WIDGET_IDS: &[&str] = &["weather", "focus_clock", "system_pulse"];

/// Look up a built-in catalog widget descriptor by ID.
pub fn find_widget_catalog_entry(id: &str) -> Option<&'static WidgetCatalogEntry> {
    WIDGET_CATALOG.iter().find(|entry| entry.id == id)
}

/// Default per-kind configuration payload for built-in catalog widgets.
pub fn default_config_for_kind(kind: WidgetKind) -> Value {
    match kind {
        WidgetKind::Weather => json!({
            "city": "San Francisco",
            "units": "celsius"
        }),
        WidgetKind::Stocks => json!({
            "symbols": ["NVDA", "AAPL", "BTC-USD"]
        }),
        WidgetKind::FocusClock => json!({
            "focus_minutes": 25,
            "break_minutes": 5,
            "hour_24": false
        }),
        WidgetKind::MusicPlayer => json!({
            "player": "auto"
        }),
        WidgetKind::SystemPulse => json!({
            "show_host_vitals": true
        }),
        WidgetKind::QuickNotes => json!({
            "placeholder": "Capture a thought, command, or checklist item..."
        }),
        WidgetKind::Generative | WidgetKind::Custom => json!({}),
    }
}

/// Instantiate a `WidgetManifest` from a built-in catalog descriptor with optional config overrides.
pub fn build_catalog_widget(
    entry: &WidgetCatalogEntry,
    order: u32,
    config_override: Option<Value>,
) -> WidgetManifest {
    let mut cfg = default_config_for_kind(entry.kind);
    if let (Some(dst), Some(Value::Object(src))) = (cfg.as_object_mut(), config_override) {
        for (k, v) in src {
            dst.insert(k, v);
        }
    }
    let now = Utc::now();
    WidgetManifest {
        id: entry.id.to_string(),
        title: entry.title.to_string(),
        subtitle: entry.subtitle.to_string(),
        icon: entry.icon.to_string(),
        kind: entry.kind,
        renderer: WidgetRenderer::Builtin,
        size: entry.size,
        refresh_secs: entry.refresh_secs,
        enabled: true,
        pinned: false,
        order,
        config: cfg,
        data_source: match entry.kind {
            WidgetKind::FocusClock | WidgetKind::QuickNotes => WidgetDataSource::Static,
            _ => WidgetDataSource::Builtin,
        },
        required_secrets: Vec::new(),
        declarative_spec: None,
        html_template: None,
        state: match entry.kind {
            WidgetKind::QuickNotes => json!({ "text": "", "items": [] }),
            _ => json!({}),
        },
        cached_data: None,
        last_refreshed_at: None,
        last_error: None,
        created_by: WidgetCreatedBy::Catalog,
        created_at: now,
        updated_at: now,
    }
}

/// Validate a widget identifier: 1..=64 ASCII lowercase alphanumeric, `_`, or `-`, starting with alnum.
pub fn validate_widget_id(raw: &str) -> Result<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    let bytes = normalized.as_bytes();
    let valid_len = !bytes.is_empty() && bytes.len() <= 64;
    let valid_start = bytes.first().is_some_and(u8::is_ascii_alphanumeric);
    let valid_chars = bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-');
    match valid_len && valid_start && valid_chars {
        true => Ok(normalized),
        false => Err(ZenkoError::Config(format!(
            "invalid widget id `{raw}`: use 1-64 lowercase letters, digits, `_` or `-`"
        ))),
    }
}

/// Validate a logical widget secret key name and map it into the isolated `widget_secret.` namespace.
pub fn normalize_widget_secret_key(raw: &str) -> Result<String> {
    let stripped = raw
        .trim()
        .strip_prefix(WIDGET_SECRET_VAULT_PREFIX)
        .unwrap_or(raw.trim());
    let normalized = stripped.to_ascii_lowercase();
    let bytes = normalized.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= 64
        && bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-');
    match valid {
        true => Ok(normalized),
        false => Err(ZenkoError::Config(format!(
            "invalid widget secret key `{raw}`: start with a letter and use lowercase alphanumerics, `_`, or `-`"
        ))),
    }
}

/// Return the isolated encrypted `SecretVault` storage key for a widget secret.
pub fn widget_vault_storage_key(logical_key: &str) -> Result<String> {
    let clean = normalize_widget_secret_key(logical_key)?;
    Ok(format!("{WIDGET_SECRET_VAULT_PREFIX}{clean}"))
}

/// Deterministic zero-regex byte-scanner resolving `{{secret:KEY}}` placeholders.
/// Returns `(resolved_string, missing_logical_keys)`.
pub fn resolve_secret_placeholders<F>(input: &str, mut lookup: F) -> (String, Vec<String>)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut out = String::with_capacity(input.len());
    let mut missing = Vec::new();
    let mut rest = input;

    while let Some(open_idx) = rest.find(WIDGET_SECRET_PLACEHOLDER_OPEN) {
        out.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx + WIDGET_SECRET_PLACEHOLDER_OPEN.len()..];
        let Some(close_idx) = after_open.find(WIDGET_SECRET_PLACEHOLDER_CLOSE) else {
            out.push_str(&rest[open_idx..]);
            rest = "";
            break;
        };
        let raw_key = after_open[..close_idx].trim();
        match normalize_widget_secret_key(raw_key) {
            Ok(key) => match lookup(&key) {
                Some(secret_val) if !secret_val.is_empty() => out.push_str(&secret_val),
                _ => {
                    if !missing.contains(&key) {
                        missing.push(key);
                    }
                }
            },
            Err(_) => {
                out.push_str(&rest[open_idx..open_idx + WIDGET_SECRET_PLACEHOLDER_OPEN.len() + close_idx + WIDGET_SECRET_PLACEHOLDER_CLOSE.len()]);
            }
        }
        rest = &after_open[close_idx + WIDGET_SECRET_PLACEHOLDER_CLOSE.len()..];
    }
    out.push_str(rest);
    (out, missing)
}

/// Traverse a dot-separated JSON path (`a.b.0.c`) deterministically without regex.
pub fn extract_json_path<'a>(root: &'a Value, path: &str) -> &'a Value {
    let mut cur = root;
    for segment in path.split('.').map(str::trim).filter(|s| !s.is_empty()) {
        cur = match cur {
            Value::Object(map) => match map.get(segment) {
                Some(v) => v,
                None => return root,
            },
            Value::Array(arr) => match segment.parse::<usize>().ok().and_then(|i| arr.get(i)) {
                Some(v) => v,
                None => return root,
            },
            _ => return root,
        };
    }
    cur
}

/// Validate and normalize a `WidgetManifest` before persisting.
pub fn validate_widget_manifest(manifest: &mut WidgetManifest) -> Result<()> {
    manifest.id = validate_widget_id(&manifest.id)?;
    manifest.title = manifest.title.trim().to_string();
    if manifest.title.is_empty() {
        return Err(ZenkoError::Config("widget title cannot be empty".into()));
    }
    if manifest.title.chars().count() > 64 {
        manifest.title = manifest.title.chars().take(64).collect();
    }
    if manifest.subtitle.chars().count() > 120 {
        manifest.subtitle = manifest.subtitle.chars().take(120).collect();
    }
    if manifest.refresh_secs > 0 {
        manifest.refresh_secs = manifest
            .refresh_secs
            .clamp(WIDGET_MIN_REFRESH_SECS, WIDGET_MAX_REFRESH_SECS);
    }
    if let Some(ref html) = manifest.html_template
        && html.len() > WIDGET_MAX_HTML_BYTES
    {
        return Err(ZenkoError::Config(format!(
            "widget html_template exceeds limit ({} > {} bytes)",
            html.len(),
            WIDGET_MAX_HTML_BYTES
        )));
    }
    for req in &mut manifest.required_secrets {
        req.key = normalize_widget_secret_key(&req.key)?;
        if req.label.trim().is_empty() {
            req.label = req.key.replace('_', " ");
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct WidgetRegistryFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    widgets: Vec<WidgetManifest>,
}

/// Atomic file-backed persistence store for Right Sidebar Widgets (`<data_dir>/widgets/registry.json`).
#[derive(Debug, Clone)]
pub struct WidgetStore {
    registry_path: PathBuf,
}

impl WidgetStore {
    pub fn new(data_dir: impl AsRef<Path>) -> Self {
        Self {
            registry_path: data_dir
                .as_ref()
                .join(WIDGETS_DIR_NAME)
                .join(WIDGETS_REGISTRY_FILE),
        }
    }

    pub fn registry_path(&self) -> &Path {
        &self.registry_path
    }

    /// Load installed widgets, seeding starter widgets once on brand-new installations.
    pub fn load_or_seed(&self) -> Result<Vec<WidgetManifest>> {
        if !self.registry_path.exists() {
            let mut seeded = Vec::with_capacity(DEFAULT_STARTER_WIDGET_IDS.len());
            for (idx, id) in DEFAULT_STARTER_WIDGET_IDS.iter().enumerate() {
                if let Some(entry) = find_widget_catalog_entry(id) {
                    seeded.push(build_catalog_widget(entry, idx as u32, None));
                }
            }
            self.save(&seeded)?;
            return Ok(seeded);
        }
        let raw = std::fs::read_to_string(&self.registry_path)?;
        let parsed: WidgetRegistryFile = serde_json::from_str(&raw)?;
        let mut widgets = parsed.widgets;
        widgets.sort_by_key(|w| (!w.pinned, w.order));
        Ok(widgets)
    }

    pub fn save(&self, widgets: &[WidgetManifest]) -> Result<()> {
        if let Some(parent) = self.registry_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let payload = WidgetRegistryFile {
            version: 1,
            widgets: widgets.to_vec(),
        };
        let encoded = serde_json::to_vec_pretty(&payload)?;
        write_owner_only_atomic(&self.registry_path, &encoded)
    }

    pub fn get(&self, id: &str) -> Result<Option<WidgetManifest>> {
        let widgets = self.load_or_seed()?;
        Ok(widgets.into_iter().find(|w| w.id == id))
    }

    pub fn upsert(&self, mut manifest: WidgetManifest) -> Result<WidgetManifest> {
        validate_widget_manifest(&mut manifest)?;
        let mut widgets = self.load_or_seed()?;
        let now = Utc::now();
        manifest.updated_at = now;

        if let Some(existing) = widgets.iter_mut().find(|w| w.id == manifest.id) {
            manifest.created_at = existing.created_at;
            if manifest.cached_data.is_none() {
                manifest.cached_data = existing.cached_data.clone();
                manifest.last_refreshed_at = existing.last_refreshed_at;
            }
            *existing = manifest.clone();
        } else {
            if widgets.len() >= WIDGET_MAX_INSTALLED {
                return Err(ZenkoError::Config(format!(
                    "maximum installed widgets reached ({WIDGET_MAX_INSTALLED})"
                )));
            }
            manifest.order = widgets.iter().map(|w| w.order).max().map_or(0, |m| m + 1);
            manifest.created_at = now;
            widgets.push(manifest.clone());
        }

        widgets.sort_by_key(|w| (!w.pinned, w.order));
        self.save(&widgets)?;
        Ok(manifest)
    }

    pub fn remove(&self, id: &str) -> Result<bool> {
        let mut widgets = self.load_or_seed()?;
        let before = widgets.len();
        widgets.retain(|w| w.id != id);
        if widgets.len() == before {
            return Ok(false);
        }
        self.save(&widgets)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_store_seeds_and_roundtrips_custom_widget() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_widgets_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = WidgetStore::new(&dir);

        let initial = store.load_or_seed().expect("seed starter widgets");
        assert_eq!(initial.len(), DEFAULT_STARTER_WIDGET_IDS.len());
        assert_eq!(initial[0].id, "weather");

        let custom = WidgetManifest {
            id: "my_spotify_deck".into(),
            title: "Spotify Deck".into(),
            subtitle: "AI-created music widget".into(),
            icon: "music".into(),
            kind: WidgetKind::Generative,
            renderer: WidgetRenderer::SandboxHtml,
            size: WidgetSize::Standard,
            refresh_secs: 30,
            enabled: true,
            pinned: false,
            order: 99,
            config: json!({ "market": "US" }),
            data_source: WidgetDataSource::HttpJson {
                url: "https://api.spotify.com/v1/me/player".into(),
                method: "GET".into(),
                headers: BTreeMap::from([(
                    "Authorization".into(),
                    "Bearer {{secret:spotify_token}}".into(),
                )]),
                body: None,
                json_path: None,
            },
            required_secrets: vec![WidgetSecretRequirement {
                key: "spotify_token".into(),
                label: "Spotify Access Token".into(),
                description: "Reads active playback".into(),
                docs_url: None,
            }],
            declarative_spec: None,
            html_template: Some("<div>Now Playing</div>".into()),
            state: json!({}),
            cached_data: None,
            last_refreshed_at: None,
            last_error: None,
            created_by: WidgetCreatedBy::Agent,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let saved = store.upsert(custom).expect("upsert custom widget");
        assert_eq!(saved.id, "my_spotify_deck");
        assert!(store.get("my_spotify_deck").expect("get").is_some());
        assert!(store.remove("my_spotify_deck").expect("remove"));
        assert!(store.get("my_spotify_deck").expect("get after remove").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secret_placeholder_resolver_is_deterministic_and_isolated() {
        let (resolved, missing) = resolve_secret_placeholders(
            "Bearer {{secret:alpha_key}} & {{secret:missing_key}}",
            |k| match k {
                "alpha_key" => Some("tok_123".into()),
                _ => None,
            },
        );
        assert_eq!(resolved, "Bearer tok_123 & ");
        assert_eq!(missing, vec!["missing_key".to_string()]);
        assert_eq!(
            widget_vault_storage_key("Alpha_Key").expect("valid key"),
            "widget_secret.alpha_key"
        );
        assert!(validate_widget_id("../evil").is_err());
    }
}
