use super::*;
use zenko_core::AutocompleteMode;

#[derive(Deserialize)]
pub struct SuggestReq {
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub allow_ai: bool,
}

pub async fn api_suggest(
    State(state): State<WebState>,
    Json(req): Json<SuggestReq>,
) -> Response {
    let resp = state
        .runtime
        .suggest_completion(&req.prefix, req.allow_ai)
        .await;
    Json(resp).into_response()
}

pub async fn api_suggest_stats(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    let stats = state.runtime.suggest_stats();
    Json(json!({
        "stats": stats,
        "config": cfg.autocomplete,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct SuggestConfigPatch {
    pub enabled: Option<bool>,
    pub mode: Option<String>,
    pub max_history_prompts: Option<usize>,
    pub use_phrase_graph: Option<bool>,
    pub use_workspace_slots: Option<bool>,
    pub ai_model: Option<String>,
    pub debounce_ms: Option<u16>,
    pub ai_pause_ms: Option<u16>,
}

pub async fn api_update_suggest_config(
    State(state): State<WebState>,
    Json(patch): Json<SuggestConfigPatch>,
) -> Response {
    let updated = state.runtime.update_config(|cfg| {
        if let Some(enabled) = patch.enabled {
            cfg.autocomplete.enabled = enabled;
        }
        if let Some(ref mode) = patch.mode {
            cfg.autocomplete.mode = AutocompleteMode::from_str_loose(mode);
        }
        if let Some(max_hist) = patch.max_history_prompts {
            cfg.autocomplete.max_history_prompts = max_hist.clamp(20, 2_000);
        }
        if let Some(v) = patch.use_phrase_graph {
            cfg.autocomplete.use_phrase_graph = v;
        }
        if let Some(v) = patch.use_workspace_slots {
            cfg.autocomplete.use_workspace_slots = v;
        }
        if let Some(ref model) = patch.ai_model {
            cfg.autocomplete.ai_model = model.trim().to_string();
        }
        if let Some(ms) = patch.debounce_ms {
            cfg.autocomplete.debounce_ms = ms.clamp(20, 500);
        }
        if let Some(ms) = patch.ai_pause_ms {
            cfg.autocomplete.ai_pause_ms = ms.clamp(150, 2_000);
        }
    });

    match updated {
        Ok(cfg) => {
            let stats = state.runtime.suggest_stats();
            Json(json!({
                "ok": true,
                "config": cfg.autocomplete,
                "stats": stats,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
