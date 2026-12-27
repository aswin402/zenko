use super::*;

// ─── Memory, Skills, Cron & Logs API ──────────────────────────────────────────

#[derive(Deserialize)]
pub struct SessionSearchQuery {
    q: Option<String>,
    around_event_id: Option<String>,
    window: Option<usize>,
    since: Option<String>,
    channel: Option<String>,
    workspace: Option<String>,
    role: Option<String>,
    session_id: Option<String>,
    limit: Option<usize>,
}

pub async fn api_search_sessions(
    State(state): State<WebState>,
    Query(q): Query<SessionSearchQuery>,
) -> Response {
    if let Some(anchor) = q
        .around_event_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let win = q.window.unwrap_or(SESSION_CONTEXT_DEFAULT_WINDOW);
        return match state.runtime.store.get_session_event_context(anchor, win) {
            Ok(Some(ctx)) => Json(json!({ "context": ctx })).into_response(),
            Ok(None) => (
                StatusCode::NOT_FOUND,
                Json(json!({"error": format!("event `{anchor}` not found")})),
            )
                .into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response(),
        };
    }
    let query = q.q.unwrap_or_default();
    let since = q.since.as_deref().and_then(parse_since_window);
    let workspace_dir = match q.workspace.as_deref().unwrap_or("all").trim() {
        "" | "all" => None,
        "current" => Some(
            resolve_git_root(&state.runtime.config().resolved_workspace_dir())
                .display()
                .to_string(),
        ),
        other => Some(
            resolve_git_root(&std::path::PathBuf::from(other))
                .display()
                .to_string(),
        ),
    };
    let filter = SessionSearchFilter {
        query,
        since,
        channel: q.channel.filter(|s| !s.trim().is_empty()),
        workspace_dir,
        session_id: q.session_id.filter(|s| !s.trim().is_empty()),
        exclude_session_id: None,
        role: q.role.filter(|s| !s.trim().is_empty()),
        limit: q.limit,
    };
    match state.runtime.store.search_sessions_fts(&filter) {
        Ok(hits) => Json(json!({ "hits": hits })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: Option<String>,
    scope: Option<String>,
}

pub async fn api_get_memory(
    State(state): State<WebState>,
    Query(q): Query<SearchQuery>,
) -> Response {
    let cfg = state.runtime.config();
    let snap = match state
        .runtime
        .snapshots
        .load_snapshot_with_skill_options(cfg.context.auto_repo_rules, &cfg.skills)
    {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response()
        }
    };
    let ws = cfg.resolved_workspace_dir();
    let proj_scope = project_scope_for_workspace(&ws);
    let (scope_opt, include_global) = match q
        .scope
        .as_deref()
        .unwrap_or("all")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "global" => (None, false),
        "project" => (Some(proj_scope.as_str()), false),
        "current" => (Some(proj_scope.as_str()), true),
        _ => (None, true),
    };
    let ws_check = match cfg.memory.verify_file_staleness {
        true => Some(ws.as_path()),
        false => None,
    };
    let raw_q = q.q.as_deref().unwrap_or("");
    let raw_q_low = raw_q.to_ascii_lowercase();
    let wants_mvcc_history = zenko_core::MEMORY_HISTORY_QUERY_CUES
        .iter()
        .any(|cue| raw_q_low.contains(cue));
    let hits = match wants_mvcc_history {
        true => state.runtime.store.search_memory_with_mvcc_history(
            raw_q,
            scope_opt,
            include_global,
            ws_check,
            60,
        ),
        false => state.runtime.store.search_memory_hybrid(
            raw_q,
            scope_opt,
            include_global,
            ws_check,
            60,
        ),
    }
    .unwrap_or_default();
    let entries: Vec<_> = hits.iter().map(|h| h.entry.clone()).collect();
    let dream = state.runtime.dream_status();
    let history = state
        .runtime
        .snapshots
        .list_doc_history(None)
        .unwrap_or_default();
    let skill_history = state
        .runtime
        .snapshots
        .list_skill_history(None)
        .unwrap_or_default();
    let skill_health = state.runtime.skill_health_report().ok();
    Json(json!({
        "snapshot": snap,
        "entries": entries,
        "hits": hits,
        "project_scope": proj_scope,
        "memory_kinds": MEMORY_KINDS,
        "dream": dream,
        "history": history,
        "skill_history": skill_history,
        "skill_health": skill_health,
        "skills_config": cfg.skills,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct SaveContentReq {
    content: String,
}

pub async fn api_save_doc(
    State(state): State<WebState>,
    Path(name): Path<String>,
    Json(req): Json<SaveContentReq>,
) -> Response {
    let _ = state
        .runtime
        .snapshots
        .snapshot_doc_before_edit(&name, "webui");
    match state.runtime.snapshots.write_doc(&name, &req.content) {
        Ok(()) => {
            state
                .runtime
                .broadcast_memory_delta(format!("{name} was edited via WebUI."));
            Json(json!({"ok": true})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_list_skills(State(state): State<WebState>) -> Response {
    let skills_cfg = state.runtime.config().skills;
    match state.runtime.snapshots.list_skills_with_config(&skills_cfg) {
        Ok(skills) => Json(skills).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_get_skill(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    let skills_cfg = state.runtime.config().skills;
    match state
        .runtime
        .snapshots
        .read_skill_with_config(&slug, None, &skills_cfg)
    {
        Ok((skill, _)) => Json(json!({ "skill": skill })).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_save_skill(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<SaveContentReq>,
) -> Response {
    let cfg = state.runtime.config().skills;
    let secrets = state.runtime.vault.all_values();
    match state.runtime.snapshots.save_skill_with_secrets(
        &slug,
        &req.content,
        "webui",
        &secrets,
        cfg.max_history_snapshots,
    ) {
        Ok((sk, snap)) => {
            state
                .runtime
                .notify_skill_updated(&sk.slug, "saved", sk.status.as_str());
            Json(json!({"skill": sk, "snapshot": snap})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct PatchSkillReq {
    #[serde(default)]
    old_text: Option<String>,
    #[serde(default)]
    new_text: Option<String>,
    #[serde(default)]
    metadata: Option<zenko_core::SkillMetadataPatch>,
    #[serde(default)]
    reason: Option<String>,
}

pub async fn api_patch_skill(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<PatchSkillReq>,
) -> Response {
    let cfg = state.runtime.config().skills;
    let secrets = state.runtime.vault.all_values();
    let reason = req.reason.as_deref().unwrap_or("webui_patch");
    match (req.old_text.as_deref(), req.new_text.as_deref(), req.metadata) {
        (Some(old_text), Some(new_text), _) => match state.runtime.snapshots.patch_skill_guarded(
            &slug,
            old_text,
            new_text,
            reason,
            &secrets,
            cfg.max_history_snapshots,
            false,
        ) {
            Ok((sk, diff, snap)) => {
                state
                    .runtime
                    .notify_skill_updated(&sk.slug, "patched", sk.status.as_str());
                Json(json!({"skill": sk, "diff": diff, "snapshot": snap})).into_response()
            }
            Err(e) => {
                (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response()
            }
        },
        (_, _, Some(meta_patch)) => match state.runtime.snapshots.update_skill_metadata_guarded(
            &slug,
            &meta_patch,
            reason,
            &secrets,
            cfg.max_history_snapshots,
            false,
        ) {
            Ok((sk, diff, snap)) => {
                state
                    .runtime
                    .notify_skill_updated(&sk.slug, "metadata_updated", sk.status.as_str());
                Json(json!({"skill": sk, "diff": diff, "snapshot": snap})).into_response()
            }
            Err(e) => {
                (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response()
            }
        },
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "provide either (`old_text` + `new_text`) or `metadata`"})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SkillSubfileQuery {
    file_path: String,
}

pub async fn api_get_skill_subfile(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Query(q): Query<SkillSubfileQuery>,
) -> Response {
    let skills_cfg = state.runtime.config().skills;
    match state
        .runtime
        .snapshots
        .read_skill_with_config(&slug, Some(&q.file_path), &skills_cfg)
    {
        Ok((skill, Some(content))) => Json(json!({
            "skill": skill,
            "file_path": q.file_path,
            "content": content,
        }))
        .into_response(),
        Ok((_, None)) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": format!("subfile `{}` not found", q.file_path)})),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct PutSkillSubfileReq {
    file_path: String,
    content: String,
}

pub async fn api_put_skill_subfile(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<PutSkillSubfileReq>,
) -> Response {
    let secrets = state.runtime.vault.all_values();
    match state.runtime.snapshots.write_skill_subfile_with_secrets(
        &slug,
        &req.file_path,
        &req.content,
        &secrets,
    ) {
        Ok(sk) => {
            state
                .runtime
                .notify_skill_updated(&sk.slug, "subfile_written", sk.status.as_str());
            Json(json!({"skill": sk, "file_path": req.file_path})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct PatchSkillSubfileReq {
    file_path: String,
    old_text: String,
    new_text: String,
    #[serde(default)]
    reason: Option<String>,
}

pub async fn api_patch_skill_subfile(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<PatchSkillSubfileReq>,
) -> Response {
    let cfg = state.runtime.config().skills;
    let secrets = state.runtime.vault.all_values();
    let reason = req.reason.as_deref().unwrap_or("webui_subfile_patch");
    match state.runtime.snapshots.patch_skill_subfile_with_secrets(
        &slug,
        &req.file_path,
        &req.old_text,
        &req.new_text,
        reason,
        &secrets,
        cfg.max_history_snapshots,
    ) {
        Ok((sk, diff, snap)) => {
            state
                .runtime
                .notify_skill_updated(&sk.slug, "subfile_patched", sk.status.as_str());
            Json(json!({
                "skill": sk,
                "file_path": req.file_path,
                "diff": diff,
                "snapshot": snap,
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_delete_skill_subfile(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Query(q): Query<SkillSubfileQuery>,
) -> Response {
    match state
        .runtime
        .snapshots
        .remove_skill_subfile(&slug, &q.file_path)
    {
        Ok(removed) => {
            if removed {
                state
                    .runtime
                    .notify_skill_updated(&slug, "subfile_removed", "active");
            }
            Json(json!({"removed": removed, "file_path": q.file_path})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ToggleSkillReq {
    enabled: bool,
}

pub async fn api_toggle_skill(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<ToggleSkillReq>,
) -> Response {
    let max_h = state.runtime.config().skills.max_history_snapshots;
    match state
        .runtime
        .snapshots
        .toggle_skill(&slug, req.enabled, max_h)
    {
        Ok((sk, snap)) => {
            state
                .runtime
                .notify_skill_updated(&sk.slug, "toggled", sk.status.as_str());
            Json(json!({"skill": sk, "snapshot": snap})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_approve_skill(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    let max_h = state.runtime.config().skills.max_history_snapshots;
    match state.runtime.snapshots.approve_skill(&slug, max_h) {
        Ok((sk, snap)) => {
            state
                .runtime
                .notify_skill_updated(&sk.slug, "approved", sk.status.as_str());
            Json(json!({"skill": sk, "snapshot": snap})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct SkillHistoryQuery {
    slug: Option<String>,
}

pub async fn api_list_skill_history(
    State(state): State<WebState>,
    Query(q): Query<SkillHistoryQuery>,
) -> Response {
    match state
        .runtime
        .snapshots
        .list_skill_history(q.slug.as_deref())
    {
        Ok(items) => Json(items).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SkillRollbackReq {
    snapshot_id: String,
}

pub async fn api_rollback_skill(
    State(state): State<WebState>,
    Json(req): Json<SkillRollbackReq>,
) -> Response {
    let max_h = state.runtime.config().skills.max_history_snapshots;
    match state
        .runtime
        .snapshots
        .rollback_skill(&req.snapshot_id, max_h)
    {
        Ok((sk, diff)) => {
            state
                .runtime
                .notify_skill_updated(&sk.slug, "rollback", sk.status.as_str());
            Json(json!({"ok": true, "skill": sk, "diff": diff})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_delete_skill(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.snapshots.delete_skill(&slug) {
        Ok(ok) => {
            if ok {
                let skill_uri = format!(
                    "{}skills/{}",
                    zenko_core::CONTEXT_URI_SCHEME,
                    slug.trim().to_ascii_lowercase()
                );
                let _ = state.runtime.store.purge_context_uri(&skill_uri);
                state
                    .runtime
                    .notify_skill_updated(&slug, "deleted", "deleted");
            }
            Json(json!({"deleted": ok})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_skill_health(State(state): State<WebState>) -> Response {
    match state.runtime.skill_health_report() {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_apply_skill_patch(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.apply_skill_patch_proposal(&id) {
        Ok((skill, diff)) => Json(json!({ "ok": true, "skill": skill, "diff": diff })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_dismiss_skill_patch(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.dismiss_skill_patch_proposal(&id) {
        Ok(dismissed) => Json(json!({ "ok": true, "dismissed": dismissed })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct AddMemoryReq {
    title: String,
    content: String,
    kind: Option<String>,
    scope: Option<String>,
}

pub async fn api_add_memory(
    State(state): State<WebState>,
    Json(req): Json<AddMemoryReq>,
) -> Response {
    let cfg = state.runtime.config();
    let scope = match req.scope.as_deref().unwrap_or(MEMORY_SCOPE_GLOBAL).trim() {
        "project" => project_scope_for_workspace(&cfg.resolved_workspace_dir()),
        "" => MEMORY_SCOPE_GLOBAL.to_string(),
        other => other.to_string(),
    };
    let secrets = state.runtime.vault.all_values();
    match state.runtime.store.upsert_memory_dedup_with_secrets(
        &scope,
        req.kind.as_deref().unwrap_or("fact"),
        &req.title,
        &req.content,
        1.0,
        None,
        None,
        cfg.memory.dedup_enabled,
        &secrets,
    ) {
        Ok(res) => {
            state.runtime.broadcast_memory_delta(format!(
                "Memory entry `{}` added/merged via WebUI.",
                res.entry.title
            ));
            Json(res.entry).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UpdateMemoryReq {
    title: Option<String>,
    content: Option<String>,
    kind: Option<String>,
    salience: Option<f64>,
    scope: Option<String>,
}

pub async fn api_update_memory(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateMemoryReq>,
) -> Response {
    let resolved_scope = req.scope.as_deref().map(|sc| match sc.trim() {
        "project" => project_scope_for_workspace(&state.runtime.config().resolved_workspace_dir()),
        "" => MEMORY_SCOPE_GLOBAL.to_string(),
        other => other.to_string(),
    });
    match state.runtime.store.update_memory(
        &id,
        req.title.as_deref(),
        req.content.as_deref(),
        req.kind.as_deref(),
        req.salience,
        resolved_scope.as_deref(),
    ) {
        Ok(Some(entry)) => Json(entry).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": format!("memory `{id}` not found")})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_delete_memory(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.store.delete_memory(&id) {
        Ok(ok) => Json(json!({"deleted": ok})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_get_dream_status(
    State(state): State<WebState>,
) -> Response {
    Json(state.runtime.dream_status()).into_response()
}

#[derive(Deserialize, Default)]
pub struct RunDreamReq {
    #[serde(default)]
    force: bool,
}

pub async fn api_run_dream(
    State(state): State<WebState>,
    req: Option<Json<RunDreamReq>>,
) -> Response {
    let force = req.map(|j| j.force).unwrap_or(true);
    match state.runtime.run_dream_now("webui", force).await {
        Ok(rec) => Json(rec).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct HistoryQuery {
    doc: Option<String>,
}

pub async fn api_list_memory_history(
    State(state): State<WebState>,
    Query(q): Query<HistoryQuery>,
) -> Response {
    match state.runtime.snapshots.list_doc_history(q.doc.as_deref()) {
        Ok(items) => Json(json!({ "snapshots": items })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct RollbackReq {
    snapshot_id: String,
}

pub async fn api_rollback_memory_doc(
    State(state): State<WebState>,
    Json(req): Json<RollbackReq>,
) -> Response {
    match state.runtime.snapshots.rollback_doc(&req.snapshot_id) {
        Ok((doc, diff)) => Json(json!({"ok": true, "doc": doc, "diff": diff})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_get_automation(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    let jobs = state.runtime.store.list_cron_jobs().unwrap_or_default();
    let goals = state
        .runtime
        .store
        .list_goal_loops(GOAL_LOOP_LIST_DEFAULT_LIMIT)
        .unwrap_or_default();
    let triggers = state.runtime.list_triggers();
    Json(json!({
        "jobs": jobs,
        "goals": goals,
        "triggers": triggers,
        "webhooks_enabled": cfg.webhooks.enabled,
        "webhook_rules": cfg.webhooks.rules,
        "watchers": cfg.watchers,
        "policy": cfg.policy,
        "hooks": cfg.hooks,
        "hook_status": state.runtime.hook_profile_status(),
    }))
    .into_response()
}

pub async fn api_get_hooks(State(state): State<WebState>) -> Response {
    Json(state.runtime.hook_profile_status()).into_response()
}

pub async fn api_update_hooks(
    State(state): State<WebState>,
    Json(req): Json<zenko_core::HookProfileUpdateRequest>,
) -> Response {
    match state.runtime.update_hook_profile(&req) {
        Ok(status) => Json(status).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_list_goals(State(state): State<WebState>) -> Response {
    match state
        .runtime
        .store
        .list_goal_loops(GOAL_LOOP_LIST_DEFAULT_LIMIT)
    {
        Ok(goals) => Json(goals).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_create_goal(
    State(state): State<WebState>,
    Json(req): Json<GoalLoopCreateRequest>,
) -> Response {
    match state.runtime.create_goal_loop(req) {
        Ok(goal) => (StatusCode::CREATED, Json(goal)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_get_goal(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.store.get_goal_loop(&id) {
        Ok(Some(goal)) => {
            let runs = state
                .runtime
                .store
                .list_goal_loop_runs(&goal.id, GOAL_LOOP_RUNS_DEFAULT_LIMIT)
                .unwrap_or_default();
            Json(json!({"goal": goal, "runs": runs})).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": format!("goal loop `{id}` not found")})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_update_goal(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Json(patch): Json<GoalLoopPatch>,
) -> Response {
    match state.runtime.update_goal_loop(&id, patch) {
        Ok(Some(goal)) => Json(goal).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": format!("goal loop `{id}` not found")})),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_run_goal_now(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match zenko_runtime::execute_goal_iteration(
        &state.runtime,
        &id,
        state.shutdown.child_token(),
    )
    .await
    {
        Ok(goal) => Json(goal).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_delete_goal(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.delete_goal_loop(&id) {
        Ok(deleted) => Json(json!({"deleted": deleted})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_list_triggers(State(state): State<WebState>) -> Response {
    Json(state.runtime.list_triggers()).into_response()
}

pub async fn api_upsert_webhook_rule(
    State(state): State<WebState>,
    Json(mut rule): Json<WebhookRuleConfig>,
) -> Response {
    rule.id = rule.id.trim().to_string();
    rule.source = rule.source.trim().to_string();
    if rule.id.is_empty() || rule.source.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "webhook rule `id` and `source` are required"})),
        )
            .into_response();
    }
    let rule_out = rule.clone();
    match state.runtime.update_config(|cfg| {
        if rule.enabled {
            cfg.webhooks.enabled = true;
        }
        match cfg
            .webhooks
            .rules
            .iter_mut()
            .find(|r| r.id.eq_ignore_ascii_case(&rule.id))
        {
            Some(existing) => *existing = rule,
            None => cfg.webhooks.rules.push(rule),
        }
    }) {
        Ok(updated) => Json(json!({
            "ok": true,
            "rule": rule_out,
            "webhook_rules": updated.webhooks.rules,
            "triggers": state.runtime.list_triggers(),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_delete_webhook_rule(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let needle = id.trim().to_string();
    let mut removed = false;
    match state.runtime.update_config(|cfg| {
        let before = cfg.webhooks.rules.len();
        cfg.webhooks
            .rules
            .retain(|r| !r.id.eq_ignore_ascii_case(&needle));
        removed = cfg.webhooks.rules.len() < before;
    }) {
        Ok(updated) => Json(json!({
            "deleted": removed,
            "webhook_rules": updated.webhooks.rules,
            "triggers": state.runtime.list_triggers(),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_upsert_watcher(
    State(state): State<WebState>,
    Json(mut watcher): Json<WorkspaceWatcherConfig>,
) -> Response {
    watcher.id = watcher.id.trim().to_string();
    if watcher.id.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "workspace watcher `id` is required"})),
        )
            .into_response();
    }
    watcher.poll_interval_secs = watcher.poll_interval_secs.max(WATCHER_MIN_POLL_INTERVAL_SECS);
    let watcher_out = watcher.clone();
    match state.runtime.update_config(|cfg| {
        match cfg
            .watchers
            .iter_mut()
            .find(|w| w.id.eq_ignore_ascii_case(&watcher.id))
        {
            Some(existing) => *existing = watcher,
            None => cfg.watchers.push(watcher),
        }
    }) {
        Ok(updated) => Json(json!({
            "ok": true,
            "watcher": watcher_out,
            "watchers": updated.watchers,
            "triggers": state.runtime.list_triggers(),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_delete_watcher(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let needle = id.trim().to_string();
    let mut removed = false;
    match state.runtime.update_config(|cfg| {
        let before = cfg.watchers.len();
        cfg.watchers.retain(|w| !w.id.eq_ignore_ascii_case(&needle));
        removed = cfg.watchers.len() < before;
    }) {
        Ok(updated) => Json(json!({
            "deleted": removed,
            "watchers": updated.watchers,
            "triggers": state.runtime.list_triggers(),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ExportQuery {
    format: Option<String>,
    include_thinking: Option<bool>,
    anonymize: Option<bool>,
    all_branches: Option<bool>,
    verified_only: Option<bool>,
    min_turns: Option<usize>,
    since: Option<String>,
    channel: Option<String>,
    limit: Option<usize>,
}

pub async fn api_export_session(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Query(q): Query<ExportQuery>,
) -> Response {
    let fmt = ExportFormat::from_str_loose(q.format.as_deref().unwrap_or("jsonl"));
    let opts = ExportOptions {
        format: fmt,
        include_thinking: q.include_thinking.unwrap_or(false),
        anonymize_paths: q.anonymize.unwrap_or(true),
        all_branches: q.all_branches.unwrap_or(false),
        ..ExportOptions::default()
    };
    match state.runtime.export_session_trajectory(&id, &opts) {
        Ok(rep) => {
            let safe_id: String = id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                .collect();
            let safe_id = match safe_id.is_empty() {
                true => "session",
                false => safe_id.as_str(),
            };
            let filename = format!("zenko_{}_{}.{}", safe_id, fmt.as_str(), fmt.file_ext());
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, fmt.content_type().to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{filename}\""),
                    ),
                ],
                rep.content,
            )
                .into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_export_batch(
    State(state): State<WebState>,
    Query(q): Query<ExportQuery>,
) -> Response {
    let fmt = ExportFormat::from_str_loose(q.format.as_deref().unwrap_or("jsonl"));
    let since = q.since.as_deref().and_then(parse_since_window);
    let opts = ExportOptions {
        format: fmt,
        include_thinking: q.include_thinking.unwrap_or(false),
        anonymize_paths: q.anonymize.unwrap_or(true),
        all_branches: q.all_branches.unwrap_or(false),
        verified_only: q.verified_only.unwrap_or(false),
        min_turns: q.min_turns.unwrap_or(0),
        since,
        channel: q.channel,
        limit: q.limit,
    };
    match state.runtime.export_batch_trajectories(&opts) {
        Ok(rep) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, fmt.content_type().to_string())],
            rep.content,
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct CreateCronReq {
    name: String,
    cron_expr: String,
    kind: Option<String>,
    #[serde(default)]
    prompt: String,
    script_path: Option<String>,
    workflow_slug: Option<String>,
    target_channel: Option<String>,
}

pub async fn api_create_cron(
    State(state): State<WebState>,
    Json(req): Json<CreateCronReq>,
) -> Response {
    let parsed = match Cron::new(&req.cron_expr).parse() {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("Invalid cron expression: {e}")})),
            )
                .into_response()
        }
    };
    let kind = CronKind::from_str_loose(req.kind.as_deref().unwrap_or("cron"));
    let script_path = req
        .script_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let workflow_slug = req
        .workflow_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    if kind == CronKind::Script && script_path.is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "script_path is required for script cron jobs"})),
        )
            .into_response();
    }
    if kind == CronKind::Workflow && workflow_slug.is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "workflow_slug is required for workflow cron jobs"})),
        )
            .into_response();
    }
    let next = parsed.find_next_occurrence(&Utc::now(), false).ok();
    let job = CronJob {
        id: new_id(),
        name: req.name,
        cron_expr: req.cron_expr,
        kind,
        prompt: req.prompt,
        script_path,
        workflow_slug,
        target_channel: req.target_channel.unwrap_or_else(|| "webui".into()),
        target_chat_id: None,
        target_thread_id: None,
        enabled: true,
        next_run_at: next,
        last_run_at: None,
        last_status: None,
    };
    match state.runtime.store.upsert_cron_job(&job) {
        Ok(()) => {
            state.runtime.notify_cron_updated();
            Json(job).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UpdateCronReq {
    name: Option<String>,
    cron_expr: Option<String>,
    kind: Option<String>,
    prompt: Option<String>,
    script_path: Option<String>,
    workflow_slug: Option<String>,
    enabled: Option<bool>,
}

pub async fn api_update_cron(
    State(state): State<WebState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateCronReq>,
) -> Response {
    let Some(mut job) = state.runtime.store.get_cron_job(&id).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": format!("cron job `{id}` not found")})),
        )
            .into_response();
    };
    if let Some(n) = req.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        job.name = n.to_string();
    }
    if let Some(expr) = req.cron_expr.as_deref() {
        match Cron::new(expr).parse() {
            Ok(parsed) => {
                job.cron_expr = expr.to_string();
                job.next_run_at = parsed.find_next_occurrence(&Utc::now(), false).ok();
            }
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": format!("Invalid cron expression: {e}")})),
                )
                    .into_response()
            }
        }
    }
    if let Some(k) = req.kind.as_deref() {
        job.kind = CronKind::from_str_loose(k);
    }
    if let Some(p) = req.prompt {
        job.prompt = p;
    }
    if let Some(sp) = req.script_path {
        let trimmed = sp.trim();
        job.script_path = match trimmed.is_empty() {
            true => None,
            false => Some(trimmed.to_string()),
        };
    }
    if let Some(wf) = req.workflow_slug {
        let trimmed = wf.trim();
        job.workflow_slug = match trimmed.is_empty() {
            true => None,
            false => Some(trimmed.to_string()),
        };
    }
    if let Some(en) = req.enabled {
        job.enabled = en;
    }
    match state.runtime.store.upsert_cron_job(&job) {
        Ok(()) => {
            state.runtime.notify_cron_updated();
            Json(job).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_run_cron_now(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.trigger_cron_job_now(&id).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_delete_cron(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    match state.runtime.store.delete_cron_job(&id) {
        Ok(ok) => {
            state.runtime.notify_cron_updated();
            Json(json!({"deleted": ok})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_telemetry(State(state): State<WebState>) -> Response {
    Json(state.runtime.telemetry()).into_response()
}

/// Bounded iterative directory byte counter (stack-based, zero recursion, zero symlinks, capped work).
fn measure_dir_bounded(root: &std::path::Path, max_depth: usize, max_entries: usize) -> (u64, u64) {
    if !root.exists() {
        return (0, 0);
    }
    if root.is_file() {
        let len = std::fs::metadata(root).map(|m| m.len()).unwrap_or(0);
        return (len, 1);
    }
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut visited = 0usize;

    while let Some((dir, depth)) = stack.pop() {
        if depth > max_depth || visited >= max_entries {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            visited += 1;
            if visited > max_entries {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_file() {
                if let Ok(meta) = entry.metadata() {
                    bytes = bytes.saturating_add(meta.len());
                    files += 1;
                }
            } else if ft.is_dir() && depth < max_depth {
                stack.push((entry.path(), depth + 1));
            }
        }
    }
    (bytes, files)
}

pub async fn api_dashboard(State(state): State<WebState>) -> Response {

    let cfg = state.runtime.config();
    let telemetry = state.runtime.telemetry();
    let vault = state.runtime.vault.stats();
    let mut metrics = state.runtime.store.dashboard_db_metrics(365).unwrap_or_default();

    let snap = state.runtime.snapshots.load_snapshot().ok();
    if let Some(s) = &snap {
        metrics.counts.skills_total = s.skills.len() as u64;
        metrics.counts.skills_enabled = s.skills.iter().filter(|k| k.enabled).count() as u64;
    }
    metrics.counts.mcp_servers = state.runtime.mcp_clients.list_status().await.len() as u64;

    let data_dir = cfg.resolved_data_dir();
    let hub_dir = cfg.resolved_hub_dir();
    let logs_dir = state.runtime.log_sink.logs_dir().to_path_buf();
    let (db_bytes, db_files) = state.runtime.store.db_total_size_bytes();

    let storage_specs: [(&'static str, &'static str, std::path::PathBuf); 5] = [
        ("logs", "Flight Recorder Logs", logs_dir),
        ("checkpoints", "Checkpoints & Blobs", data_dir.join("checkpoints")),
        ("artifacts", "Spilled Artifacts", data_dir.join("artifacts")),
        ("skills", "Skills & Playbooks", data_dir.join("skills")),
        ("hub", "Zenko Hub Creations", hub_dir),
    ];

    let mut storage = vec![
        StorageSlice {
            id: "sqlite_db".into(),
            label: "SQLite Database (WAL)".into(),
            path: state.runtime.store.db_path().display().to_string(),
            bytes: db_bytes,
            files: db_files,
        },
        StorageSlice {
            id: "zenko_vault".into(),
            label: "Zenko Vault (ChaCha20)".into(),
            path: vault.path.clone(),
            bytes: vault.size_bytes,
            files: if vault.exists { 2 } else { 0 },
        },
    ];

    let scanned_slices = tokio::task::spawn_blocking(move || {
        let mut out = Vec::with_capacity(storage_specs.len() + 1);
        for (id, label, path) in storage_specs {
            let (bytes, files) = measure_dir_bounded(&path, 4, 8_000);
            out.push(StorageSlice {
                id: id.into(),
                label: label.into(),
                path: path.display().to_string(),
                bytes,
                files,
            });
        }
        // Also include top-level markdown memory snapshots (SOUL.md, USER.md, MEMORY.md, ZENKO.md)
        let mut md_bytes = 0u64;
        let mut md_files = 0u64;
        for name in ["SOUL.md", "USER.md", "MEMORY.md", "ZENKO.md"] {
            if let Ok(meta) = std::fs::metadata(data_dir.join(name)) {
                md_bytes = md_bytes.saturating_add(meta.len());
                md_files += 1;
            }
        }
        out.push(StorageSlice {
            id: "memory_docs".into(),
            label: "Prompt & Memory Docs".into(),
            path: data_dir.display().to_string(),
            bytes: md_bytes,
            files: md_files,
        });
        out
    })
    .await
    .unwrap_or_default();
    storage.extend(scanned_slices);

    let total_storage_bytes: u64 = storage.iter().map(|s| s.bytes).sum();

    Json(DashboardAnalytics {
        telemetry,
        vault,
        counts: metrics.counts,
        total_storage_bytes,
        storage,
        daily_activity: metrics.daily_activity,
        top_tools: metrics.top_tools,
        top_models: metrics.top_models,
        channels: metrics.channels,
        streak_days: metrics.streak_days,
        active_days: metrics.active_days,
        total_tokens: metrics.total_tokens,
        total_cache_read_tokens: metrics.total_cache_read_tokens,
        generated_at: Utc::now(),
    })
    .into_response()
}

pub async fn api_logs(
    State(state): State<WebState>,
    Query(mut filter): Query<LogFilter>,
) -> Response {
    if filter.limit.is_none() {
        filter.limit = Some(200);
    }
    let rows = match state.runtime.store.query_logs(&filter) {
        Ok(list) if !list.is_empty() => list,
        Ok(_) => state
            .runtime
            .logs
            .recent(filter.limit.unwrap_or(200))
            .into_iter()
            .filter(|e| filter.matches(e))
            .collect(),
        Err(_) => state
            .runtime
            .logs
            .recent(filter.limit.unwrap_or(200))
            .into_iter()
            .filter(|e| filter.matches(e))
            .collect(),
    };
    Json(rows).into_response()
}

// ─── Unified `zenko://` Context FS, Hierarchical Retrieval & Consolidation ────

#[derive(Deserialize, Default)]
pub struct ContextBrowseQuery {
    uri: Option<String>,
    tier: Option<String>,
}

pub async fn api_context_browse(
    State(state): State<WebState>,
    Query(q): Query<ContextBrowseQuery>,
) -> Response {
    let uri = q
        .uri
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(zenko_core::CONTEXT_URI_SCHEME);
    let tier = q
        .tier
        .as_deref()
        .and_then(zenko_core::ContextTier::parse)
        .unwrap_or(zenko_core::ContextTier::L1);
    match state.runtime.browse_context_uri(uri, tier) {
        Ok(node) => Json(node).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ContextRetrieveQuery {
    q: Option<String>,
    scope: Option<String>,
    mode: Option<String>,
    limit: Option<usize>,
}

pub async fn api_context_retrieve(
    State(state): State<WebState>,
    Query(q): Query<ContextRetrieveQuery>,
) -> Response {
    let query = q.q.unwrap_or_default();
    let scope = q
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(zenko_core::CONTEXT_URI_SCHEME);
    let mode = q
        .mode
        .as_deref()
        .map(zenko_core::ContextRetrieveMode::parse)
        .unwrap_or(zenko_core::ContextRetrieveMode::Quick);
    let limit = q.limit.unwrap_or(zenko_core::CONTEXT_RETRIEVE_DEFAULT_LIMIT);
    match state
        .runtime
        .retrieve_context_hierarchical(&query, scope, mode, limit)
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ContextManifestQuery {
    scope: Option<String>,
    focus: Option<String>,
    max_tokens: Option<usize>,
}

pub async fn api_context_manifest(
    State(state): State<WebState>,
    Query(q): Query<ContextManifestQuery>,
) -> Response {
    let scope = q
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(zenko_core::CONTEXT_URI_SCHEME);
    let max_tokens = q
        .max_tokens
        .unwrap_or(zenko_core::CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS);
    match state
        .runtime
        .build_context_manifest(scope, q.focus.as_deref(), max_tokens)
    {
        Ok(manifest) => Json(manifest).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ContextAliasesQuery {
    uri: Option<String>,
    limit: Option<usize>,
}

pub async fn api_context_aliases(
    State(state): State<WebState>,
    Query(q): Query<ContextAliasesQuery>,
) -> Response {
    let limit = q
        .limit
        .unwrap_or(zenko_core::CONTEXT_ALIAS_DEFAULT_LIMIT);
    match state.runtime.list_context_aliases(q.uri.as_deref(), limit) {
        Ok(aliases) => Json(json!({ "aliases": aliases })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UpsertContextAliasReq {
    alias_uri: String,
    canonical_uri: String,
    #[serde(default)]
    reason: Option<String>,
}

pub async fn api_upsert_context_alias(
    State(state): State<WebState>,
    Json(req): Json<UpsertContextAliasReq>,
) -> Response {
    let reason = req.reason.as_deref().unwrap_or("");
    match state
        .runtime
        .upsert_context_alias(&req.alias_uri, &req.canonical_uri, reason)
    {
        Ok(alias) => Json(json!({ "alias": alias })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ContextOutcomesQuery {
    limit: Option<usize>,
}

pub async fn api_context_outcomes(
    State(state): State<WebState>,
    Query(q): Query<ContextOutcomesQuery>,
) -> Response {
    let limit = q
        .limit
        .unwrap_or(zenko_core::CONTEXT_OUTCOME_DEFAULT_LIMIT);
    match state.runtime.list_context_outcomes(limit) {
        Ok(outcomes) => Json(json!({ "outcomes": outcomes })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_list_workflows(State(state): State<WebState>) -> Response {
    match state.runtime.list_workflows(None) {
        Ok(workflows) => Json(json!({ "workflows": workflows })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_get_workflow(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.get_workflow(None, &slug) {
        Ok(Some((workflow, telemetry))) => {
            Json(json!({ "workflow": workflow, "telemetry": telemetry })).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("workflow `{slug}` not found") })),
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
pub struct SaveWorkflowReq {
    workflow: zenko_core::WorkflowSpec,
    #[serde(default)]
    workspace_scope: bool,
}

pub async fn api_save_workflow(
    State(state): State<WebState>,
    Json(req): Json<SaveWorkflowReq>,
) -> Response {
    match state
        .runtime
        .save_workflow(None, req.workflow, req.workspace_scope)
    {
        Ok(saved) => Json(json!({ "workflow": saved })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_patch_workflow(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(patch): Json<zenko_core::WorkflowPatchSpec>,
) -> Response {
    let status_only = patch.status.is_some()
        && patch.name.is_none()
        && patch.description.is_none()
        && patch.triggers.is_none()
        && patch.add_triggers.is_empty()
        && patch.remove_triggers.is_empty()
        && patch.auto_checkpoint.is_none()
        && patch.rollback_on_failure.is_none()
        && patch.upsert_stages.is_empty()
        && patch.remove_stage_ids.is_empty();
    match (status_only, patch.status) {
        (true, Some(status)) => match state.runtime.set_workflow_status(None, &slug, status) {
            Ok(wf) => Json(json!({ "workflow": wf, "snapshot": null })).into_response(),
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response(),
        },
        _ => match state.runtime.patch_workflow(None, &slug, patch) {
            Ok((wf, snap)) => Json(json!({ "workflow": wf, "snapshot": snap })).into_response(),
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response(),
        },
    }
}

#[derive(Deserialize, Default)]
pub struct WorkflowSnapshotsQuery {
    slug: Option<String>,
}

pub async fn api_list_workflow_snapshots(
    State(state): State<WebState>,
    Query(q): Query<WorkflowSnapshotsQuery>,
) -> Response {
    match state.runtime.list_workflow_snapshots(q.slug.as_deref()) {
        Ok(snapshots) => Json(json!({ "snapshots": snapshots })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_list_workflow_snapshots_for_slug(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.list_workflow_snapshots(Some(&slug)) {
        Ok(snapshots) => Json(json!({ "snapshots": snapshots })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct WorkflowRollbackReq {
    snapshot_id: String,
}

pub async fn api_rollback_workflow(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<WorkflowRollbackReq>,
) -> Response {
    if let Ok(snaps) = state.runtime.list_workflow_snapshots(Some(&slug))
        && !snaps.iter().any(|s| s.id == req.snapshot_id)
    {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": format!("snapshot `{}` not found for workflow `{slug}`", req.snapshot_id)
            })),
        )
            .into_response();
    }
    match state.runtime.rollback_workflow(None, &req.snapshot_id) {
        Ok(wf) => Json(json!({ "ok": true, "workflow": wf })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_approve_workflow(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.approve_workflow(None, &slug) {
        Ok(wf) => Json(json!({ "workflow": wf })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_delete_workflow(
    State(state): State<WebState>,
    Path(slug): Path<String>,
) -> Response {
    match state.runtime.delete_workflow(None, &slug) {
        Ok(deleted) => Json(json!({ "deleted": deleted })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct RunWorkflowReq {
    goal: Option<String>,
    session_id: Option<String>,
    resume_run_id: Option<String>,
}

pub async fn api_run_workflow(
    State(state): State<WebState>,
    Path(slug): Path<String>,
    Json(req): Json<RunWorkflowReq>,
) -> Response {
    match state
        .runtime
        .run_workflow(
            &slug,
            req.goal.as_deref(),
            req.session_id.as_deref(),
            None,
            req.resume_run_id.as_deref(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await
    {
        Ok(run) => Json(json!({ "run": run })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct WorkflowRunsQuery {
    slug: Option<String>,
    limit: Option<usize>,
}

pub async fn api_list_workflow_runs(
    State(state): State<WebState>,
    Query(q): Query<WorkflowRunsQuery>,
) -> Response {
    let limit = q
        .limit
        .unwrap_or(zenko_core::WORKFLOW_RUN_DEFAULT_LIMIT);
    match state.runtime.list_workflow_runs(q.slug.as_deref(), limit) {
        Ok(runs) => Json(json!({ "runs": runs })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ModelReliabilityQuery {
    limit: Option<usize>,
}

pub async fn api_model_reliability(
    State(state): State<WebState>,
    Query(q): Query<ModelReliabilityQuery>,
) -> Response {
    let limit = q
        .limit
        .unwrap_or(zenko_core::MODEL_RELIABILITY_DEFAULT_LIMIT);
    match state.runtime.list_model_reliability(limit) {
        Ok(models) => Json(json!({ "models": models })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct EvalRunQuery {
    limit: Option<usize>,
}

pub async fn api_eval_run(
    State(state): State<WebState>,
    Query(q): Query<EvalRunQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(zenko_core::EVAL_DEFAULT_CASE_LIMIT);
    match state.runtime.run_self_improvement_eval(None, limit) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct AuditRunQuery {
    workspace: Option<String>,
    format: Option<String>,
}

pub async fn api_audit_chain(State(state): State<WebState>) -> Response {
    let report = state.runtime.security_audit.verify();
    let recent = state.runtime.security_audit.recent(50);
    Json(json!({
        "report": report,
        "recent": recent,
    }))
    .into_response()
}

pub async fn api_get_traces(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config().telemetry;
    let stats = state
        .runtime
        .otlp
        .stats(!cfg.otlp_endpoint.trim().is_empty());
    let otlp = state.runtime.otlp.to_otlp_json();
    Json(json!({
        "enabled": cfg.enabled,
        "stats": stats,
        "otlp": otlp,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct FlushTracesReq {
    #[serde(default)]
    endpoint: Option<String>,
}

pub async fn api_flush_traces(
    State(state): State<WebState>,
    body: Option<Json<FlushTracesReq>>,
) -> Response {
    let ep = body.and_then(|b| b.0.endpoint);
    let report = state.runtime.flush_otlp_traces(ep.as_deref()).await;
    let status = match report.ok {
        true => StatusCode::OK,
        false => StatusCode::BAD_GATEWAY,
    };
    (status, Json(report)).into_response()
}

pub async fn api_list_utcp_sources(State(state): State<WebState>) -> Response {
    let configured = state.runtime.config().utcp_sources;
    let statuses = state.runtime.utcp_clients.list_status();
    Json(json!({
        "configured": configured,
        "statuses": statuses,
    }))
    .into_response()
}

pub async fn api_resync_utcp_sources(State(state): State<WebState>) -> Response {
    let summaries = state.runtime.sync_all_utcp_sources().await;
    let statuses = state.runtime.utcp_clients.list_status();
    Json(json!({
        "summaries": summaries,
        "statuses": statuses,
    }))
    .into_response()
}

pub async fn api_audit_run(
    State(state): State<WebState>,
    Query(q): Query<AuditRunQuery>,
) -> Response {
    let format = match q.format.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => zenko_core::AuditOutputFormat::Json,
        Some(raw) => match zenko_core::AuditOutputFormat::parse_loose(raw) {
            Some(fmt) => fmt,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": format!(
                            "invalid `format` query value `{raw}` (expected: json | sarif)"
                        )
                    })),
                )
                    .into_response();
            }
        },
    };
    let ws = q
        .workspace
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from);
    match state.runtime.run_harness_audit(ws.as_deref()) {
        Ok(report) => match format {
            zenko_core::AuditOutputFormat::Sarif => {
                let sarif = zenko_runtime::render_harness_audit_sarif(&report);
                match serde_json::to_string_pretty(&sarif) {
                    Ok(body) => (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, zenko_core::SARIF_CONTENT_TYPE.to_string()),
                            (
                                header::CONTENT_DISPOSITION,
                                format!(
                                    "attachment; filename=\"{}\"",
                                    zenko_core::SARIF_DEFAULT_FILENAME
                                ),
                            ),
                        ],
                        body,
                    )
                        .into_response(),
                    Err(e) => (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": e.to_string() })),
                    )
                        .into_response(),
                }
            }
            zenko_core::AuditOutputFormat::Json | zenko_core::AuditOutputFormat::Text => {
                Json(report).into_response()
            }
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_export_pack(
    State(state): State<WebState>,
    body: Option<Json<zenko_core::CapabilityPackExportRequest>>,
) -> Response {
    let req = body.map(|b| b.0).unwrap_or_default();
    match state.runtime.export_capability_pack(None, &req) {
        Ok(pack) => Json(pack).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct ImportPackReq {
    pack: zenko_core::CapabilityPack,
    #[serde(default)]
    workspace_scope: bool,
    #[serde(default)]
    activate: bool,
}

pub async fn api_import_pack(
    State(state): State<WebState>,
    Json(req): Json<ImportPackReq>,
) -> Response {
    match state
        .runtime
        .import_capability_pack(None, &req.pack, req.workspace_scope, req.activate)
    {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_recommend_packs(State(state): State<WebState>) -> Response {
    Json(state.runtime.recommend_starter_packs(None)).into_response()
}

pub async fn api_install_starter_pack(
    State(state): State<WebState>,
    Json(req): Json<zenko_core::StarterPackInstallRequest>,
) -> Response {
    match state.runtime.install_starter_pack(None, &req) {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ContextRelationsQuery {
    uri: Option<String>,
    limit: Option<usize>,
}

pub async fn api_context_relations(
    State(state): State<WebState>,
    Query(q): Query<ContextRelationsQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(zenko_core::CONTEXT_RELATION_MAX_PER_URI);
    match state
        .runtime
        .list_context_relations(q.uri.as_deref(), limit)
    {
        Ok(relations) => Json(json!({ "relations": relations })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct LinkContextRelationReq {
    from_uri: String,
    to_uri: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    weight: Option<f64>,
}

pub async fn api_link_context_relation(
    State(state): State<WebState>,
    Json(req): Json<LinkContextRelationReq>,
) -> Response {
    let kind = req
        .kind
        .as_deref()
        .map(zenko_core::ContextRelationKind::parse)
        .unwrap_or(zenko_core::ContextRelationKind::RelatedTo);
    let reason = req.reason.as_deref().unwrap_or("");
    match state
        .runtime
        .link_context_relation(&req.from_uri, &req.to_uri, kind, reason, req.weight)
    {
        Ok(relation) => Json(json!({ "relation": relation })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UnlinkContextRelationReq {
    from_uri: String,
    to_uri: String,
    #[serde(default)]
    kind: Option<String>,
}

pub async fn api_unlink_context_relation(
    State(state): State<WebState>,
    Json(req): Json<UnlinkContextRelationReq>,
) -> Response {
    let kind = req
        .kind
        .as_deref()
        .map(zenko_core::ContextRelationKind::parse);
    match state
        .runtime
        .unlink_context_relation(&req.from_uri, &req.to_uri, kind)
    {
        Ok(removed) => Json(json!({ "removed": removed })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct ForgetSemanticReq {
    query: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    dry_run: bool,
}

pub async fn api_forget_semantic(
    State(state): State<WebState>,
    Json(req): Json<ForgetSemanticReq>,
) -> Response {
    let sid = req.session_id.as_deref().unwrap_or("webui");
    match state
        .runtime
        .forget_semantic(sid, &req.query, &req.reason, req.dry_run)
        .await
    {
        Ok(receipt) => Json(receipt).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ConsolidateMemoriesReq {
    scope: Option<String>,
    #[serde(default)]
    dry_run: bool,
}

pub async fn api_consolidate_memories(
    State(state): State<WebState>,
    body: Option<Json<ConsolidateMemoriesReq>>,
) -> Response {
    let req = body.map(|b| b.0).unwrap_or_default();
    match state
        .runtime
        .consolidate_memories(req.scope.as_deref(), req.dry_run)
    {
        Ok(report) => Json(report).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ── Host Environment Registry (`zenko://host/`) ────────────────────────────────

pub async fn api_get_host(State(state): State<WebState>) -> Response {
    match state.runtime.host_snapshot(true) {
        Ok(snap) => Json(snap).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_refresh_host(State(state): State<WebState>) -> Response {
    match state.runtime.refresh_host_environment() {
        Ok(snap) => Json(snap).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct BookmarkHostDirReq {
    alias: String,
    path: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    trust_tier: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

pub async fn api_bookmark_host_dir(
    State(state): State<WebState>,
    Json(req): Json<BookmarkHostDirReq>,
) -> Response {
    let trust = req
        .trust_tier
        .as_deref()
        .map(zenko_core::HostDirTrustTier::parse)
        .unwrap_or(zenko_core::HostDirTrustTier::ReadWrite);
    match state.runtime.bookmark_host_dir(
        &req.alias,
        &req.path,
        req.category.as_deref().unwrap_or("custom"),
        req.tags,
        trust,
        zenko_core::HostDirSource::User,
        req.description.as_deref().unwrap_or(""),
    ) {
        Ok(dir) => Json(json!({ "dir": dir })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_delete_host_dir(
    State(state): State<WebState>,
    axum::extract::Path(alias): axum::extract::Path<String>,
) -> Response {
    match state.runtime.store.delete_host_dir(&alias) {
        Ok(deleted) => Json(json!({ "alias": alias, "deleted": deleted })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct PinHostAppReq {
    app_id: String,
    #[serde(default = "default_pin_true")]
    pinned: bool,
    #[serde(default)]
    category: Option<String>,
}

fn default_pin_true() -> bool {
    true
}

pub async fn api_pin_host_app(
    State(state): State<WebState>,
    Json(req): Json<PinHostAppReq>,
) -> Response {
    let cat = req
        .category
        .as_deref()
        .map(zenko_core::HostAppCategory::parse);
    match state
        .runtime
        .store
        .pin_host_app(&req.app_id, req.pinned, cat)
    {
        Ok(Some(app)) => Json(json!({ "app": app })).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("host app `{}` not found", req.app_id) })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_delete_host_pattern(
    State(state): State<WebState>,
    axum::extract::Path(intent): axum::extract::Path<String>,
) -> Response {
    match state.runtime.store.delete_host_app_pattern(&intent) {
        Ok(deleted) => Json(json!({ "intent_key": intent, "deleted": deleted })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

