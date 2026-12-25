//! Pure-Rust live data providers, CRUD routes, interactive actions, and encrypted Vault
//! secret management for Zenko's Right Widget Sidebar (`ZWidgets`).

use super::*;
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::process::Command as TokioCommand;
use zenko_core::{
    WIDGET_CATALOG, WIDGET_CMD_TIMEOUT_SECS, WIDGET_HTTP_TIMEOUT_SECS, WIDGET_MAX_RESPONSE_BYTES,
    WIDGET_OPEN_METEO_FORECAST_URL, WIDGET_OPEN_METEO_GEOCODE_URL, WIDGET_YAHOO_CHART_BASE_URL,
    WidgetCreatedBy, WidgetDataSource, WidgetKind, WidgetManifest, WidgetRenderer,
    WidgetSecretRequirement, WidgetSize, WidgetStore, build_catalog_widget, extract_json_path,
    find_widget_catalog_entry, normalize_widget_secret_key, resolve_secret_placeholders,
    validate_widget_id, widget_vault_storage_key,
};

fn widget_store(state: &WebState) -> WidgetStore {
    WidgetStore::new(state.runtime.config().resolved_data_dir())
}

fn missing_secrets_for_widget(vault: &SecretVault, w: &WidgetManifest) -> Vec<WidgetSecretRequirement> {
    let mut missing = Vec::new();
    for req in &w.required_secrets {
        let present = widget_vault_storage_key(&req.key)
            .ok()
            .and_then(|k| vault.has(&k).ok())
            .unwrap_or(false);
        if !present {
            missing.push(req.clone());
        }
    }
    missing
}

fn enrich_widget_json(vault: &SecretVault, w: &WidgetManifest) -> Value {
    let missing = missing_secrets_for_widget(vault, w);
    let mut val = serde_json::to_value(w).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("missing_secrets".into(), json!(missing));
        obj.insert("needs_setup".into(), json!(!missing.is_empty()));
    }
    val
}

/// `GET /api/widgets` — list all installed widgets, built-in catalog, and vault setup status.
pub async fn api_list_widgets(State(state): State<WebState>) -> Response {
    let store = widget_store(&state);
    match store.load_or_seed() {
        Ok(widgets) => {
            let enriched: Vec<Value> = widgets
                .iter()
                .map(|w| enrich_widget_json(&state.runtime.vault, w))
                .collect();
            Json(json!({
                "widgets": enriched,
                "catalog": WIDGET_CATALOG,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Failed to load widgets: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UpsertWidgetRequest {
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub kind: Option<WidgetKind>,
    #[serde(default)]
    pub renderer: Option<WidgetRenderer>,
    #[serde(default)]
    pub size: Option<WidgetSize>,
    #[serde(default)]
    pub refresh_secs: Option<u32>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub config: Option<Value>,
    #[serde(default)]
    pub data_source: Option<WidgetDataSource>,
    #[serde(default)]
    pub required_secrets: Option<Vec<WidgetSecretRequirement>>,
    #[serde(default)]
    pub declarative_spec: Option<Value>,
    #[serde(default)]
    pub html_template: Option<String>,
    #[serde(default)]
    pub state: Option<Value>,
}

/// `POST /api/widgets` — install a catalog widget or create/upsert a custom generative widget.
pub async fn api_upsert_widget(
    State(state): State<WebState>,
    Json(req): Json<UpsertWidgetRequest>,
) -> Response {
    let store = widget_store(&state);
    let manifest = if let Some(ref cat_id) = req.catalog_id {
        let Some(entry) = find_widget_catalog_entry(cat_id) else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("Unknown catalog widget `{cat_id}`") })),
            )
                .into_response();
        };
        let mut built = build_catalog_widget(entry, 0, req.config);
        if let Some(custom_id) = req.id {
            built.id = custom_id;
        }
        if let Some(title) = req.title {
            built.title = title;
        }
        if let Some(subtitle) = req.subtitle {
            built.subtitle = subtitle;
        }
        if let Some(size) = req.size {
            built.size = size;
        }
        if let Some(pinned) = req.pinned {
            built.pinned = pinned;
        }
        built
    } else {
        let id = req.id.unwrap_or_else(|| format!("widget_{}", new_id()));
        let title = req.title.unwrap_or_else(|| "Custom Widget".into());
        let now = Utc::now();
        WidgetManifest {
            id,
            title,
            subtitle: req.subtitle.unwrap_or_default(),
            icon: req.icon.unwrap_or_else(|| "sparkles".into()),
            kind: req.kind.unwrap_or(WidgetKind::Generative),
            renderer: req.renderer.unwrap_or_else(|| match req.html_template.is_some() {
                true => WidgetRenderer::SandboxHtml,
                false => WidgetRenderer::Declarative,
            }),
            size: req.size.unwrap_or(WidgetSize::Standard),
            refresh_secs: req.refresh_secs.unwrap_or(300),
            enabled: true,
            pinned: req.pinned.unwrap_or(false),
            order: 0,
            config: req.config.unwrap_or_else(|| json!({})),
            data_source: req.data_source.unwrap_or(WidgetDataSource::Static),
            required_secrets: req.required_secrets.unwrap_or_default(),
            declarative_spec: req.declarative_spec,
            html_template: req.html_template,
            state: req.state.unwrap_or_else(|| json!({})),
            cached_data: None,
            last_refreshed_at: None,
            last_error: None,
            created_by: WidgetCreatedBy::User,
            created_at: now,
            updated_at: now,
        }
    };

    match store.upsert(manifest) {
        Ok(saved) => Json(json!({
            "widget": enrich_widget_json(&state.runtime.vault, &saved),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct PatchWidgetRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub size: Option<WidgetSize>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub order: Option<u32>,
    #[serde(default)]
    pub refresh_secs: Option<u32>,
    #[serde(default)]
    pub config: Option<Value>,
    #[serde(default)]
    pub state: Option<Value>,
    #[serde(default)]
    pub declarative_spec: Option<Value>,
    #[serde(default)]
    pub html_template: Option<String>,
}

/// `PATCH /api/widgets/{id}` — update widget configuration, state, order, size, or pinned flag.
pub async fn api_patch_widget(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Json(patch): Json<PatchWidgetRequest>,
) -> Response {
    let store = widget_store(&state);
    let Ok(Some(mut widget)) = store.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Widget `{id}` not found") })),
        )
            .into_response();
    };

    if let Some(title) = patch.title {
        widget.title = title;
    }
    if let Some(subtitle) = patch.subtitle {
        widget.subtitle = subtitle;
    }
    if let Some(size) = patch.size {
        widget.size = size;
    }
    if let Some(pinned) = patch.pinned {
        widget.pinned = pinned;
    }
    if let Some(enabled) = patch.enabled {
        widget.enabled = enabled;
    }
    if let Some(order) = patch.order {
        widget.order = order;
    }
    if let Some(refresh_secs) = patch.refresh_secs {
        widget.refresh_secs = refresh_secs;
    }
    if let Some(cfg) = patch.config {
        match (widget.config.as_object_mut(), cfg) {
            (Some(dst), Value::Object(src)) => {
                for (k, v) in src {
                    dst.insert(k, v);
                }
            }
            (_, other) => widget.config = other,
        }
    }
    if let Some(st) = patch.state {
        match (widget.state.as_object_mut(), st) {
            (Some(dst), Value::Object(src)) => {
                for (k, v) in src {
                    dst.insert(k, v);
                }
            }
            (_, other) => widget.state = other,
        }
    }
    if let Some(spec) = patch.declarative_spec {
        widget.declarative_spec = Some(spec);
    }
    if let Some(html) = patch.html_template {
        widget.html_template = Some(html);
    }

    match store.upsert(widget) {
        Ok(saved) => Json(json!({
            "widget": enrich_widget_json(&state.runtime.vault, &saved),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

/// `DELETE /api/widgets/{id}` — uninstall a widget.
pub async fn api_delete_widget(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let store = widget_store(&state);
    match store.remove(&id) {
        Ok(true) => Json(json!({ "deleted": true, "id": id })).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Widget `{id}` not found") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SetWidgetSecretRequest {
    pub key: String,
    pub value: String,
}

/// `POST /api/widgets/{id}/secret` — store an encrypted API key for a widget in Zenko's Vault.
pub async fn api_set_widget_secret(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Json(req): Json<SetWidgetSecretRequest>,
) -> Response {
    let store = widget_store(&state);
    let Ok(Some(mut widget)) = store.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Widget `{id}` not found") })),
        )
            .into_response();
    };

    let storage_key = match widget_vault_storage_key(&req.key) {
        Ok(k) => k,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let clean_val = req.value.trim();
    if clean_val.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Secret value cannot be empty" })),
        )
            .into_response();
    }

    if let Err(e) = state.runtime.vault.set(&storage_key, clean_val) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Vault write failed: {e}") })),
        )
            .into_response();
    }

    // Attempt immediate live refresh once the secret is stored.
    if missing_secrets_for_widget(&state.runtime.vault, &widget).is_empty() {
        refresh_widget_in_place(&state, &mut widget).await;
        let _ = store.upsert(widget.clone());
    }

    Json(json!({
        "saved": true,
        "key": normalize_widget_secret_key(&req.key).unwrap_or(req.key),
        "widget": enrich_widget_json(&state.runtime.vault, &widget),
    }))
    .into_response()
}

/// `POST /api/widgets/{id}/refresh` — fetch live data for a widget and persist cache.
pub async fn api_refresh_widget(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let store = widget_store(&state);
    let Ok(Some(mut widget)) = store.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Widget `{id}` not found") })),
        )
            .into_response();
    };

    refresh_widget_in_place(&state, &mut widget).await;
    match store.upsert(widget) {
        Ok(saved) => Json(json!({
            "widget": enrich_widget_json(&state.runtime.vault, &saved),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct WidgetActionRequest {
    pub action: String,
    #[serde(default)]
    pub payload: Value,
}

/// `POST /api/widgets/{id}/action` — dispatch interactive widget controls (music, notes, custom).
pub async fn api_widget_action(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Json(req): Json<WidgetActionRequest>,
) -> Response {
    let store = widget_store(&state);
    let Ok(Some(mut widget)) = store.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Widget `{id}` not found") })),
        )
            .into_response();
    };

    let action_result: std::result::Result<Value, String> = match widget.kind {
        WidgetKind::MusicPlayer => {
            let subcmd = match req.action.as_str() {
                "play_pause" => Some("play-pause"),
                "next" => Some("next"),
                "previous" => Some("previous"),
                "stop" => Some("stop"),
                _ => None,
            };
            match subcmd {
                Some(cmd) => {
                    let _ = run_bounded_cmd("playerctl", &[cmd.to_string()]).await;
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    refresh_widget_in_place(&state, &mut widget).await;
                    Ok(json!({ "ok": true, "action": cmd }))
                }
                None => Err(format!("Unsupported media action `{}`", req.action)),
            }
        }
        WidgetKind::QuickNotes | WidgetKind::FocusClock => {
            if let Some(obj) = req.payload.as_object() {
                if !widget.state.is_object() {
                    widget.state = json!({});
                }
                if let Some(dst) = widget.state.as_object_mut() {
                    for (k, v) in obj {
                        dst.insert(k.clone(), v.clone());
                    }
                }
            }
            Ok(json!({ "ok": true }))
        }
        _ => match req.action.as_str() {
            "refresh" => {
                refresh_widget_in_place(&state, &mut widget).await;
                Ok(json!({ "ok": true }))
            }
            "set_state" => {
                if let Some(obj) = req.payload.as_object() {
                    if !widget.state.is_object() {
                        widget.state = json!({});
                    }
                    if let Some(dst) = widget.state.as_object_mut() {
                        for (k, v) in obj {
                            dst.insert(k.clone(), v.clone());
                        }
                    }
                }
                Ok(json!({ "ok": true }))
            }
            other => Err(format!("Unsupported widget action `{other}`")),
        },
    };

    match action_result {
        Ok(result) => {
            let saved = store.upsert(widget).ok();
            let widget_json = saved
                .as_ref()
                .map(|w| enrich_widget_json(&state.runtime.vault, w));
            Json(json!({
                "result": result,
                "widget": widget_json,
            }))
            .into_response()
        }
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response(),
    }
}

async fn refresh_widget_in_place(state: &WebState, widget: &mut WidgetManifest) {
    let missing = missing_secrets_for_widget(&state.runtime.vault, widget);
    if !missing.is_empty() {
        widget.last_error = Some(format!(
            "Waiting for {} required secret(s)",
            missing.len()
        ));
        return;
    }

    let fetched: std::result::Result<Value, String> = match &widget.data_source {
        WidgetDataSource::Static => Ok(widget.cached_data.clone().unwrap_or_else(|| json!({}))),
        WidgetDataSource::Builtin => match widget.kind {
            WidgetKind::Weather => fetch_weather_live(&state.runtime.http, &widget.config).await,
            WidgetKind::Stocks => fetch_stocks_live(&state.runtime.http, &widget.config).await,
            WidgetKind::MusicPlayer => fetch_music_player_live().await,
            WidgetKind::SystemPulse => Ok(collect_system_pulse(state)),
            WidgetKind::FocusClock | WidgetKind::QuickNotes => Ok(json!({ "ready": true })),
            WidgetKind::Generative | WidgetKind::Custom => {
                Ok(widget.cached_data.clone().unwrap_or_else(|| json!({})))
            }
        },
        WidgetDataSource::HttpJson {
            url,
            method,
            headers,
            body,
            json_path,
        } => {
            fetch_http_json_widget(
                &state.runtime.http,
                &state.runtime.vault,
                url,
                method,
                headers,
                body.as_deref(),
                json_path.as_deref(),
            )
            .await
        }
        WidgetDataSource::LocalCommand { program, args } => {
            fetch_local_cmd_widget(program, args).await
        }
    };

    match fetched {
        Ok(data) => {
            widget.cached_data = Some(data);
            widget.last_refreshed_at = Some(Utc::now());
            widget.last_error = None;
        }
        Err(err) => {
            widget.last_error = Some(err);
        }
    }
}

fn wmo_weather_descriptor(code: i64) -> (&'static str, &'static str) {
    match code {
        0 => ("Clear Sky", "sun"),
        1 | 2 => ("Partly Cloudy", "cloud_sun"),
        3 => ("Overcast", "cloud"),
        45 | 48 => ("Foggy", "cloud_fog"),
        51 | 53 | 55 | 56 | 57 => ("Drizzle", "cloud_drizzle"),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("Rain", "cloud_rain"),
        71 | 73 | 75 | 77 | 85 | 86 => ("Snow", "cloud_snow"),
        95 | 96 | 99 => ("Thunderstorm", "cloud_lightning"),
        _ => ("Clear", "cloud_sun"),
    }
}

async fn fetch_weather_live(
    http: &reqwest::Client,
    config: &Value,
) -> std::result::Result<Value, String> {
    let city = config
        .get("city")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("San Francisco");
    let use_fahrenheit = config
        .get("units")
        .and_then(Value::as_str)
        .is_some_and(|u| u.eq_ignore_ascii_case("fahrenheit"));

    let geo_resp = http
        .get(WIDGET_OPEN_METEO_GEOCODE_URL)
        .query(&[("name", city), ("count", "1"), ("language", "en"), ("format", "json")])
        .timeout(Duration::from_secs(WIDGET_HTTP_TIMEOUT_SECS))
        .send()
        .await
        .map_err(|e| format!("Geocoding request failed: {e}"))?;

    let geo_json: Value = geo_resp
        .json()
        .await
        .map_err(|e| format!("Invalid geocoding payload: {e}"))?;
    let loc = geo_json
        .get("results")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| format!("Location `{city}` not found"))?;

    let lat = loc.get("latitude").and_then(Value::as_f64).unwrap_or(37.7749);
    let lon = loc.get("longitude").and_then(Value::as_f64).unwrap_or(-122.4194);
    let resolved_name = loc.get("name").and_then(Value::as_str).unwrap_or(city);
    let country = loc.get("country_code").and_then(Value::as_str).unwrap_or("");
    let temp_unit = match use_fahrenheit {
        true => "fahrenheit",
        false => "celsius",
    };

    let fc_resp = http
        .get(WIDGET_OPEN_METEO_FORECAST_URL)
        .query(&[
            ("latitude", &lat.to_string()),
            ("longitude", &lon.to_string()),
            (
                "current",
                &"temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m,is_day"
                    .to_string(),
            ),
            ("hourly", &"temperature_2m".to_string()),
            ("forecast_days", &"1".to_string()),
            ("temperature_unit", &temp_unit.to_string()),
            ("timezone", &"auto".to_string()),
        ])
        .timeout(Duration::from_secs(WIDGET_HTTP_TIMEOUT_SECS))
        .send()
        .await
        .map_err(|e| format!("Weather forecast failed: {e}"))?;

    let fc_json: Value = fc_resp
        .json()
        .await
        .map_err(|e| format!("Invalid forecast payload: {e}"))?;
    let current = fc_json.get("current").cloned().unwrap_or_else(|| json!({}));
    let code = current.get("weather_code").and_then(Value::as_i64).unwrap_or(0);
    let (condition, icon) = wmo_weather_descriptor(code);
    let hourly: Vec<f64> = fc_json
        .get("hourly")
        .and_then(|h| h.get("temperature_2m"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .step_by(2)
                .filter_map(Value::as_f64)
                .take(12)
                .collect()
        })
        .unwrap_or_default();

    Ok(json!({
        "location": if country.is_empty() { resolved_name.to_string() } else { format!("{resolved_name}, {country}") },
        "temperature": current.get("temperature_2m").and_then(Value::as_f64).unwrap_or(0.0),
        "feels_like": current.get("apparent_temperature").and_then(Value::as_f64).unwrap_or(0.0),
        "humidity": current.get("relative_humidity_2m").and_then(Value::as_i64).unwrap_or(0),
        "wind_kph": current.get("wind_speed_10m").and_then(Value::as_f64).unwrap_or(0.0),
        "is_day": current.get("is_day").and_then(Value::as_i64).unwrap_or(1) == 1,
        "unit_symbol": if use_fahrenheit { "°F" } else { "°C" },
        "condition": condition,
        "weather_icon": icon,
        "hourly": hourly,
    }))
}

async fn fetch_stocks_live(
    http: &reqwest::Client,
    config: &Value,
) -> std::result::Result<Value, String> {
    let symbols: Vec<String> = config
        .get("symbols")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 16
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'^')
                })
                .take(6)
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| vec!["NVDA".into(), "AAPL".into(), "BTC-USD".into()]);

    let mut quotes = Vec::with_capacity(symbols.len());
    for sym in symbols {
        let url = format!("{WIDGET_YAHOO_CHART_BASE_URL}{sym}?range=1d&interval=30m");
        let resp = http
            .get(&url)
            .header("User-Agent", "Mozilla/5.0 ZenkoWidget/1.0")
            .timeout(Duration::from_secs(WIDGET_HTTP_TIMEOUT_SECS))
            .send()
            .await;

        let Ok(resp) = resp else { continue };
        let Ok(body) = resp.json::<Value>().await else {
            continue;
        };
        let Some(result) = body
            .get("chart")
            .and_then(|c| c.get("result"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        else {
            continue;
        };
        let meta = result.get("meta").unwrap_or(&Value::Null);
        let price = meta
            .get("regularMarketPrice")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let prev = meta
            .get("chartPreviousClose")
            .or_else(|| meta.get("previousClose"))
            .and_then(Value::as_f64)
            .unwrap_or(price);
        let change = price - prev;
        let change_pct = match prev.abs() > f64::EPSILON {
            true => (change / prev) * 100.0,
            false => 0.0,
        };
        let spark: Vec<f64> = result
            .get("indicators")
            .and_then(|i| i.get("quote"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|q| q.get("close"))
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_f64).take(16).collect())
            .unwrap_or_default();

        quotes.push(json!({
            "symbol": sym,
            "price": price,
            "change": change,
            "change_pct": change_pct,
            "currency": meta.get("currency").and_then(Value::as_str).unwrap_or("USD"),
            "sparkline": spark,
        }));
    }

    if quotes.is_empty() {
        return Err("Unable to fetch live market quotes right now".into());
    }
    Ok(json!({ "quotes": quotes }))
}

async fn run_bounded_cmd(program: &str, args: &[String]) -> std::result::Result<(i32, String), String> {
    let prog = program.trim();
    if prog.is_empty() || prog.contains('\n') || prog.contains('\0') {
        return Err("Invalid command program".into());
    }
    let output = tokio::time::timeout(
        Duration::from_secs(WIDGET_CMD_TIMEOUT_SECS),
        TokioCommand::new(prog).args(args).output(),
    )
    .await
    .map_err(|_| format!("Command `{prog}` timed out"))?
    .map_err(|e| format!("Command `{prog}` unavailable: {e}"))?;

    let code = output.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    if text.len() > WIDGET_MAX_RESPONSE_BYTES {
        text.truncate(WIDGET_MAX_RESPONSE_BYTES);
    }
    Ok((code, text))
}

async fn fetch_music_player_live() -> std::result::Result<Value, String> {
    let status = run_bounded_cmd("playerctl", &["status".into()])
        .await
        .map(|(_, s)| s.trim().to_string())
        .unwrap_or_else(|_| "Stopped".into());

    let fmt_args = vec![
        "metadata".into(),
        "--format".into(),
        "{{title}}\n{{artist}}\n{{album}}\n{{playerName}}".into(),
    ];
    let (title, artist, album, player) = match run_bounded_cmd("playerctl", &fmt_args).await {
        Ok((0, raw)) => {
            let mut lines = raw.lines();
            (
                lines.next().unwrap_or("").trim().to_string(),
                lines.next().unwrap_or("").trim().to_string(),
                lines.next().unwrap_or("").trim().to_string(),
                lines.next().unwrap_or("").trim().to_string(),
            )
        }
        _ => (String::new(), String::new(), String::new(), String::new()),
    };

    Ok(json!({
        "status": status,
        "playing": status.eq_ignore_ascii_case("playing"),
        "title": if title.is_empty() { "No active media" } else { &title },
        "artist": if artist.is_empty() { "Start Spotify, browser, or local player" } else { &artist },
        "album": album,
        "player": player,
    }))
}

fn collect_system_pulse(state: &WebState) -> Value {
    let sessions_count = state
        .runtime
        .store
        .list_sessions(200)
        .map(|s| s.len())
        .unwrap_or(0);
    let running_jobs = state
        .runtime
        .jobs
        .list_jobs(None, None, 64)
        .unwrap_or_default()
        .into_iter()
        .filter(|j| matches!(j.status, zenko_core::BackgroundJobStatus::Running))
        .count();

    let load_1m = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0);
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1) as f64;
    let cpu_pct = ((load_1m / cpu_cores) * 100.0).clamp(0.0, 100.0);

    let (mem_total_kb, mem_avail_kb) = read_proc_meminfo();
    let mem_used_pct = match mem_total_kb > 0 {
        true => (((mem_total_kb.saturating_sub(mem_avail_kb)) as f64 / mem_total_kb as f64) * 100.0)
            .clamp(0.0, 100.0),
        false => 0.0,
    };

    let proc_rss_mb = read_self_rss_mb();

    json!({
        "sessions": sessions_count,
        "running_jobs": running_jobs,
        "cpu_load_1m": (load_1m * 100.0).round() / 100.0,
        "cpu_pct": cpu_pct.round(),
        "mem_used_pct": mem_used_pct.round(),
        "mem_total_gb": ((mem_total_kb as f64 / 1_048_576.0) * 10.0).round() / 10.0,
        "zenko_rss_mb": (proc_rss_mb * 10.0).round() / 10.0,
    })
}

fn read_proc_meminfo() -> (u64, u64) {
    let Ok(raw) = std::fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut total = 0u64;
    let mut avail = 0u64;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    (total, avail)
}

fn read_self_rss_mb() -> f64 {
    let Ok(raw) = std::fs::read_to_string("/proc/self/status") else {
        return 0.0;
    };
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0);
            return kb / 1024.0;
        }
    }
    0.0
}

async fn fetch_http_json_widget(
    http: &reqwest::Client,
    vault: &SecretVault,
    url: &str,
    method: &str,
    headers: &BTreeMap<String, String>,
    body: Option<&str>,
    json_path: Option<&str>,
) -> std::result::Result<Value, String> {
    let lookup = |key: &str| -> Option<String> {
        let storage_key = widget_vault_storage_key(key).ok()?;
        vault.get(&storage_key).ok().flatten().map(|z| z.to_string())
    };

    let (resolved_url, mut missing) = resolve_secret_placeholders(url, lookup);
    if !(resolved_url.starts_with("https://") || resolved_url.starts_with("http://")) {
        return Err("Widget HTTP URL must start with http:// or https://".into());
    }

    let mut resolved_headers = Vec::with_capacity(headers.len());
    for (k, v) in headers {
        let (rv, m) = resolve_secret_placeholders(v, lookup);
        for mk in m {
            if !missing.contains(&mk) {
                missing.push(mk);
            }
        }
        resolved_headers.push((k.clone(), rv));
    }

    let resolved_body = match body {
        Some(b) => {
            let (rb, m) = resolve_secret_placeholders(b, lookup);
            for mk in m {
                if !missing.contains(&mk) {
                    missing.push(mk);
                }
            }
            Some(rb)
        }
        None => None,
    };

    if !missing.is_empty() {
        return Err(format!("Missing required vault secret(s): {}", missing.join(", ")));
    }

    let req_method = reqwest::Method::from_bytes(method.trim().to_ascii_uppercase().as_bytes())
        .unwrap_or(reqwest::Method::GET);
    let mut builder = http
        .request(req_method, &resolved_url)
        .timeout(Duration::from_secs(WIDGET_HTTP_TIMEOUT_SECS));
    for (k, v) in resolved_headers {
        builder = builder.header(&k, &v);
    }
    if let Some(b) = resolved_body {
        builder = builder.body(b);
    }

    let resp = builder
        .send()
        .await
        .map_err(|e| format!("Widget HTTP fetch failed: {e}"))?;
    let status = resp.status();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading widget response: {e}"))?;
    if bytes.len() > WIDGET_MAX_RESPONSE_BYTES {
        return Err(format!(
            "Widget HTTP response exceeded {WIDGET_MAX_RESPONSE_BYTES} bytes"
        ));
    }
    if !status.is_success() {
        return Err(format!("Widget endpoint returned HTTP {}", status.as_u16()));
    }

    let parsed: Value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| json!({ "text": String::from_utf8_lossy(&bytes) }));
    let extracted = match json_path {
        Some(p) if !p.trim().is_empty() => extract_json_path(&parsed, p).clone(),
        _ => parsed,
    };
    Ok(extracted)
}

async fn fetch_local_cmd_widget(
    program: &str,
    args: &[String],
) -> std::result::Result<Value, String> {
    let (code, text) = run_bounded_cmd(program, args).await?;
    let trimmed = text.trim();
    if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
        return Ok(parsed);
    }
    let lines: Vec<&str> = trimmed.lines().take(32).collect();
    Ok(json!({
        "exit_code": code,
        "output": trimmed,
        "lines": lines,
    }))
}

#[allow(dead_code)]
fn _assert_valid_id(id: &str) -> Result<String, zenko_core::ZenkoError> {
    validate_widget_id(id)
}
