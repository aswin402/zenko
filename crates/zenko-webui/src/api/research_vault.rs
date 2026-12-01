//! WebUI REST CRUD & Conditional Delta Refresh Endpoints for Zenko's Internal Research Vault.

use super::*;
use zenko_core::{
    RESEARCH_VAULT_CONFIG_MIN_SCORE_HIGH, RESEARCH_VAULT_CONFIG_MIN_SCORE_LOW,
    RESEARCH_VAULT_DEFAULT_OVERVIEW_LIMIT, RESEARCH_VAULT_LIST_MAX_LIMIT,
    RESEARCH_VAULT_RECALL_DEFAULT_LIMIT, RESEARCH_VAULT_RECALL_MAX_LIMIT,
    RESEARCH_VOLATILITY_REGISTRY, ResearchClaim, ResearchFreshnessState, ResearchSourceInput,
    ResearchSourceRole, ResearchSourceTier, ResearchTopicUpsertInput, ResearchVolatility,
};
use zenko_memory::research_dossier::{
    delete_topic_dossier, rebuild_research_index, sync_topic_dossier,
};

#[derive(Debug, Deserialize)]
pub struct ResearchVaultListQuery {
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default)]
    pub pinned_only: bool,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub freshness: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn api_research_vault_overview(
    State(state): State<WebState>,
    Query(q): Query<ResearchVaultListQuery>,
) -> Response {
    let limit = q
        .limit
        .map(|n| n.clamp(1, RESEARCH_VAULT_LIST_MAX_LIMIT))
        .unwrap_or(RESEARCH_VAULT_DEFAULT_OVERVIEW_LIMIT);
    let freshness = q.freshness.as_deref().and_then(|raw| match raw.trim().to_ascii_lowercase().as_str() {
        "fresh" => Some(ResearchFreshnessState::Fresh),
        "aging" => Some(ResearchFreshnessState::Aging),
        "stale" => Some(ResearchFreshnessState::Stale),
        _ => None,
    });
    let topics = match state.runtime.store.list_research_topics(
        q.include_archived,
        q.pinned_only,
        q.category.as_deref(),
        freshness,
        limit,
    ) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let sources = state
        .runtime
        .store
        .list_research_sources(q.pinned_only, q.include_archived, limit)
        .unwrap_or_default();
    let stats = state
        .runtime
        .store
        .research_vault_stats()
        .unwrap_or_default();
    let cfg = state.runtime.config().research_vault;
    Json(json!({
        "topics": topics,
        "sources": sources,
        "stats": stats,
        "config": cfg,
        "volatilities": RESEARCH_VOLATILITY_REGISTRY,
    }))
    .into_response()
}

#[derive(Debug, Deserialize)]
pub struct ResearchVaultRecallQuery {
    pub q: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn api_research_vault_recall(
    State(state): State<WebState>,
    Query(q): Query<ResearchVaultRecallQuery>,
) -> Response {
    let limit = q
        .limit
        .map(|n| n.clamp(1, RESEARCH_VAULT_RECALL_MAX_LIMIT))
        .unwrap_or(RESEARCH_VAULT_RECALL_DEFAULT_LIMIT);
    match state
        .runtime
        .store
        .recall_research_vault(&q.q, q.category.as_deref(), limit)
    {
        Ok(hits) => Json(json!({ "hits": hits })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_research_vault_get_topic(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.store.get_research_topic(&slug, false) {
        Ok(Some(detail)) => Json(detail).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("topic `{slug}` not found") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct UpsertResearchTopicReq {
    #[serde(default)]
    pub slug: Option<String>,
    pub title: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub volatility: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub claims: Vec<ResearchClaim>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub delta_summary: Option<String>,
}

pub async fn api_research_vault_upsert_topic(
    State(state): State<WebState>,
    Json(req): Json<UpsertResearchTopicReq>,
) -> Response {
    let secrets = state.runtime.vault.all_values();
    let sources: Vec<ResearchSourceInput> = req
        .urls
        .into_iter()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .map(|url| ResearchSourceInput {
            url,
            title: None,
            source_tier: None,
            role: ResearchSourceRole::Primary,
            pinned: false,
            etag: None,
            last_modified: None,
            content_sha256: None,
            http_status: None,
            engine_consensus: None,
            text_density: None,
            chunks: Vec::new(),
        })
        .collect();

    let input = ResearchTopicUpsertInput {
        slug: req.slug,
        title: req.title,
        category: req.category,
        volatility: req
            .volatility
            .as_deref()
            .and_then(ResearchVolatility::parse),
        summary: req.summary,
        claims: req.claims,
        tags: req.tags,
        sources,
        pinned: req.pinned,
        trigger: Some("webui_edit".into()),
        delta_summary: req.delta_summary,
        supersede_claim_ids: Vec::new(),
    };

    match state.runtime.store.upsert_research_topic(&input, &secrets) {
        Ok(mut detail) => {
            let hub = state.runtime.config().resolved_hub_dir();
            if let Ok(path) = sync_topic_dossier(&hub, &detail, &secrets) {
                detail.dossier_path = Some(path);
            }
            if let Ok(all) = state
                .runtime
                .store
                .list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT)
            {
                let _ = rebuild_research_index(&hub, &all);
            }
            Json(detail).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PatchResearchTopicReq {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub volatility: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub archived: Option<bool>,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub delta_summary: Option<String>,
}

pub async fn api_research_vault_patch_topic(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<PatchResearchTopicReq>,
) -> Response {
    let secrets = state.runtime.vault.all_values();
    let hub = state.runtime.config().resolved_hub_dir();

    if let Some(archived) = req.archived {
        let _ = state.runtime.store.archive_research_topic(&slug, archived);
    }

    let Some(existing) = state
        .runtime
        .store
        .get_research_topic(&slug, false)
        .ok()
        .flatten()
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("topic `{slug}` not found") })),
        )
            .into_response();
    };

    let only_flag_change = req.title.is_none()
        && req.summary.is_none()
        && req.category.is_none()
        && req.volatility.is_none()
        && req.tags.is_none()
        && req.urls.is_empty();

    if only_flag_change {
        if let Some(pin) = req.pinned {
            let _ = state.runtime.store.pin_research_topic(&existing.topic.slug, pin);
        }
        if let Ok(Some(updated)) = state
            .runtime
            .store
            .get_research_topic(&existing.topic.slug, false)
        {
            let _ = sync_topic_dossier(&hub, &updated, &secrets);
            if let Ok(all) = state
                .runtime
                .store
                .list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT)
            {
                let _ = rebuild_research_index(&hub, &all);
            }
            return Json(updated).into_response();
        }
    }

    let sources: Vec<ResearchSourceInput> = req
        .urls
        .into_iter()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .map(|url| ResearchSourceInput {
            url,
            title: None,
            source_tier: None,
            role: ResearchSourceRole::Primary,
            pinned: false,
            etag: None,
            last_modified: None,
            content_sha256: None,
            http_status: None,
            engine_consensus: None,
            text_density: None,
            chunks: Vec::new(),
        })
        .collect();

    let input = ResearchTopicUpsertInput {
        slug: Some(existing.topic.slug.clone()),
        title: req.title.unwrap_or(existing.topic.title),
        category: req.category.or(Some(existing.topic.category)),
        volatility: req
            .volatility
            .as_deref()
            .and_then(ResearchVolatility::parse)
            .or(Some(existing.topic.volatility)),
        summary: req.summary.unwrap_or(existing.topic.summary),
        claims: Vec::new(),
        tags: req.tags.unwrap_or_default(),
        sources,
        pinned: req.pinned,
        trigger: Some("webui_patch".into()),
        delta_summary: req.delta_summary,
        supersede_claim_ids: Vec::new(),
    };

    match state.runtime.store.upsert_research_topic(&input, &secrets) {
        Ok(mut updated) => {
            if let Ok(path) = sync_topic_dossier(&hub, &updated, &secrets) {
                updated.dossier_path = Some(path);
            }
            if let Ok(all) = state
                .runtime
                .store
                .list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT)
            {
                let _ = rebuild_research_index(&hub, &all);
            }
            Json(updated).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_research_vault_delete_topic(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.store.delete_research_topic(&slug) {
        Ok(removed) => {
            let hub = state.runtime.config().resolved_hub_dir();
            if let Some(ref removed_slug) = removed {
                let _ = delete_topic_dossier(&hub, removed_slug);
                if let Ok(all) = state
                    .runtime
                    .store
                    .list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT)
                {
                    let _ = rebuild_research_index(&hub, &all);
                }
            }
            Json(json!({ "ok": true, "deleted": removed.is_some() })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_research_vault_refresh_topic(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state
        .runtime
        .refresh_research_topic(&slug, "webui_refresh", state.shutdown.clone())
        .await
    {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct AddResearchSourceReq {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub source_tier: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

pub async fn api_research_vault_add_source(
    State(state): State<WebState>,
    Json(req): Json<AddResearchSourceReq>,
) -> Response {
    let secrets = state.runtime.vault.all_values();
    let input = ResearchSourceInput {
        url: req.url,
        title: req.title,
        source_tier: req
            .source_tier
            .as_deref()
            .and_then(ResearchSourceTier::parse),
        role: ResearchSourceRole::Primary,
        pinned: req.pinned,
        etag: None,
        last_modified: None,
        content_sha256: None,
        http_status: None,
        engine_consensus: None,
        text_density: None,
        chunks: Vec::new(),
    };
    match state.runtime.store.upsert_research_source(&input, &secrets) {
        Ok(rec) => Json(rec).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PinResearchSourceReq {
    pub url: String,
    pub pinned: bool,
}

pub async fn api_research_vault_pin_source(
    State(state): State<WebState>,
    Json(req): Json<PinResearchSourceReq>,
) -> Response {
    match state.runtime.store.pin_research_source(&req.url, req.pinned) {
        Ok(updated) => Json(json!({ "ok": true, "updated": updated })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct DeleteResearchSourceQuery {
    pub url: String,
}

pub async fn api_research_vault_delete_source(
    State(state): State<WebState>,
    Query(q): Query<DeleteResearchSourceQuery>,
) -> Response {
    match state.runtime.store.delete_research_source(&q.url) {
        Ok(deleted) => Json(json!({ "ok": true, "deleted": deleted })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PruneResearchReq {
    #[serde(default)]
    pub max_age_days: Option<i64>,
}

pub async fn api_research_vault_prune(
    State(state): State<WebState>,
    Json(req): Json<PruneResearchReq>,
) -> Response {
    match state.runtime.store.prune_stale_research(req.max_age_days) {
        Ok((pruned_sources, archived_topics)) => {
            let hub = state.runtime.config().resolved_hub_dir();
            if let Ok(all) = state
                .runtime
                .store
                .list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT)
            {
                let _ = rebuild_research_index(&hub, &all);
            }
            Json(json!({
                "ok": true,
                "pruned_sources": pruned_sources,
                "archived_topics": archived_topics,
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

#[derive(Debug, Deserialize)]
pub struct UpdateResearchVaultConfigReq {
    pub enabled: Option<bool>,
    pub auto_stage_sources: Option<bool>,
    pub auto_stage_min_score: Option<f64>,
    pub dream_consolidation: Option<bool>,
    pub dream_refresh_pinned: Option<bool>,
}

pub async fn api_research_vault_update_config(
    State(state): State<WebState>,
    Json(req): Json<UpdateResearchVaultConfigReq>,
) -> Response {
    match state.runtime.update_config(|cfg| {
        if let Some(v) = req.enabled {
            cfg.research_vault.enabled = v;
        }
        if let Some(v) = req.auto_stage_sources {
            cfg.research_vault.auto_stage_sources = v;
        }
        if let Some(v) = req.auto_stage_min_score {
            cfg.research_vault.auto_stage_min_score = v.clamp(
                RESEARCH_VAULT_CONFIG_MIN_SCORE_LOW,
                RESEARCH_VAULT_CONFIG_MIN_SCORE_HIGH,
            );
        }
        if let Some(v) = req.dream_consolidation {
            cfg.research_vault.dream_consolidation = v;
        }
        if let Some(v) = req.dream_refresh_pinned {
            cfg.research_vault.dream_refresh_pinned = v;
        }
    }) {
        Ok(updated) => Json(json!({
            "ok": true,
            "config": updated.research_vault,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
