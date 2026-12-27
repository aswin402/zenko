use super::*;
use std::collections::BTreeSet;
use zenko_core::{
    ContextRelationKind, KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES, KnowledgeNodeDomain,
};

#[derive(Deserialize, Default)]
pub struct GraphQueryParams {
    pub domains: Option<String>,
    pub include_inferred: Option<bool>,
    pub include_orphans: Option<bool>,
    pub include_code: Option<bool>,
    pub limit: Option<usize>,
}

fn parse_domains_csv(raw: Option<&str>) -> Option<BTreeSet<KnowledgeNodeDomain>> {
    let text = raw?.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("all") {
        return None;
    }
    let set: BTreeSet<KnowledgeNodeDomain> = text
        .split(',')
        .filter_map(KnowledgeNodeDomain::parse)
        .collect();
    match set.is_empty() {
        true => None,
        false => Some(set),
    }
}

pub async fn api_get_knowledge_graph(
    State(state): State<WebState>,
    Query(q): Query<GraphQueryParams>,
) -> Response {
    let domains = parse_domains_csv(q.domains.as_deref());
    let include_inferred = q.include_inferred.unwrap_or(true);
    let include_orphans = q.include_orphans.unwrap_or(true);
    let include_code = q.include_code.unwrap_or(true);
    let max_nodes = q.limit.unwrap_or(KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES);
    let rt = state.runtime.clone();

    let res = tokio::task::spawn_blocking(move || {
        rt.get_knowledge_graph_snapshot_arc(
            domains,
            include_inferred,
            include_orphans,
            include_code,
            max_nodes,
        )
    })
    .await;

    match res {
        Ok(Ok((snapshot, report_md))) => Json(json!({
            "graph": snapshot.as_ref(),
            "report_md": report_md.as_str(),
        }))
        .into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("graph worker failed: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct GraphExplainParams {
    pub uri: String,
    pub include_code: Option<bool>,
}

pub async fn api_explain_knowledge_node(
    State(state): State<WebState>,
    Query(q): Query<GraphExplainParams>,
) -> Response {
    let rt = state.runtime.clone();
    let uri = q.uri;
    let include_code = q.include_code.unwrap_or(true);
    let res = tokio::task::spawn_blocking(move || rt.explain_knowledge_graph_node(&uri, include_code)).await;
    match res {
        Ok(Ok(detail)) => Json(detail).into_response(),
        Ok(Err(e)) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("explain failed: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct GraphPathParams {
    pub from: String,
    pub to: String,
    pub include_code: Option<bool>,
}

pub async fn api_knowledge_graph_path(
    State(state): State<WebState>,
    Query(q): Query<GraphPathParams>,
) -> Response {
    let rt = state.runtime.clone();
    let from = q.from;
    let to = q.to;
    let include_code = q.include_code.unwrap_or(true);
    let res = tokio::task::spawn_blocking(move || {
        rt.shortest_knowledge_graph_path(&from, &to, include_code)
    })
    .await;
    match res {
        Ok(Ok(path)) => Json(path).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("path search failed: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct GraphSearchParams {
    pub q: String,
    pub domain: Option<String>,
    pub limit: Option<usize>,
    pub include_code: Option<bool>,
}

pub async fn api_query_knowledge_graph(
    State(state): State<WebState>,
    Query(q): Query<GraphSearchParams>,
) -> Response {
    let rt = state.runtime.clone();
    let query = q.q;
    let domain = q.domain.as_deref().and_then(KnowledgeNodeDomain::parse);
    let limit = q.limit.unwrap_or(16);
    let include_code = q.include_code.unwrap_or(true);
    let res = tokio::task::spawn_blocking(move || {
        rt.query_knowledge_graph_nodes(&query, domain, limit, include_code)
    })
    .await;
    match res {
        Ok(Ok(result)) => Json(result).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("graph query failed: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphLinkRequest {
    pub from_uri: String,
    pub to_uri: String,
    pub kind: Option<String>,
    pub reason: Option<String>,
    pub weight: Option<f64>,
}

pub async fn api_create_graph_link(
    State(state): State<WebState>,
    Json(req): Json<GraphLinkRequest>,
) -> Response {
    let kind = match req.kind.as_deref() {
        Some(raw) => match ContextRelationKind::parse_strict(raw) {
            Some(k) => k,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": format!(
                            "unknown relation kind `{raw}`; valid: {}",
                            zenko_core::CONTEXT_RELATION_KINDS_ALL.join(", ")
                        )
                    })),
                )
                    .into_response();
            }
        },
        None => ContextRelationKind::RelatedTo,
    };
    match state.runtime.store.upsert_context_relation(
        &req.from_uri,
        &req.to_uri,
        kind,
        req.reason.as_deref().unwrap_or(""),
        req.weight,
    ) {
        Ok(rel) => Json(json!({ "relation": rel })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphLinkUpdateRequest {
    pub from_uri: String,
    pub to_uri: String,
    pub kind: String,
    pub new_kind: Option<String>,
    pub reason: Option<String>,
    pub weight: Option<f64>,
}

pub async fn api_update_graph_link(
    State(state): State<WebState>,
    Json(req): Json<GraphLinkUpdateRequest>,
) -> Response {
    let Some(kind) = ContextRelationKind::parse_strict(&req.kind) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("unknown relation kind `{}`", req.kind) })),
        )
            .into_response();
    };
    let new_kind = match req.new_kind.as_deref() {
        Some(raw) => match ContextRelationKind::parse_strict(raw) {
            Some(k) => Some(k),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("unknown new_kind `{raw}`") })),
                )
                    .into_response();
            }
        },
        None => None,
    };
    match state.runtime.store.update_context_relation(
        &req.from_uri,
        &req.to_uri,
        kind,
        new_kind,
        req.reason.as_deref(),
        req.weight,
    ) {
        Ok(Some(rel)) => Json(json!({ "relation": rel })).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "relation not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphUnlinkRequest {
    pub from_uri: String,
    pub to_uri: String,
    pub kind: Option<String>,
}

pub async fn api_delete_graph_link(
    State(state): State<WebState>,
    Json(req): Json<GraphUnlinkRequest>,
) -> Response {
    let res = match req.kind.as_deref().map(str::trim) {
        Some(raw) if raw.eq_ignore_ascii_case(zenko_core::KG_EDGE_KIND_CO_ACCESSED) => state
            .runtime
            .store
            .delete_context_coaccess_pair(&req.from_uri, &req.to_uri),
        Some(raw) if !raw.is_empty() => match ContextRelationKind::parse_strict(raw) {
            Some(k) => state
                .runtime
                .store
                .delete_context_relation(&req.from_uri, &req.to_uri, Some(k)),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("unknown relation kind `{raw}`") })),
                )
                    .into_response();
            }
        },
        _ => state
            .runtime
            .store
            .delete_context_relation(&req.from_uri, &req.to_uri, None),
    };
    match res {
        Ok(removed) => Json(json!({ "removed": removed })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphConceptCreateRequest {
    pub title: String,
    pub concept_kind: Option<String>,
    pub summary: String,
    pub why_exists: Option<String>,
    pub parent_uri: Option<String>,
    pub scope: Option<String>,
}

pub async fn api_create_graph_concept(
    State(state): State<WebState>,
    Json(req): Json<GraphConceptCreateRequest>,
) -> Response {
    if req.title.trim().is_empty() || req.summary.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "title and summary are required" })),
        )
            .into_response();
    }
    let kind = req
        .concept_kind
        .as_deref()
        .unwrap_or("module")
        .to_string();
    match state.runtime.upsert_knowledge_graph_concept(
        req.scope.as_deref(),
        &req.title,
        &kind,
        &req.summary,
        req.why_exists.as_deref(),
        req.parent_uri.as_deref(),
    ) {
        Ok(uri) => Json(json!({ "uri": uri, "title": req.title, "concept_kind": kind })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphConceptUpdateRequest {
    pub uri: String,
    pub title: Option<String>,
    pub concept_kind: Option<String>,
    pub summary: Option<String>,
    pub why_exists: Option<Option<String>>,
    pub parent_uri: Option<Option<String>>,
}

pub async fn api_update_graph_concept(
    State(state): State<WebState>,
    Json(req): Json<GraphConceptUpdateRequest>,
) -> Response {
    if req.uri.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "uri is required" })),
        )
            .into_response();
    }
    let why_opt = req.why_exists.as_ref().map(|o| o.as_deref());
    let parent_opt = req.parent_uri.as_ref().map(|o| o.as_deref());
    match state.runtime.update_knowledge_graph_concept(
        &req.uri,
        req.title.as_deref(),
        req.concept_kind.as_deref(),
        req.summary.as_deref(),
        why_opt,
        parent_opt,
    ) {
        Ok(uri) => Json(json!({ "uri": uri })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphConceptDeleteRequest {
    pub uri: String,
}

pub async fn api_delete_graph_concept(
    State(state): State<WebState>,
    Json(req): Json<GraphConceptDeleteRequest>,
) -> Response {
    if req.uri.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "uri is required" })),
        )
            .into_response();
    }
    match state.runtime.delete_knowledge_graph_concept(&req.uri) {
        Ok(deleted) => Json(json!({ "deleted": deleted })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct GraphConceptMergeRequest {
    pub source_uri: String,
    pub target_uri: String,
}

pub async fn api_merge_graph_concepts(
    State(state): State<WebState>,
    Json(req): Json<GraphConceptMergeRequest>,
) -> Response {
    if req.source_uri.trim().is_empty() || req.target_uri.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "source_uri and target_uri are required" })),
        )
            .into_response();
    }
    match state
        .runtime
        .merge_knowledge_graph_concepts(&req.source_uri, &req.target_uri)
    {
        Ok((uri, moved_edges)) => {
            Json(json!({ "uri": uri, "moved_edges": moved_edges })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
