use super::*;

// ─── Models (100% Live Discovery — Zero Hardcoded Lists) ──────────────────────

#[derive(Deserialize)]
pub struct ModelsQuery {
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    refresh: Option<bool>,
}

pub async fn api_models(
    State(state): State<WebState>,
    Query(q): Query<ModelsQuery>,
) -> Response {
    let cfg = state.runtime.config();
    let provider = q
        .provider
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&cfg.provider.kind);
    let force_refresh = q.refresh.unwrap_or(false);

    match state
        .runtime
        .list_models_for(provider, q.base_url.as_deref(), force_refresh)
        .await
    {
        Ok(models) => Json(models).into_response(),
        Err(_) => Json(Vec::<zenko_core::ModelInfo>::new()).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ToggleFavoriteModelReq {
    pub provider_id: String,
    pub model_id: String,
    #[serde(default)]
    pub label: String,
}

pub async fn api_toggle_favorite_model(
    State(state): State<WebState>,
    Json(req): Json<ToggleFavoriteModelReq>,
) -> Response {
    let provider_id = req.provider_id.trim();
    let model_id = req.model_id.trim();
    if provider_id.is_empty() || model_id.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "provider_id and model_id are required" })),
        )
            .into_response();
    }
    let entry = zenko_core::FavoriteModelEntry {
        provider_id: provider_id.to_string(),
        model_id: model_id.to_string(),
        label: req.label.trim().to_string(),
    };
    let mut favorited = false;
    match state.runtime.update_config(|c| {
        favorited = c.provider.toggle_favorite_model(entry.clone());
    }) {
        Ok(updated) => Json(json!({
            "ok": true,
            "favorited": favorited,
            "favorite_models": updated.provider.favorite_models,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ─── UI Customization API ─────────────────────────────────────────────────────

pub async fn api_update_active_ui(
    State(state): State<WebState>,
    Json(cfg): Json<UiCustomization>,
) -> Response {
    let mut active = state
        .runtime
        .store
        .get_active_ui_profile()
        .unwrap_or_else(|_| UiProfile {
            id: "default".into(),
            name: "Zenko Signature".into(),
            is_active: true,
            config: cfg.clone(),
            updated_at: Utc::now(),
        });
    active.config = cfg;
    active.updated_at = Utc::now();
    match state.runtime.store.save_ui_profile(&active) {
        Ok(()) => {
            let next_overlay = active.config.components.browser.to_overlay_config();
            let _ = state.runtime.update_config(|c| {
                c.browser.overlay = next_overlay.clone();
            });
            let theme = zenko_core::BrowserThemeColors::from_ui(&active.config);
            state.runtime.browser.update_theme(theme).await;
            Json(active).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ApplyPresetQuery {
    pub mode: Option<zenko_core::ui::ThemeMode>,
}

pub async fn api_apply_ui_preset(
    State(state): State<WebState>,
    Path(preset_id): Path<String>,
    Query(query): Query<ApplyPresetQuery>,
) -> Response {
    let mut active = state
        .runtime
        .store
        .get_active_ui_profile()
        .unwrap_or_else(|_| UiProfile {
            id: "default".into(),
            name: "Zenko Signature".into(),
            is_active: true,
            config: UiCustomization::default(),
            updated_at: Utc::now(),
        });
    let (_, legacy_mode) = UiCustomization::resolve_preset_alias(&preset_id);
    let target_mode = query.mode.or(legacy_mode).unwrap_or(active.config.mode);
    let new_preset = UiCustomization::preset_with_mode(&preset_id, Some(target_mode));
    active.config.mode = new_preset.mode;
    active.config.preset_id = new_preset.preset_id;
    active.config.colors = new_preset.colors;
    active.updated_at = Utc::now();
    match state.runtime.store.save_ui_profile(&active) {
        Ok(()) => {
            let next_overlay = active.config.components.browser.to_overlay_config();
            let _ = state.runtime.update_config(|c| {
                c.browser.overlay = next_overlay.clone();
            });
            let theme = zenko_core::BrowserThemeColors::from_ui(&active.config);
            state.runtime.browser.update_theme(theme).await;
            Json(active).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct CreateUiProfileReq {
    name: String,
    config: UiCustomization,
}

pub async fn api_create_ui_profile(
    State(state): State<WebState>,
    Json(req): Json<CreateUiProfileReq>,
) -> Response {
    let profile = UiProfile {
        id: new_id(),
        name: req.name,
        is_active: true,
        config: req.config,
        updated_at: Utc::now(),
    };
    match state.runtime.store.save_ui_profile(&profile) {
        Ok(()) => Json(profile).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_activate_ui_profile(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.store.activate_ui_profile(&id) {
        Ok(ok) => {
            let active = state.runtime.store.get_active_ui_profile().ok();
            if let Some(ref prof) = active {
                let next_overlay = prof.config.components.browser.to_overlay_config();
                let _ = state.runtime.update_config(|c| {
                    c.browser.overlay = next_overlay.clone();
                });
                let theme = zenko_core::BrowserThemeColors::from_ui(&prof.config);
                state.runtime.browser.update_theme(theme).await;
            }
            Json(json!({"activated": ok, "active_profile": active})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

// ─── Dynamic Persona Greeting & Custom Chat Background Image ─────────────────

pub async fn api_chat_greeting(State(state): State<WebState>) -> Response {
    let snapshot = zenko_memory::derive_persona_greeting(
        &state.runtime.store,
        &state.runtime.snapshots,
    );
    Json(snapshot).into_response()
}

#[derive(Deserialize)]
pub struct UploadBackgroundImageReq {
    #[serde(default)]
    filename: Option<String>,
    data_base64: String,
}

pub(super) fn detect_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(("png", "image/png"));
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(("jpg", "image/jpeg"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("webp", "image/webp"));
    }
    if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some(("gif", "image/gif"));
    }
    if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis")
    {
        return Some(("avif", "image/avif"));
    }
    None
}

fn is_safe_bg_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 96
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

pub async fn api_upload_background_image(
    State(state): State<WebState>,
    Json(req): Json<UploadBackgroundImageReq>,
) -> Response {
    use base64::Engine as _;

    let raw_b64 = req
        .data_base64
        .split_once(',')
        .map(|(_, payload)| payload)
        .unwrap_or(&req.data_base64)
        .trim();

    if raw_b64.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Empty image payload"})),
        )
            .into_response();
    }

    let decoded = match base64::engine::general_purpose::STANDARD.decode(raw_b64) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("Invalid base64 image payload: {e}")})),
            )
                .into_response();
        }
    };

    if decoded.len() > zenko_core::UI_BG_IMAGE_MAX_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({"error": "Background image exceeds 6 MB limit"})),
        )
            .into_response();
    }

    let Some((ext, mime)) = detect_image_format(&decoded) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Unsupported image format (use PNG, JPEG, WebP, GIF, or AVIF)"})),
        )
            .into_response();
    };

    let bg_dir = state
        .runtime
        .config()
        .resolved_data_dir()
        .join(zenko_core::UI_BACKGROUNDS_DIR_NAME);
    if let Err(e) = std::fs::create_dir_all(&bg_dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": format!("Failed to prepare background storage: {e}")})),
        )
            .into_response();
    }

    let stored_name = format!("bg_{}.{ext}", new_id());
    let dest = bg_dir.join(&stored_name);
    if let Err(e) = std::fs::write(&dest, &decoded) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": format!("Failed to store background image: {e}")})),
        )
            .into_response();
    }

    let url = format!("/api/ui/background-image/{stored_name}");
    if let Ok(mut active) = state.runtime.store.get_active_ui_profile() {
        active.config.components.chat_page.background_skin = "custom_image".into();
        active.config.components.chat_page.background_image_url = Some(url.clone());
        active.updated_at = Utc::now();
        let _ = state.runtime.store.save_ui_profile(&active);
    }

    Json(json!({
        "url": url,
        "filename": req.filename.unwrap_or(stored_name),
        "mime": mime,
        "bytes": decoded.len(),
    }))
    .into_response()
}

pub async fn api_serve_background_image(
    State(state): State<WebState>,
    Path(filename): Path<String>,
) -> Response {
    if !is_safe_bg_filename(&filename) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let path = state
        .runtime
        .config()
        .resolved_data_dir()
        .join(zenko_core::UI_BACKGROUNDS_DIR_NAME)
        .join(&filename);
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mime = detect_image_format(&bytes)
                .map(|(_, m)| m)
                .unwrap_or("application/octet-stream");
            (
                [
                    (header::CONTENT_TYPE, mime),
                    (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    (header::CONTENT_SECURITY_POLICY, "default-src 'none'"),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
