use super::*;

fn is_failover_eligible_error(err: &ZenkoError) -> bool {
    if matches!(err, ZenkoError::Cancelled) || is_provider_context_overflow_error(err) {
        return false;
    }
    let lower = err.to_string().to_ascii_lowercase();
    zenko_core::PROVIDER_FAILOVER_TOKENS
        .iter()
        .any(|tok| lower.contains(tok))
}

fn is_ttfb_timeout_error(err: &ZenkoError) -> bool {
    if matches!(err, ZenkoError::Cancelled) {
        return false;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("timed out") || lower.contains("timeout")
}

fn is_route_excluded(
    excluded: &[(String, String)],
    provider_id: &str,
    model_id: &str,
) -> bool {
    excluded.iter().any(|(p, m)| {
        p.eq_ignore_ascii_case(provider_id) && m.eq_ignore_ascii_case(model_id)
    })
}

struct RoutedChatStream {
    stream: zenko_core::DeltaStream,
    provider_id: String,
    model_id: String,
}

impl AgentRuntime {
    fn has_alternate_route(
        &self,
        cfg: &ZenkoConfig,
        active_provider_id: &str,
        primary_provider_id: &str,
        primary_model: &str,
        excluded_routes: &[(String, String)],
        candidate_exclude_provider: &str,
        candidate_exclude_model: &str,
    ) -> bool {
        let would_exclude = |p: &str, m: &str| {
            is_route_excluded(excluded_routes, p, m)
                || (p.eq_ignore_ascii_case(candidate_exclude_provider)
                    && m.eq_ignore_ascii_case(candidate_exclude_model))
        };
        if !would_exclude(primary_provider_id, primary_model) {
            return true;
        }
        cfg.provider.fallbacks.iter().any(|raw_entry| {
            let Some((target_desc, target_model)) =
                zenko_core::parse_fallback_route(raw_entry, active_provider_id)
            else {
                return false;
            };
            if would_exclude(target_desc.id, target_model) {
                return false;
            }
            if !target_desc.requires_api_key {
                return true;
            }
            self.vault
                .get(target_desc.vault_secret_key)
                .ok()
                .flatten()
                .is_some_and(|k| !k.trim().is_empty())
        })
    }

    /// Streams a completion using the primary provider, automatically walking configured
    /// `cfg.provider.fallbacks` (both same-provider models and cross-provider `provider::model`
    /// routes) when a rate-limit, billing, capacity, or transient upstream error occurs, while
    /// skipping any `(provider_id, model_id)` pairs temporarily circuit-broken in `excluded_routes`.
    /// Returns the live stream together with the exact `(provider_id, model_id)` that served it.
    async fn stream_chat_with_fallbacks_excluding(
        &self,
        cfg: &ZenkoConfig,
        req: ChatRequest,
        cancel: CancellationToken,
        session_id: &str,
        tier: zenko_core::ExecutionTier,
        excluded_routes: &mut Vec<(String, String)>,
    ) -> Result<RoutedChatStream> {
        let active_provider_id = cfg.provider.kind.as_str();
        let (primary_provider_id, primary_model, cross_provider_desc) =
            match zenko_core::parse_fallback_route(&req.model, active_provider_id) {
                Some((target_desc, target_model))
                    if !target_desc.id.eq_ignore_ascii_case(active_provider_id) =>
                {
                    (target_desc.id, target_model.to_string(), Some(target_desc))
                }
                Some((_, target_model)) if target_model != req.model => {
                    (active_provider_id, target_model.to_string(), None)
                }
                _ => (active_provider_id, req.model.clone(), None),
            };

        let primary_excluded = is_route_excluded(excluded_routes, primary_provider_id, &primary_model);
        let primary_err = if primary_excluded {
            ZenkoError::Provider(format!(
                "stream read error: route {primary_provider_id}::{primary_model} temporarily bypassed after repeated mid-stream drops"
            ))
        } else {
            let primary_res = match cross_provider_desc {
                Some(target_desc) => {
                    let target_key = self.vault.get(target_desc.vault_secret_key).ok().flatten();
                    let mut routed_req = req.clone();
                    routed_req.model = primary_model.clone();
                    routed_req.fallbacks.clear();
                    self.provider
                        .stream_chat_for_provider(
                            target_desc.id,
                            None,
                            target_key,
                            routed_req,
                            cancel.clone(),
                        )
                        .await
                }
                None if primary_model != req.model => {
                    let mut clean_req = req.clone();
                    clean_req.model = primary_model.clone();
                    self.provider.stream_chat(clean_req, cancel.clone()).await
                }
                None => self.provider.stream_chat(req.clone(), cancel.clone()).await,
            };
            match primary_res {
                Ok(stream) => {
                    return Ok(RoutedChatStream {
                        stream,
                        provider_id: primary_provider_id.to_string(),
                        model_id: primary_model,
                    });
                }
                Err(err) => err,
            }
        };

        if cfg.provider.fallbacks.is_empty()
            || (!primary_excluded && !is_failover_eligible_error(&primary_err))
        {
            return Err(primary_err);
        }

        let req_has_images = req.messages.iter().any(|m| !m.images.is_empty());
        // Pass 1 preserves multimodal image payloads so vision-capable fallbacks are always tried
        // before falling back to a blind text-only route (Pass 2) when images are attached.
        let vision_passes: &[bool] = match req_has_images {
            true => &[true, false],
            false => &[false],
        };
        let mut tried = 0usize;
        let mut newly_timed_out: Vec<(String, String)> = Vec::new();
        if !primary_excluded && is_ttfb_timeout_error(&primary_err) {
            newly_timed_out.push((primary_provider_id.to_string(), primary_model.clone()));
        }

        for &preserve_vision in vision_passes {
            for raw_entry in &cfg.provider.fallbacks {
                if cancel.is_cancelled() {
                    return Err(ZenkoError::Cancelled);
                }
                let Some((target_desc, target_model)) =
                    zenko_core::parse_fallback_route(raw_entry, active_provider_id)
                else {
                    continue;
                };
                let same_provider = target_desc.id.eq_ignore_ascii_case(active_provider_id);
                if (target_desc.id.eq_ignore_ascii_case(primary_provider_id)
                    && target_model.eq_ignore_ascii_case(&primary_model))
                    || is_route_excluded(excluded_routes, target_desc.id, target_model)
                    || is_route_excluded(&newly_timed_out, target_desc.id, target_model)
                {
                    continue;
                }

                let target_key = match self.vault.get(target_desc.vault_secret_key) {
                    Ok(k) => k,
                    Err(_) => None,
                };
                let key_missing = target_key
                    .as_deref()
                    .map(|k| k.trim().is_empty())
                    .unwrap_or(true);
                if target_desc.requires_api_key && key_missing {
                    continue;
                }

                let target_base = match same_provider && !cfg.provider.base_url.trim().is_empty() {
                    true => Some(cfg.provider.base_url.as_str()),
                    false => None,
                };
                let mut fb_req = req.clone();
                fb_req.model = target_model.to_string();
                fb_req.fallbacks.clear();
                fb_req.preserve_vision_payload = preserve_vision;
                tried += 1;

                match self
                    .provider
                    .stream_chat_for_provider(
                        target_desc.id,
                        target_base,
                        target_key,
                        fb_req,
                        cancel.clone(),
                    )
                    .await
                {
                    Ok(stream) => {
                        for (p, m) in newly_timed_out {
                            if !is_route_excluded(excluded_routes, &p, &m) {
                                excluded_routes.push((p, m));
                            }
                        }
                        self.emit(AgentEvent::OrchestratorUpdated {
                            session_id: session_id.to_string(),
                            stage: zenko_core::ORCH_STAGE_FALLBACK_ROUTED.into(),
                            tier,
                            detail: format!(
                                "Failover routed to {} · {} after primary error ({})",
                                target_desc.label,
                                target_model,
                                primary_err
                                    .to_string()
                                    .lines()
                                    .next()
                                    .unwrap_or("provider error")
                                    .chars()
                                    .take(120)
                                    .collect::<String>()
                            ),
                            model: Some(target_model.to_string()),
                        });
                        return Ok(RoutedChatStream {
                            stream,
                            provider_id: target_desc.id.to_string(),
                            model_id: target_model.to_string(),
                        });
                    }
                    Err(ZenkoError::Cancelled) => return Err(ZenkoError::Cancelled),
                    Err(fb_err) => {
                        if is_ttfb_timeout_error(&fb_err) {
                            newly_timed_out
                                .push((target_desc.id.to_string(), target_model.to_string()));
                        }
                        continue;
                    }
                }
            }
        }

        match tried {
            0 => Err(primary_err),
            n => Err(ZenkoError::Provider(format!(
                "{primary_err} (also failed {n} fallback route{})",
                if n == 1 { "" } else { "s" }
            ))),
        }
    }

    pub async fn run_turn(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        parent_event_override: Option<Option<String>>,
    ) -> Result<String> {
        let res = self
            .run_turn_with_options(
                session_id,
                user_text,
                TurnOptions {
                    parent_event_override,
                    ..TurnOptions::default()
                },
            )
            .await?;
        Ok(res.reply)
    }

    /// Runs a full streaming ReAct turn with per-session serialization, generational
    /// cancellation safety, context compaction, and optional headless/workspace/mode overrides.
    pub async fn run_turn_with_options(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        opts: TurnOptions,
    ) -> Result<TurnResult> {
        let cfg = self.config();

        if cfg.general.daily_spend_limit_usd > 0.0 {
            let today = self.store.daily_cost_usd().unwrap_or(0.0);
            if today >= cfg.general.daily_spend_limit_usd {
                return Err(ZenkoError::BudgetExceeded(format!(
                    "Daily spend limit (${:.2}) reached (today: ${:.4})",
                    cfg.general.daily_spend_limit_usd, today
                )));
            }
        }

        // Non-destructive concurrency control (algebraic dispatch via `resolve_session_dispatch`):
        // - Auto: Queue during focused foreground work, Steer while managing bg jobs / subagents
        // - Steer: inject guidance mid-flight if a turn is active (otherwise starts normally)
        // - Queue: persist into durable SQLite `session_queue` if busy (auto-runs FIFO on completion)
        // - Interrupt: explicitly cancel active turn and start immediately
        match opts.send_mode {
            SendMode::Interrupt => {
                self.cancel_session(session_id);
            }
            mode => match self.resolve_session_dispatch(session_id, mode) {
                AutoDispatchDecision::Steer => {
                    if self.steer_session(session_id, user_text) {
                        return Ok(TurnResult {
                            session_id: session_id.to_string(),
                            reply: "Steering guidance queued for active turn.".into(),
                            model: cfg.provider.lead_model,
                            usage: UsageStats::default(),
                            tool_calls_count: 0,
                            hit_max_iterations: false,
                            tool_errors: 0,
                            touched_files: Vec::new(),
                        });
                    }
                }
                AutoDispatchDecision::Queue => {
                    let (queued, count) = self.enqueue_session_followup(session_id, user_text)?;
                    return Ok(TurnResult {
                        session_id: session_id.to_string(),
                        reply: format!(
                            "Queued follow-up prompt (#{count}, id={}). It will run automatically after the current turn.",
                            queued.id
                        ),
                        model: cfg.provider.lead_model,
                        usage: UsageStats::default(),
                        tool_calls_count: 0,
                        hit_max_iterations: false,
                        tool_errors: 0,
                        touched_files: Vec::new(),
                    });
                }
                AutoDispatchDecision::StartTurn => {}
            },
        }

        let headless_for_drain = opts.headless_no_wait;
        let result = self
            .run_single_turn(&cfg, session_id, user_text, opts)
            .await;

        if result.is_ok() {
            let has_queued = self
                .store
                .list_queued_followups(session_id)
                .map(|v| !v.is_empty())
                .unwrap_or(false);
            match (has_queued, self.has_job_notices(session_id)) {
                (true, _) => {
                    let rt = self.clone();
                    let sid = session_id.to_string();
                    tokio::spawn(async move {
                        rt.drain_followup_queue(&sid, headless_for_drain).await;
                    });
                }
                (false, true) => {
                    let _ = self.wake_tx.send(session_id.to_string());
                }
                (false, false) => {}
            }
        }

        self.local_runtimes.touch_active();
        result
    }

    async fn drain_followup_queue(self: &Arc<Self>, session_id: &str, headless_no_wait: bool) {
        while let Ok(Some(next_prompt)) = self.store.pop_next_followup(session_id) {
            let remaining = self
                .store
                .list_queued_followups(session_id)
                .map(|v| v.len())
                .unwrap_or(0);
            self.emit(AgentEvent::QueueUpdated {
                session_id: session_id.to_string(),
                queued_count: remaining,
            });
            let cfg = self.config();
            match self
                .run_single_turn(
                    &cfg,
                    session_id,
                    &next_prompt.text,
                    TurnOptions {
                        headless_no_wait,
                        send_mode: SendMode::Queue,
                        ..TurnOptions::default()
                    },
                )
                .await
            {
                Ok(_) => {}
                Err(e) => {
                    warn!(session_id = %session_id, error = %e, "queued follow-up turn failed");
                    break;
                }
            }
        }
        if self.has_job_notices(session_id) {
            let _ = self.wake_tx.send(session_id.to_string());
        }
    }

    async fn run_single_turn(
        self: &Arc<Self>,
        cfg: &ZenkoConfig,
        session_id: &str,
        user_text: &str,
        opts: TurnOptions,
    ) -> Result<TurnResult> {
        let session_lock = self.session_mutex(session_id);
        let _turn_guard = session_lock.lock().await;

        let mut session = self
            .store
            .get_session(session_id)?
            .ok_or_else(|| ZenkoError::NotFound(format!("session {session_id} not found")))?;

        let my_gen = self.turn_seq.fetch_add(1, Ordering::Relaxed);
        let cancel = opts
            .external_cancel
            .as_ref()
            .map(CancellationToken::child_token)
            .unwrap_or_default();
        let demote_bg = Arc::new(Notify::new());
        {
            let mut map = self
                .active_cancels
                .lock()
                .map_err(|_| ZenkoError::Config("cancel lock poisoned".into()))?;
            map.insert(session_id.to_string(), (my_gen, cancel.clone()));
        }
        if let Ok(mut dmap) = self.demote_signals.lock() {
            dmap.insert(session_id.to_string(), (my_gen, demote_bg.clone()));
        }

        let mut turn_checkpoint_id: Option<String> = None;
        let result = Box::pin(self.execute_turn_inner(
            cfg,
            &mut session,
            user_text,
            opts,
            cancel,
            demote_bg,
            &mut turn_checkpoint_id,
        ))
        .await;

        // Always finalize pre-mutation workspace checkpoint regardless of Ok/Err/Cancel so
        // partial mutations never leave `post_ref = None` or break hand-edit detection!
        if let Some(ref cp_id) = turn_checkpoint_id {
            let _ = self
                .checkpoints
                .finalize_checkpoint(&cfg.checkpoints, cp_id)
                .await;
        }

        // Generational cleanup: only remove our own tokens so a newer turn is never clobbered.
        if let Ok(mut map) = self.active_cancels.lock()
            && map.get(session_id).map(|(g, _)| *g) == Some(my_gen) {
                map.remove(session_id);
            }
        if let Ok(mut dmap) = self.demote_signals.lock()
            && dmap.get(session_id).map(|(g, _)| *g) == Some(my_gen) {
                dmap.remove(session_id);
            }

        match &result {
            Ok(_) | Err(ZenkoError::Cancelled) => {
                let _ = self.store.update_session_status(session_id, SessionStatus::Idle);
                self.emit(AgentEvent::SessionUpdated {
                    session_id: session_id.to_string(),
                    status: SessionStatus::Idle,
                    title: None,
                });
            }
            Err(e) => {
                let _ = self.store.update_session_status(session_id, SessionStatus::Error);
                self.emit(AgentEvent::TurnError {
                    session_id: session_id.to_string(),
                    message: e.to_string(),
                });
                self.emit(AgentEvent::SessionUpdated {
                    session_id: session_id.to_string(),
                    status: SessionStatus::Error,
                    title: None,
                });
            }
        }

        self.local_runtimes.touch_active();
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_turn_inner(
        self: &Arc<Self>,
        cfg: &ZenkoConfig,
        session: &mut Session,
        user_text: &str,
        opts: TurnOptions,
        cancel: CancellationToken,
        demote_bg: Arc<Notify>,
        turn_checkpoint_id: &mut Option<String>,
    ) -> Result<TurnResult> {
        let session_id = session.id.clone();
        self.store.update_session_status(&session_id, SessionStatus::Running)?;

        let is_first_turn = session.head_event_id.is_none();
        if is_first_turn {
            let _ = run_hooks(
                &cfg.hooks,
                &cfg.policy,
                HookEvent::SessionStart,
                None,
                json!({ "session_id": session_id, "channel": session.channel }),
            )
            .await;
        }

        let new_title = match is_first_turn
            && (session.title == zenko_core::DEFAULT_SESSION_TITLE
                || session.title == zenko_core::LEGACY_DEFAULT_SESSION_TITLE
                || session.title.starts_with("Session ")
                || session.title == "CLI Session")
        {
            true => {
                let title_seed = match (user_text.trim().is_empty(), opts.attachments.first()) {
                    (true, Some(first)) => format!("Attached: {}", first.name),
                    _ => user_text.to_string(),
                };
                let t = make_session_title(&title_seed);
                self.store.update_session_meta(&session_id, Some(&t), None, None)?;
                session.title = t.clone();
                Some(t)
            }
            false => None,
        };

        self.emit(AgentEvent::SessionUpdated {
            session_id: session_id.clone(),
            status: SessionStatus::Running,
            title: new_title,
        });

        if let Err(reason) = run_hooks(
            &cfg.hooks,
            &cfg.policy,
            HookEvent::UserPromptSubmit,
            None,
            json!({ "session_id": session_id, "text": user_text }),
        )
        .await
        {
            return Err(ZenkoError::PolicyDenied(reason));
        }

        let workspace_dir = opts
            .workspace_override
            .clone()
            .or_else(|| {
                session
                    .workspace_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            })
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let canonical_ws_str = resolve_git_root(&workspace_dir).display().to_string();
        if session.workspace_dir.as_deref() != Some(canonical_ws_str.as_str()) {
            let _ = self.store.set_session_workspace(&session_id, &canonical_ws_str);
            session.workspace_dir = Some(canonical_ws_str);
        }
        let project_scope = project_scope_for_workspace(&workspace_dir);
        let snapshot = self.frozen_snapshot_for_session(&session_id, &workspace_dir, cfg)?;
        if session.frozen_system_hash.is_none() {
            let _ = self
                .store
                .set_session_frozen_hash(&session_id, &snapshot.tier1_hash);
        }

        // Oh My Pi-style abandoned-branch summary when user forks/regenerates from an earlier event
        let mut abandoned_branch_summary: Option<String> = None;
        let parent_for_user = match opts.parent_event_override {
            Some(explicit_parent) => {
                if explicit_parent != session.head_event_id {
                    let old_branch = self
                        .store
                        .get_active_branch(&session_id)
                        .unwrap_or_default();
                    let abandoned_slice: Vec<&SessionEvent> = match explicit_parent.as_deref() {
                        Some(fork_id) => match old_branch.iter().position(|e| e.id == fork_id) {
                            Some(pos) => old_branch[(pos + 1)..].iter().collect(),
                            None => old_branch.iter().collect(),
                        },
                        None => old_branch.iter().collect(),
                    };
                    abandoned_branch_summary = build_abandoned_branch_summary(&abandoned_slice);
                }
                explicit_parent
            }
            None => session.head_event_id.clone(),
        };
        let user_content_json = match opts.attachments.is_empty() {
            true => json!({ "text": user_text }),
            false => json!({ "text": user_text, "attachments": opts.attachments }),
        };
        let user_ev = self.store.append_event(
            &session_id,
            parent_for_user.as_deref(),
            EventRole::User,
            EventKind::Message,
            user_content_json,
            &UsageStats::default(),
        )?;
        let mut head_id = Some(user_ev.id.clone());

        self.emit(AgentEvent::UserMessageAccepted {
            session_id: session_id.clone(),
            event_id: user_ev.id,
            text: user_text.to_string(),
        });

        let effective_permission = opts.permission_override.unwrap_or(session.permission_mode);
        self.reset_session_untrusted_taint(&session_id);
        self.clear_last_search_query(&session_id);
        let initial_branch = self
            .store
            .get_active_branch(&session_id)
            .unwrap_or_default();
        let prior_turn_errors = initial_branch
            .iter()
            .rev()
            .take(8)
            .filter(|ev| {
                ev.role == EventRole::Tool
                    && ev
                        .content_json
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
            })
            .count();

        let cached_models = self.peek_cached_models();
        let sanitized_session_override = orchestrator::router::sanitize_session_model_override(
            cfg,
            session.model_override.as_deref(),
            cached_models.as_deref(),
        );
        if session
            .model_override
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
            && sanitized_session_override.is_none()
        {
            let _ = self
                .store
                .update_session_meta(&session_id, None, Some(None), None);
        }
        let sanitized_opt_override = opts.model_override.as_deref().and_then(|m| {
            match orchestrator::router::is_model_override_foreign_to_active_provider(cfg, m) {
                true => None,
                false => Some(m),
            }
        });

        let mut orch = orchestrator::prepare_turn(
            cfg,
            user_text,
            effective_permission,
            prior_turn_errors,
            sanitized_opt_override,
            sanitized_session_override,
        );

        // Multi-turn plan continuity: hydrate durable SQLite `session_tasks` DAG first
        // (surviving compaction & daemon restarts!), falling back to latest event-branch plan.
        let persisted_tasks = self
            .clarifications
            .list_session_tasks(&session_id)
            .unwrap_or_default();
        if let Some(sqlite_plan) = execution_plan_from_session_tasks(&session.title, &persisted_tasks) {
            if !orchestrator::incomplete_steps(&sqlite_plan).is_empty() {
                orch.guard.hydrate_active_plan(sqlite_plan);
            }
        } else if let Some(carried_plan) = load_latest_active_plan(&initial_branch) {
            orch.guard.hydrate_active_plan(carried_plan);
        }
        // Hydrate latest abandoned-branch rewind summary if the session was just rewound
        let latest_rewind_summary: Option<String> = initial_branch
            .iter()
            .rev()
            .take(3)
            .find_map(|ev| {
                if ev.role == EventRole::System
                    && ev.kind == EventKind::SystemNote
                    && ev.content_json.get("note_kind").and_then(Value::as_str)
                        == Some(NOTE_KIND_REWIND_SUMMARY)
                {
                    ev.content_json
                        .get("summary")
                        .and_then(Value::as_str)
                        .map(String::from)
                } else {
                    None
                }
            });
        // Hydrate session-scoped activated deferred tools & active post-checkpoint JIT DOX rules
        let mut persisted_deferred = self.hydrate_activated_deferred(&session_id, &initial_branch);
        let _ = self.hydrate_loaded_scoped_rules(&session_id, &initial_branch);

        let mut model = match orch.route.as_ref() {
            Some(dec) => dec.model_id.clone(),
            None => self
                .list_models_cached()
                .await
                .ok()
                .and_then(|list| list.into_iter().next().map(|m| m.id))
                .ok_or_else(|| {
                    ZenkoError::Config(
                        "No model selected and live model discovery returned empty. Choose a model in Settings or `zenko setup`.".into(),
                    )
                })?,
        };
        let mut reasoning_effort = orch.reasoning_effort;
        let mut last_orch_stage: String = ORCH_STAGE_TRIAGED.to_string();

        if cfg.orchestrator.enabled {
            let route_tag = orch.route.as_ref().map(|r| r.source).unwrap_or("discovered");
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.clone(),
                stage: ORCH_STAGE_TRIAGED.into(),
                tier: orch.triage.tier,
                detail: format!("{} (route={route_tag})", orch.triage.reason),
                model: Some(model.clone()),
            });
        }

        let (initial_provider_desc, initial_bare_model) = self.resolve_route_target(&model, None);
        let mut last_served_provider = initial_provider_desc.id.to_string();
        let mut last_served_model = initial_bare_model.to_string();
        // Auto-start or switch configured local model launcher (llama.cpp / ollama / custom)
        // before probing metadata or opening the stream.
        if let Some(resolved_id) = self
            .local_runtimes
            .ensure_for_provider_model(cfg, initial_provider_desc.id, initial_bare_model)
            .await?
            && let Some(matched_entry) = cfg
                .provider
                .find_local_runtime(initial_provider_desc.id, initial_bare_model)
        {
            if !matched_entry.base_url.trim().is_empty()
                && matched_entry.base_url.trim() != cfg.provider.base_url.trim()
                && initial_provider_desc.id.eq_ignore_ascii_case(&cfg.provider.kind)
            {
                self.provider.update_provider(
                    Some(initial_provider_desc.id.to_string()),
                    Some(matched_entry.base_url.clone()),
                    None,
                );
            }
            if matched_entry.model_id.trim().is_empty()
                && initial_bare_model.eq_ignore_ascii_case(&matched_entry.id)
            {
                model = match model.contains("::") {
                    true => format!("{}::{resolved_id}", initial_provider_desc.id),
                    false => resolved_id.clone(),
                };
                last_served_model = resolved_id;
            }
        }
        // Hydrate live local server metadata (`/props` n_ctx on llama.cpp, `/api/show` on Ollama)
        // on cold start (<5ms on loopback) so context window & adaptive tool budgets immediately
        // match the real running server without falling back to a stale default.
        let needs_live_local_meta = (initial_provider_desc.is_local_free
            || initial_provider_desc.id == "custom")
            && self
                .resolve_cached_provider_model(initial_provider_desc, &last_served_model)
                .is_none_or(|m| m.context_length.is_none());
        if needs_live_local_meta {
            let _ = self
                .list_models_for(initial_provider_desc.id, None, true)
                .await;
        }
        let mut context_window =
            self.resolve_context_window_for(Some(initial_provider_desc.id), &last_served_model);
        let mut active_max_tokens = self.effective_output_budget_for_effort(
            cfg.provider.max_tokens,
            &model,
            cfg.orchestrator.enabled && orch.triage.tier == zenko_core::ExecutionTier::Orchestrated,
            reasoning_effort,
        );
        let active_role = opts
            .role_id
            .as_deref()
            .or(session.agent_role.as_deref())
            .and_then(find_subagent_role);
        let effective_custom_read_only = opts.custom_read_only.unwrap_or(false);
        let custom_tool_subset: HashSet<String> = opts
            .custom_tool_subset
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let scope_denied_all =
            custom_tool_subset.contains(zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL);
        let freeze_plan_schemas = cfg.context.freeze_tool_schemas
            && active_role.is_none()
            && !effective_custom_read_only;
        let mut session_scope = SessionToolScope {
            role_id: active_role.map(|r| r.id.to_string()),
            active_model: Some(model.clone()),
            permission: effective_permission,
            custom_read_only: effective_custom_read_only,
            freeze_plan_schemas,
            custom_tool_subset: custom_tool_subset.clone(),
            scope_denied_all,
            resource_scope: opts.resource_scope.clone(),
            demoted_tools: BTreeSet::new(),
            availability: ToolAvailabilityContext {
                has_mcp_servers: self.has_configured_mcp_servers(),
                has_skills: !snapshot.skills.is_empty(),
                is_subagent: active_role.is_some(),
                zpowers_enabled: cfg.orchestrator.zpowers.mode != zenko_core::ZPowersMode::Off,
                web_search_enabled: cfg.web_search.enabled,
                browser_enabled: cfg.browser.enabled,
                read_only: effective_custom_read_only
                    || active_role.is_some_and(|r| r.read_only)
                    || (effective_permission == PermissionMode::Plan && !freeze_plan_schemas),
            },
        };
        let repo_scope = project_scope_for_workspace(&workspace_dir);
        let economy_pruned_tools = match cfg.economy.enabled && cfg.economy.auto_tool_prune {
            true => self.store.list_pruned_tools(&repo_scope).unwrap_or_default(),
            false => BTreeSet::new(),
        };
        let live_micro_skills = match cfg.economy.enabled && cfg.economy.auto_micro_skills {
            true => crate::economy::active_micro_skills_for_repo(&self.store, &repo_scope),
            false => Vec::new(),
        };
        let (active_micro_skills, mut delta_micro_skills) =
            self.partition_session_micro_skills(&session_id, live_micro_skills);
        if cfg.economy.enabled
            && cfg.economy.p90_loop_guard
            && let Ok((_, envelope_calls, _)) = self
                .store
                .compute_repo_p90_envelope(&repo_scope, cfg.economy.p90_multiplier)
            && envelope_calls > 0
        {
            orch.guard.set_p90_envelope(envelope_calls);
        }
        let zpowers_sid = self.resolve_zpowers_root_session_id(&session_id);
        let zpowers_ws = match zpowers_sid == session_id {
            true => workspace_dir.clone(),
            false => self.session_workspace_dir(&zpowers_sid),
        };
        let initial_zp_state =
            crate::zpowers::load_state(&zpowers_ws, &zpowers_sid, cfg.orchestrator.zpowers.mode);
        let has_open_tasks = persisted_tasks
            .iter()
            .any(|t| !matches!(t.status, zenko_core::SessionTaskStatus::Done));
        let has_completed_tasks = persisted_tasks
            .iter()
            .any(|t| matches!(t.status, zenko_core::SessionTaskStatus::Done));
        orch.guard.configure_zpowers(
            cfg.orchestrator.zpowers.mode,
            has_open_tasks,
            has_completed_tasks,
            cfg.orchestrator.zpowers.debug_strike_limit,
            zpowers_ws.clone(),
            zpowers_sid.clone(),
            &initial_zp_state,
        );
        let mut economy_trace = crate::economy::TurnEconomyTrace::new(repo_scope.clone());
        economy_trace.injected_skills = active_micro_skills.clone();
        let mut turn_recommended_skills: BTreeSet<String> = BTreeSet::new();
        let mut turn_loaded_skills: BTreeSet<String> = BTreeSet::new();
        let mut turn_tool_errors: u32 = 0;
        let mut turn_tool_error_counts: std::collections::BTreeMap<String, u32> =
            std::collections::BTreeMap::new();
        let mut turn_json_coercions: u32 = 0;
        let mut turn_booster_escalations: u32 = 0;
        let mut turn_failed_tools: BTreeSet<String> = BTreeSet::new();
        let mut case_trace = crate::case_miner::TurnCaseTrace::new();
        let mut workflow_trace = crate::workflow_miner::TurnWorkflowTrace::new();
        let mut adaptive_loop = crate::adaptive_loop::AdaptiveLoopState::new();
        let task_kind = orch.triage.tier.as_str().to_string();
        let active_concise_mode = self.effective_concise_mode(&session_id, cfg, &initial_branch);
        let style_yield = match self.has_explicit_concise_override(&session_id, &initial_branch) {
            true => None,
            false => snapshot.custom_prose_style_source.as_deref(),
        };
        let mut active_minimalism_mode =
            self.effective_minimalism_mode(&session_id, cfg, &initial_branch);
        let mut active_zmode = self.effective_zmode(&session_id, cfg, &initial_branch);
        let is_fresh_or_fast_path_session = abandoned_branch_summary.is_none()
            && latest_rewind_summary.is_none()
            && initial_branch.len() <= zenko_core::CHAT_FAST_PATH_MAX_HISTORY_EVENTS
            && initial_branch.iter().all(|ev| {
                if head_id.as_deref() == Some(ev.id.as_str()) || ev.role == EventRole::System {
                    return true;
                }
                match ev.role {
                    EventRole::User => ev.kind == EventKind::Message,
                    EventRole::Assistant => {
                        ev.kind == EventKind::Message
                            && ev
                                .content_json
                                .get("fast_path")
                                .and_then(Value::as_bool)
                                .unwrap_or(false)
                    }
                    EventRole::Tool | EventRole::System => false,
                }
            });
        let fresh_chat_fast_path = active_role.is_none()
            && opts.output_schema.is_none()
            && !effective_custom_read_only
            && custom_tool_subset.is_empty()
            && !self.tools.prompt_mentions_registered_tool(user_text)
            && crate::orchestrator::triage::is_fresh_conversational_turn(
                user_text,
                &orch.triage,
                effective_permission,
                is_fresh_or_fast_path_session,
                !opts.attachments.is_empty(),
                has_open_tasks,
            );
        let mut booster_profile = crate::adaptive_loop::evaluate_model_booster_profile_for_zmode(
            &self.store,
            &last_served_provider,
            &last_served_model,
            &task_kind,
            context_window,
            active_zmode,
        );
        let initial_local_entry = cfg
            .provider
            .find_local_runtime(&last_served_provider, &last_served_model)
            .cloned();
        let initial_provider_is_local = zenko_core::find_provider(&last_served_provider).is_local_free;
        let effective_local_profile = crate::adaptive_loop::resolve_effective_local_tool_profile(
            opts.local_profile_override,
            initial_local_entry.as_ref(),
            initial_provider_is_local,
            context_window,
            &booster_profile,
            opts.output_schema.is_some(),
        );
        let is_local_compact_mode = matches!(
            effective_local_profile,
            zenko_core::LocalToolProfile::CompactNative
                | zenko_core::LocalToolProfile::CompactTscgGbnf
        );
        let is_tscg_gbnf_mode =
            effective_local_profile == zenko_core::LocalToolProfile::CompactTscgGbnf;
        let mut local_frontier_promoted: BTreeSet<String> = BTreeSet::new();
        let unpruned_eager_specs = self.tools.specs_for_session_filtered(
            cfg.context.deferred_tool_loading,
            &BTreeSet::new(),
            &session_scope.availability,
            |spec| session_scope.permits_spec(spec),
        );
        let mut effective_demoted_tools = match cfg.context.freeze_tool_schemas {
            true => self
                .frozen_tool_demotions_for(&session_id)
                .unwrap_or_else(|| economy_pruned_tools.clone()),
            false => economy_pruned_tools.clone(),
        };
        self.hydrate_session_prefix_cache(&session_id);
        let has_frozen_demotions =
            cfg.context.freeze_tool_schemas && self.frozen_tool_demotions_for(&session_id).is_some();

        if is_local_compact_mode && !fresh_chat_fast_path {
            // Proactive Pre-Turn Goldilocks Ready-Frontier (<1 ms): promotes top task-relevant
            // tools (including deferred tools like `git_tool`, `zstudio`, `cron_tool`) directly
            // into Turn 1 while keeping the Orthogonal Core lean for tight-window local SLMs.
            let world_snapshot = self.snapshot_session_world_state(&session_id);
            let frontier_report = self.tools.select_local_frontier_tools(
                user_text,
                zenko_core::LOCAL_COMPACT_FRONTIER_MAX_TOOLS,
                zenko_core::LOCAL_COMPACT_FRONTIER_MIN_SCORE,
                &session_scope.availability,
                |spec| session_scope.permits_spec(spec),
                &zenko_tools::HybridSearchOverrides::default(),
                &world_snapshot,
            );
            let mut keep_names: BTreeSet<String> = zenko_core::LOCAL_COMPACT_CORE_TOOLS
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            // Only promote genuinely DEFERRED, high-confidence, budget-bounded tools from the
            // Ready Frontier so standard coding turns share a 100% byte-identical core tool prefix
            // and mega-schema suites stay in the compact `<deferred_tools>` catalog on `CompactNative`.
            for spec in &frontier_report.ready_tools {
                if self.tools.is_deferred(&spec.name) {
                    let compressed = zenko_providers::gbnf::compress_tool_spec_for_local(
                        spec,
                        zenko_core::LOCAL_COMPACT_MAX_DESC_CHARS,
                        zenko_core::LOCAL_COMPACT_MAX_PROP_DESC_CHARS,
                    );
                    let est_toks = estimate_tool_specs_tokens(std::slice::from_ref(&compressed));
                    if is_tscg_gbnf_mode
                        || est_toks <= zenko_core::LOCAL_COMPACT_MAX_PROMOTED_TOOL_TOKENS
                    {
                        keep_names.insert(spec.name.clone());
                        local_frontier_promoted.insert(spec.name.clone());
                    }
                }
            }
            for name in &persisted_deferred {
                keep_names.insert(name.clone());
                local_frontier_promoted.insert(name.clone());
            }
            let local_demotions: BTreeSet<String> = unpruned_eager_specs
                .iter()
                .filter(|s| !keep_names.contains(&s.name))
                .map(|s| s.name.clone())
                .collect();
            effective_demoted_tools.extend(local_demotions);
            if !local_frontier_promoted.is_empty() {
                let promoted_vec: Vec<String> = local_frontier_promoted.iter().cloned().collect();
                let _ = self.activate_deferred_tools(&session_id, &promoted_vec);
            }
            last_orch_stage = ORCH_STAGE_MODEL_BOOSTER.to_string();
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.clone(),
                stage: ORCH_STAGE_MODEL_BOOSTER.into(),
                tier: orch.triage.tier,
                detail: format!(
                    "Local Compact Profile `{}` active (core+frontier={} tools, promoted={} deferred)",
                    effective_local_profile.as_str(),
                    keep_names.len(),
                    local_frontier_promoted.len()
                ),
                model: Some(model.clone()),
            });
        } else if cfg.context.deferred_tool_loading && !has_frozen_demotions && !fresh_chat_fast_path {
            let remaining_eager_specs: Vec<ToolSpec> = unpruned_eager_specs
                .iter()
                .filter(|s| !effective_demoted_tools.contains(&s.name))
                .cloned()
                .collect();
            let repo_tool_usage = self
                .store
                .list_repo_tool_usage(&repo_scope)
                .unwrap_or_default();
            let budget_demotions = crate::adaptive_loop::compute_knapsack_tool_demotions_with_usage(
                &remaining_eager_specs,
                &persisted_deferred,
                &repo_tool_usage,
                booster_profile.schema_budget_tokens,
                |spec| estimate_tool_specs_tokens(std::slice::from_ref(spec)),
            );
            let diet_count = budget_demotions.len();
            if diet_count > 0 {
                effective_demoted_tools.extend(budget_demotions);
                last_orch_stage = ORCH_STAGE_MODEL_BOOSTER.to_string();
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: ORCH_STAGE_MODEL_BOOSTER.into(),
                    tier: orch.triage.tier,
                    detail: format!(
                        "{} (budget {} tok: demoted {diet_count} optional tool schema(s) into lossless `tool_search` catalog)",
                        booster_profile
                            .detail
                            .as_deref()
                            .unwrap_or("Goldilocks Tool Budget"),
                        booster_profile.schema_budget_tokens
                    ),
                    model: Some(model.clone()),
                });
            }
            if cfg.context.freeze_tool_schemas {
                self.set_frozen_tool_demotions(&session_id, effective_demoted_tools.clone());
            }
        }
        // Publish active demotions onto `session_scope` BEFORE entering `ActiveSessionScopeGuard`
        // so `tool_search` & `list_toolsets` always discover every budget-demoted tool seamlessly.
        session_scope.demoted_tools = effective_demoted_tools.clone();
        let eager_tool_costs: Vec<(String, u32)> = match fresh_chat_fast_path {
            true => Vec::new(),
            false => unpruned_eager_specs
                .iter()
                .map(|s| {
                    (
                        s.name.clone(),
                        estimate_tool_specs_tokens(std::slice::from_ref(s)) as u32,
                    )
                })
                .collect(),
        };

        let compact_deferred_names = is_local_compact_mode
            || zenko_core::find_zmode(active_zmode).compact_deferred_catalog;
        let deferred_catalog = match cfg.context.deferred_tool_loading && !fresh_chat_fast_path {
            true => self.tools.deferred_catalog_text_with_options(
                &effective_demoted_tools,
                &session_scope.availability,
                compact_deferred_names,
                |spec| session_scope.permits_spec(spec),
            ),
            false => None,
        };
        // Pre-compile compact TSCG signatures & CRANE lazy GBNF grammar for `CompactTscgGbnf` mode.
        let tscg_active_specs: Vec<ToolSpec> = match is_tscg_gbnf_mode && !fresh_chat_fast_path {
            true => self.tools.specs_for_session_with_demotions(
                cfg.context.deferred_tool_loading,
                &local_frontier_promoted,
                &effective_demoted_tools,
                &session_scope.availability,
                |spec| session_scope.permits_spec(spec),
            ),
            false => Vec::new(),
        };
        let tscg_compiled_block: Option<String> = match tscg_active_specs.is_empty() {
            true => None,
            false => {
                let mut lines: Vec<String> = Vec::with_capacity(tscg_active_specs.len());
                for spec in &tscg_active_specs {
                    let contract = self.tools.precondition_contract(&spec.name);
                    let compiled = zenko_tools::tscg::compile_tool_tscg_for_query(
                        spec,
                        (!contract.is_empty()).then_some(&contract),
                        Some(user_text),
                    );
                    lines.push(compiled.signature);
                }
                Some(lines.join("\n"))
            }
        };
        let crane_lazy_gbnf: Option<zenko_providers::gbnf::CompiledGbnf> =
            match is_tscg_gbnf_mode && !tscg_active_specs.is_empty() {
                true => zenko_providers::gbnf::compile_tool_calls_gbnf(
                    &tscg_active_specs,
                    zenko_providers::gbnf::GbnfToolMode::LazyXmlToolCall,
                ),
                false => None,
            };

        let mut effective_system_prompt = match (fresh_chat_fast_path, is_local_compact_mode) {
            (true, true) => snapshot.compose_local_compact_prompt(None, None),
            (true, false) => snapshot.compose_conversational_prompt(),
            (false, true) => snapshot.compose_local_compact_prompt(
                deferred_catalog.as_deref(),
                tscg_compiled_block.as_deref(),
            ),
            (false, false) => snapshot.compose_system_prompt(deferred_catalog.as_deref()),
        };
        if !is_local_compact_mode {
            if let Some(concise_block) = render_concise_prompt_block(
                active_concise_mode,
                cfg.context.auto_clarity,
                session_scope.availability.read_only,
                style_yield,
            ) {
                effective_system_prompt.push_str("\n\n");
                effective_system_prompt.push_str(&concise_block);
            }
            if !fresh_chat_fast_path {
                if let Some(econ_block) = render_economy_prompt_block(
                    cfg.economy.enabled,
                    self.can_scope_use_economy_tool(&session_scope),
                    session_scope.availability.read_only,
                ) {
                    effective_system_prompt.push_str("\n\n");
                    effective_system_prompt.push_str(&econ_block);
                }
                if let Some(min_block) = render_minimalism_prompt_block(
                    active_minimalism_mode,
                    self.can_scope_use_minimalism_tool(&session_scope),
                    session_scope.availability.read_only,
                ) {
                    effective_system_prompt.push_str("\n\n");
                    effective_system_prompt.push_str(&min_block);
                }
                if let Some(ms_block) = render_repo_micro_skills_block(&active_micro_skills) {
                    effective_system_prompt.push_str("\n\n");
                    effective_system_prompt.push_str(&ms_block);
                }
            }
        }
        // Shared Zone-0 KV Prefix Inheritance for Subagents (LMCache / LATTICE pattern):
        // Render `<subagent_directive>` strictly in Tier-3 tail (`subagent_tail_directive`)
        // instead of mutating Zone-0 `effective_system_prompt`, so parent and parallel child
        // subagents share an identical frozen Tier-1/Tier-2 system prefix for KV cache hits!
        let subagent_tail_directive: Option<String> = active_role.map(|role_desc| {
            let is_ro = role_desc.read_only || effective_custom_read_only;
            let custom_block = opts
                .custom_directive
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|d| {
                    format!(
                        "\n\nSpecialist Directive:\n{}",
                        compact_preview(d, SUBAGENT_CUSTOM_DIRECTIVE_MAX_CHARS)
                    )
                })
                .unwrap_or_default();
            format!(
                "<subagent_directive role=\"{}\" read_only=\"{is_ro}\">\n{}{custom_block}\n</subagent_directive>",
                role_desc.id, role_desc.system_addendum
            )
        });
        if let Some(ref schema) = opts.output_schema {
            effective_system_prompt.push_str("\n\n");
            effective_system_prompt.push_str(&format_output_schema_instruction(schema));
        }
        // Cross-Turn Volatile-Token Hoisting: move dynamic timestamps/UUIDs/rotating tokens out
        // of Tier-1/Tier-2 into Tier-3 `<runtime_volatile_bindings>` so KV prefix stays frozen.
        let (stabilized_sys, hoisted_volatile_bindings) = self
            .prefix_cache
            .stabilize_system_prompt(&session_id, &effective_system_prompt);
        effective_system_prompt = stabilized_sys;
        let session_ctrl = self.session_control(&session_id);
        let _active_scope_guard =
            ActiveSessionScopeGuard::enter(session_ctrl.clone(), session_scope.clone());
        let _active_model_guard = ActiveSessionModelGuard::enter(
            session_ctrl.clone(),
            orch.has_explicit_model_override.then(|| model.clone()),
        );
        session_ctrl
            .explicit_model_locked
            .store(orch.has_explicit_model_override, Ordering::Relaxed);
        if let Ok(mut pending) = session_ctrl.pending_control.lock() {
            *pending = None;
        }
        let tool_ctx = ToolContext {
            session_id: session_id.clone(),
            workspace_dir,
            data_dir: cfg.resolved_data_dir(),
            hub_dir: cfg.resolved_hub_dir(),
            shell_timeout_secs: cfg.policy.shell_timeout_secs,
            auto_background_after_secs: cfg.policy.auto_background_after_secs,
            max_output_bytes: cfg.policy.max_output_bytes,
            headless_no_wait: opts.headless_no_wait,
            demote_bg,
            file_state: Some(self.file_state.clone() as Arc<dyn FileStateBridge>),
        };

        let mut final_assistant_text = String::new();
        let mut ended_with_final_text = false;
        let mut truncation_retries = 0usize;
        let mut schema_retries = 0usize;
        let mut stop_hygiene_nudged = false;
        let mut total_usage = UsageStats::default();
        let mut tool_calls_count = 0usize;
        let mut pending_orch_hints: Vec<String> = Vec::new();
        let mut last_prompt_cache_key: Option<String> = None;
        let mut last_active_tool_specs: Vec<ToolSpec> = Vec::new();
        let mut last_iter_microcompacted = false;
        let mut last_microcompact_cut: usize = self.session_microcompact_cut(&session_id);
        let mut last_logged_microcompact_tools: usize = 0;
        self.advance_session_turn_and_expire_pins(&session_id);
        let mut pending_compact_request: Option<Option<String>> = None;
        let mut pending_detour_fold = false;
        let mut strategic_compactions_this_turn = 0usize;
        let turn_checkpoint_event_id = parent_for_user.clone();
        let turn_checkpoint_label =
            format!("Before: {}", compact_preview(user_text, CHECKPOINT_LABEL_MAX_CHARS));
        let max_iters = opts
            .max_iterations_override
            .unwrap_or(cfg.general.max_tool_iterations)
            .clamp(1, 64);

        if effective_permission == PermissionMode::Plan {
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.clone(),
                stage: ORCH_STAGE_PLAN_MODE.into(),
                tier: orch.triage.tier,
                detail: "Read-only Plan Mode active — mutations blocked until plan is approved.".into(),
                model: Some(model.clone()),
            });
        }

        let mut turn_reminders = self.snapshot_anchored_reminders(&session_id);
        let mut turn_excluded_routes: Vec<(String, String)> = Vec::new();
        let mut route_drop_counts: HashMap<(String, String), usize> = HashMap::new();
        for iter_idx in 0..max_iters {
            if cancel.is_cancelled() {
                return Err(ZenkoError::Cancelled);
            }
            let session_step = self.prefix_cache.advance_session_step(&session_id);

            if iter_idx > 0 {
                if let Some(shift) = self.take_pending_control(&session_id) {
                    if let Some(tier_role) = shift.cognitive_tier
                        && !orch.has_explicit_model_override
                        && let Some(dec) = orchestrator::router::select_turn_model(
                            cfg,
                            None,
                            None,
                            tier_role,
                            None,
                        )
                        && dec.model_id != model
                    {
                        model = dec.model_id;
                        self.update_active_scope_model(&session_id, &model);
                        context_window = self.resolve_context_window(&model);
                        active_max_tokens = self.effective_output_budget(
                            cfg.provider.max_tokens,
                            &model,
                            true,
                        );
                    }
                    if let Some(eff) = shift.reasoning_effort {
                        reasoning_effort = Some(eff);
                        active_max_tokens = self.effective_output_budget_for_effort(
                            cfg.provider.max_tokens,
                            &model,
                            true,
                            reasoning_effort,
                        );
                    }
                    if let Some(zm) = shift.zmode {
                        active_zmode = zm;
                        let d = zenko_core::find_zmode(zm);
                        pending_orch_hints.push(format!(
                            "Live ZMode shifted to `{}` ({}): prose=`{}`, minicode=`{}`, Read-Less >= {} B. Preserve all safety invariants.",
                            d.id, d.tagline, d.concise_mode.as_str(), d.minimalism_mode.as_str(), d.read_less_min_bytes
                        ));
                    }
                    if let Some(cm) = shift.concise_mode {
                        let desc = find_concise_mode(cm);
                        let hint = match cm.is_active() {
                            true => format!(
                                "Live Concise Mode updated to `{}`: {} Preserve code, paths, symbols, and errors verbatim.",
                                desc.id, desc.directive
                            ),
                            false => "Live Concise Mode disabled (`off`): respond in standard clear English prose.".to_string(),
                        };
                        pending_orch_hints.push(hint);
                    }
                    if let Some(mm) = shift.minimalism_mode {
                        active_minimalism_mode = mm;
                        let desc = find_minimalism_mode(mm);
                        let hint = match mm.is_active() {
                            true => format!(
                                "Live Code Minimalism updated to `{}`: {} Preserve all security, validation, and error handling.",
                                desc.id, desc.directive
                            ),
                            false => "Live Code Minimalism disabled (`off`).".to_string(),
                        };
                        pending_orch_hints.push(hint);
                    }
                    if shift.compact_context {
                        pending_compact_request = Some(shift.compact_focus);
                    }
                }
                for steer_text in self.drain_steering(&session_id) {
                    let steer_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::User,
                        EventKind::Message,
                        json!({
                            "text": format!("[Live Steering Update] {steer_text}"),
                            "steering": true,
                        }),
                        &UsageStats::default(),
                    )?;
                    head_id = Some(steer_ev.id);
                }
            }

            economy_trace.iters_executed = economy_trace.iters_executed.saturating_add(1);
            let mut active_deferred = match cfg.context.freeze_tool_schemas {
                true => BTreeSet::new(),
                false => self.activated_deferred_for(&session_id),
            };
            if is_local_compact_mode {
                active_deferred.extend(local_frontier_promoted.iter().cloned());
            }
            let active_tool_specs = match (fresh_chat_fast_path, is_tscg_gbnf_mode, is_local_compact_mode) {
                (true, _, _) | (_, true, _) => Vec::new(),
                (false, false, true) => self
                    .tools
                    .specs_for_session_with_demotions(
                        cfg.context.deferred_tool_loading,
                        &active_deferred,
                        &effective_demoted_tools,
                        &session_scope.availability,
                        |spec| session_scope.permits_spec(spec),
                    )
                    .into_iter()
                    .map(|spec| {
                        zenko_providers::gbnf::compress_tool_spec_for_local(
                            &spec,
                            zenko_core::LOCAL_COMPACT_MAX_DESC_CHARS,
                            zenko_core::LOCAL_COMPACT_MAX_PROP_DESC_CHARS,
                        )
                    })
                    .collect(),
                (false, false, false) => self.tools.specs_for_session_with_demotions(
                    cfg.context.deferred_tool_loading,
                    &active_deferred,
                    &effective_demoted_tools,
                    &session_scope.availability,
                    |spec| session_scope.permits_spec(spec),
                ),
            };
            last_active_tool_specs = active_tool_specs.clone();
            let live_bpt = self.prefix_cache.calibrated_bpt(&session_id);
            let active_specs_tokens =
                estimate_tool_specs_tokens_calibrated(&active_tool_specs, live_bpt);
            let iter_sys_tokens = estimate_text_tokens_calibrated(&effective_system_prompt, live_bpt);
            if !fresh_chat_fast_path && iter_idx == 0 && !effective_demoted_tools.is_empty() {
                let calibrated_unpruned =
                    estimate_tool_specs_tokens_calibrated(&unpruned_eager_specs, live_bpt);
                economy_trace.pruned_tokens_saved_per_iter =
                    calibrated_unpruned.saturating_sub(active_specs_tokens);
            }
            let prefix_tokens = iter_sys_tokens + active_specs_tokens;

            let mut branch_events = self.store.get_active_branch(&session_id)?;
            let mut ckpt_slice = slice_from_latest_checkpoint(&branch_events);
            let mut raw_messages = events_to_chat_messages_with_reminders(
                &ckpt_slice.kept_events,
                &model,
                &turn_reminders,
            );
            if let Some(ref ckpt) = ckpt_slice.checkpoint {
                prepend_checkpoint_to_messages(&mut raw_messages, ckpt);
            }

            let proactive_window = effective_compaction_window(
                context_window,
                zenko_core::find_zmode(active_zmode).compaction_window_cap,
            );
            let usable_window = usable_input_window(proactive_window, active_max_tokens);
            let stage_b_budget =
                ((usable_window as f64) * cfg.context.compaction_trigger_ratio.clamp(0.45, 0.94))
                    as usize;
            let remaining_iters = max_iters.saturating_sub(iter_idx + 1);
            let raw_total_tokens =
                prefix_tokens + estimate_messages_tokens_calibrated(&raw_messages, live_bpt);
            let (dtaci_safety_ratio, _bocpd_prob, bocpd_regime_shifted) =
                self.prefix_cache.control_math_telemetry(&session_id);
            let effective_mc_trigger_ratio = (cfg.context.microcompact_trigger_ratio
                * (dtaci_safety_ratio / 0.90))
                .clamp(
                    0.42,
                    (cfg.context.compaction_trigger_ratio - 0.04).max(0.45),
                );
            let near_stage_b =
                raw_total_tokens.saturating_mul(100) >= stage_b_budget.saturating_mul(88);
            // Avoid busting a warm KV-cache prefix in the final wrap-up window when ample headroom
            // remains below Stage-B (unless BOCPD flagged an abrupt token-burn regime shift).
            let defer_wrapup_mc = remaining_iters <= zenko_core::ORCH_ITER_WRAPUP_REMAINING
                && !near_stage_b
                && !bocpd_regime_shifted;

            // Stage A: Cache-safe, pricing-adaptive Ski-Rental selective microcompaction (clamped
            // to ZMode proactive ceiling; closed-loop DtACI trigger ratio; shields verified SSA
            // cyclic working-set files & active `PinWithLease` targets, collapses resolved failure
            // traces, and tiers old media losslessly).
            let mut ssa_protected_paths = self.prefix_cache.protected_working_set(&session_id);
            ssa_protected_paths.extend(self.active_pinned_targets(&session_id));
            let resolved_fail_ids = self.prefix_cache.resolved_failure_call_ids(&session_id);
            let active_provider_desc = zenko_core::find_provider(&last_served_provider);
            let ski_policy = crate::compaction::SkiRentalCachePolicy {
                supports_prompt_caching: active_provider_desc.supports_prompt_caching,
                cache_read_ratio: active_provider_desc.cache_read_price_ratio(),
                expected_remaining_turns: remaining_iters
                    .max(1)
                    .min(zenko_core::SKI_RENTAL_DEFAULT_REMAINING_TURNS * 3),
            };
            let media_ctx = Some(crate::compaction::MediaStubArchiveContext {
                data_dir: &tool_ctx.data_dir,
                session_id: &session_id,
            });
            let (mut messages, mc_stats) = match (cfg.context.enabled, defer_wrapup_mc) {
                (true, false) => crate::compaction::microcompact_messages_ski_rental_with_media(
                    raw_messages,
                    proactive_window,
                    active_max_tokens,
                    prefix_tokens,
                    effective_mc_trigger_ratio,
                    cfg.context.compaction_trigger_ratio,
                    live_bpt,
                    last_microcompact_cut,
                    true,
                    ski_policy,
                    &ssa_protected_paths,
                    &resolved_fail_ids,
                    media_ctx,
                ),
                (true, true) => {
                    crate::compaction::microcompact_messages_at_pinned_cut_with_media(
                        raw_messages,
                        live_bpt,
                        last_microcompact_cut,
                        &ssa_protected_paths,
                        &resolved_fail_ids,
                        media_ctx,
                    )
                }
                (false, _) => (raw_messages, Default::default()),
            };
            last_iter_microcompacted = mc_stats.compacted_tools > 0;
            last_microcompact_cut = mc_stats.cut_units;
            self.set_session_microcompact_cut(&session_id, last_microcompact_cut);
            let stage_a_advanced = mc_stats.compacted_tools > last_logged_microcompact_tools;
            if stage_a_advanced {
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: ORCH_STAGE_MICROCOMPACT.into(),
                    tier: orch.triage.tier,
                    detail: format!(
                        "Microcompacted {} old tool result(s), reclaimed ~{} tok",
                        mc_stats.compacted_tools, mc_stats.tokens_saved
                    ),
                    model: None,
                });
            }
            last_logged_microcompact_tools = mc_stats.compacted_tools;

            // Stage B: Persisted iterative-merge CompactionCheckpoint (triggered automatically
            // at the ZMode proactive budget OR proactively by Zenko's orchestrator via
            // `orchestrate_control(compact_context=true)` — zero manual UI button required).
            let mut compacted_this_iter = false;
            let orch_compact_focus = pending_compact_request.take();
            let orch_requested_compact = orch_compact_focus.is_some();
            let over_stage_b_budget =
                prefix_tokens + estimate_messages_tokens_calibrated(&messages, live_bpt)
                    > stage_b_budget;
            if cfg.context.enabled
                && (over_stage_b_budget || orch_requested_compact)
                && let Some(plan) = plan_checkpoint_split_calibrated(
                    &ckpt_slice,
                    proactive_window,
                    active_max_tokens,
                    prefix_tokens,
                    cfg.context.compaction_trigger_ratio,
                    live_bpt,
                    orch_requested_compact,
                ) {
                    let ckpt_payload = self
                        .run_stage_b_compaction(
                            cfg,
                            &session_id,
                            &model,
                            &plan,
                            ckpt_slice.checkpoint.as_ref(),
                            orch.guard.active_plan(),
                            prefix_tokens,
                            orch_compact_focus.as_ref().and_then(|opt| opt.as_deref()),
                            &cancel,
                        )
                        .await;
                    let ckpt_json = serde_json::to_value(&ckpt_payload).unwrap_or_else(|_| json!({}));
                    let ckpt_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::System,
                        EventKind::CompactionCheckpoint,
                        ckpt_json,
                        &UsageStats::default(),
                    )?;
                    head_id = Some(ckpt_ev.id);
                    compacted_this_iter = true;
                    self.clear_session_output_dedup(&session_id);
                    self.clear_session_scoped_rules(&session_id);
                    self.clear_session_loaded_skills(&session_id);
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: ORCH_STAGE_COMPACTION.into(),
                        tier: orch.triage.tier,
                        detail: format!(
                            "{} {} events ({} -> {} tok, model={})",
                            match orch_requested_compact {
                                true => "Orchestrator compacted",
                                false => "Compacted",
                            },
                            ckpt_payload.compacted_events_count,
                            ckpt_payload.estimated_tokens_before,
                            ckpt_payload.estimated_tokens_after,
                            ckpt_payload.model
                        ),
                        model: Some(ckpt_payload.model.clone()),
                    });

                    branch_events = self.store.get_active_branch(&session_id)?;
                    ckpt_slice = slice_from_latest_checkpoint(&branch_events);
                    let mut rebuilt = events_to_chat_messages_with_reminders(
                        &ckpt_slice.kept_events,
                        &model,
                        &turn_reminders,
                    );
                    if let Some(ref ckpt) = ckpt_slice.checkpoint {
                        prepend_checkpoint_to_messages(&mut rebuilt, ckpt);
                    }
                    let (rebuilt_mc, rebuilt_stats) = microcompact_messages_calibrated(
                        rebuilt,
                        proactive_window,
                        active_max_tokens,
                        prefix_tokens,
                        cfg.context.microcompact_trigger_ratio,
                        live_bpt,
                    );
                    last_iter_microcompacted = rebuilt_stats.compacted_tools > 0;
                    last_microcompact_cut = rebuilt_stats.cut_units;
                    self.set_session_microcompact_cut(&session_id, last_microcompact_cut);
                    last_logged_microcompact_tools = rebuilt_stats.compacted_tools;
                    messages = rebuilt_mc;
                }

            // Emergency pair-preserving hard ceiling (honors ZMode ratio + shrinks giant single waves)
            let before_hard_len = messages.len();
            messages = compact_messages_to_budget_calibrated(
                messages,
                context_window,
                active_max_tokens,
                prefix_tokens,
                cfg.context.compaction_trigger_ratio,
                live_bpt,
            );
            let hard_compacted_now = messages.len() < before_hard_len
                && messages
                    .first()
                    .is_some_and(|m| m.content.contains("<compacted_history>"));
            let compacted_now = compacted_this_iter || hard_compacted_now;

            // Ski-Rental amortized `clear_thinking`: clears completed prior-turn `reasoning_content`
            // for free when piggybacked on a Stage-A/B cut, or strictly when cached rent > recompute.
            if cfg.context.enabled {
                let _ = crate::compaction::apply_amortized_clear_thinking(
                    &mut messages,
                    &ski_policy,
                    stage_a_advanced || compacted_now,
                    live_bpt,
                );
            }

            // Agent-R `lowest_clean_ancestor` self-healing loop detour fold: when the prior
            // iteration hit a circuit-breaker pivot, collapse poisoned failing tool outputs while
            // preserving their exact error signatures and atomic `tool_call_id` wire pairing.
            if std::mem::take(&mut pending_detour_fold)
                && let Some(fold_rep) =
                    crate::compaction::fold_failed_loop_detour(&mut messages, live_bpt)
            {
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: zenko_core::ORCH_STAGE_DETOUR_FOLD.into(),
                    tier: orch.triage.tier,
                    detail: format!(
                        "Agent-R detour fold collapsed {} failed tool output(s) (~{} tok reclaimed)",
                        fold_rep.collapsed_calls, fold_rep.tokens_saved
                    ),
                    model: None,
                });
            }

            // Assemble volatile Tier-3 tail via the precedence-ordered, budget-guarded
            // Context Assembly Engine (never mutating Tier-1/Tier-2 frozen KV-cache prefixes!).
            let mut tail_builder = crate::context_engine::TailContextBuilder::new();
            // Zero-duplication Host Backstop: re-surface the active user ask in Tier-3 ONLY when
            // compaction or a Markov reset removed it from Zone-1 messages.
            if (compacted_now || ckpt_slice.checkpoint.is_some())
                && !crate::compaction::is_user_ask_live_in_messages(&messages, user_text)
            {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::ActiveTaskState,
                    "pending_user_ask_backstop",
                    true,
                    format!(
                        "<pending_user_ask_backstop>\n{}\n</pending_user_ask_backstop>",
                        compact_preview(user_text, 480)
                    ),
                );
            }
            if let Some(media_ref) =
                crate::compaction::extract_latest_active_media_stub_ref(&messages)
            {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::RuntimeSignals,
                    "active_visual_frame",
                    false,
                    format!(
                        "<active_visual_frame ref=\"{media_ref}\">Latest archived visual attachment is losslessly persisted at `{media_ref}` (inspect via `read_file` if needed).</active_visual_frame>"
                    ),
                );
            }
            if iter_idx == 0 {
                if effective_permission == PermissionMode::Plan {
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::PlatformSafety,
                        "plan_mode",
                        true,
                        "<plan_mode active=\"true\">\n\
                         STRICT READ-ONLY PLAN MODE IS ACTIVE.\n\
                         - You may inspect files (`read_file`, `code_search`, `list_dir`), run strictly read-only shell commands (`git status`, `git diff`, `git log`, `rg`, `ls`), spawn read-only subagents (`explorer`, `architect`), and create structured plans via `record_brainstorm`, `plan_update`, and `session_task`.\n\
                         - All file mutations, mutating shell commands, and memory/cron writes are blocked until the user approves the plan.\n\
                         - Produce a concrete, actionable Task DAG (`session_task` or `plan_update`) with dependencies and verification commands, then summarize clearly for approval.\n\
                         </plan_mode>".into(),
                    );
                }
                if let Some(ref rw_sum) = latest_rewind_summary {
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::ActiveTaskState,
                        "rewind_summary",
                        true,
                        format!(
                            "<rewind_summary>\nPrevious attempt was rewound. Use these lessons to avoid repeating failed paths:\n{rw_sum}\n</rewind_summary>"
                        ),
                    );
                }
                if let Some(branch_sum) = abandoned_branch_summary.take() {
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: zenko_core::ORCH_STAGE_BRANCH_SUMMARY.into(),
                        tier: orch.triage.tier,
                        detail: "Carried abandoned branch summary onto forked trajectory".into(),
                        model: None,
                    });
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::ActiveTaskState,
                        "branch_summary",
                        true,
                        format!("<branch_summary>\n{branch_sum}\n</branch_summary>"),
                    );
                }
                let live_tasks = self
                    .clarifications
                    .list_session_tasks(&session_id)
                    .unwrap_or_default();
                match format_session_tasks_prompt_block(&live_tasks) {
                    Some(dag_block) => tail_builder.push(
                        zenko_core::InstructionPrecedence::ActiveTaskState,
                        "task_dag",
                        true,
                        dag_block,
                    ),
                    None => {
                        if let Some(plan) = orch.guard.active_plan() {
                            tail_builder.push(
                                zenko_core::InstructionPrecedence::ActiveTaskState,
                                "execution_plan",
                                true,
                                format!(
                                    "<active_execution_plan>\nContinue active DAG plan (treat decided steps as locked): {}\n</active_execution_plan>",
                                    format_plan_summary(plan)
                                ),
                            );
                        }
                    }
                }
                if !fresh_chat_fast_path
                    && !is_local_compact_mode
                    && orch.triage.tier != zenko_core::ExecutionTier::Instant
                    && active_role.is_none()
                {
                    // Wave 4 + Phase 3: Run zero-LLM multi-turn coreference rewrite and GlossaryGraph
                    // synonym expansion FIRST so skills, workflows, FAQ, and ContextFS recall all
                    // benefit from resolved pronouns and domain acronyms.
                    let recent_user_turns: Vec<String> = messages
                        .iter()
                        .filter(|m| m.role == EventRole::User)
                        .map(|m| m.content.clone())
                        .rev()
                        .skip(1)
                        .take(zenko_core::QUERY_REWRITE_MAX_HISTORY_TURNS)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    let rewritten_q =
                        zenko_memory::rewrite_followup_query(user_text, &recent_user_turns, &[]);
                    let rewritten_text = rewritten_q.rewritten_query.as_str();
                    let expanded_recall_owned = self.expand_query_with_glossary(rewritten_text);
                    let recall_query = expanded_recall_owned.as_str();

                    let live_skills = self.live_skills_for_workspace(&tool_ctx.workspace_dir, cfg);
                    let skill_tel = self.store.list_skill_telemetry().unwrap_or_default();
                    let lift_scope =
                        zenko_memory::project_scope_for_workspace(&tool_ctx.workspace_dir);
                    let lift_base = self
                        .store
                        .get_skill_lift_baseline(&lift_scope)
                        .ok()
                        .flatten();
                    let lift_adj = crate::skill_lift::build_turn0_lift_adjustments(
                        &skill_tel,
                        &live_skills,
                        lift_base.as_ref(),
                    );
                    let session_loaded_skills = self.snapshot_session_loaded_skills(&session_id);
                    let matched_skills = crate::context_engine::match_relevant_skills_detailed(
                        rewritten_text,
                        &live_skills,
                        zenko_core::SKILL_MATCH_MAX_SUGGESTIONS,
                        Some(&lift_adj),
                        Some(&session_loaded_skills),
                        &[],
                    );
                    if !matched_skills.is_empty() {
                        let mut rec = format!(
                            "<recommended_skills max_eager_load=\"{}\">\n\
                             Candidate skills matched this request — load ONLY the 1-{} directly needed skill(s) via `skill_view(slug)` on demand (never bulk-load unrelated skills):\n",
                            zenko_core::SKILL_LOAD_MAX_RECOMMENDED_PER_TURN,
                            zenko_core::SKILL_LOAD_MAX_RECOMMENDED_PER_TURN
                        );
                        for m in &matched_skills {
                            turn_recommended_skills.insert(m.skill.slug.clone());
                            let mut tags: Vec<String> = Vec::new();
                            if m.skill.context_mode == zenko_core::SkillContextMode::Fork {
                                tags.push("context: fork -> spawn_agent".into());
                            }
                            if !m.matched_paths.is_empty() {
                                tags.push(format!("paths: {}", m.matched_paths.join(", ")));
                            }
                            let tag_str = match tags.is_empty() {
                                true => String::new(),
                                false => format!(" [{}]", tags.join(" · ")),
                            };
                            rec.push_str(&format!(
                                "- `{}`{tag_str}: {}\n",
                                m.skill.slug, m.skill.description
                            ));
                        }
                        rec.push_str("</recommended_skills>");
                        tail_builder.push(
                            zenko_core::InstructionPrecedence::ScopedMemory,
                            "recommended_skills",
                            false,
                            rec,
                        );

                        // SLM-safe high-confidence L1 auto-inline: when the top match is a strong
                        // exact/path hit with compact inline instructions, surface it directly on
                        // Turn 0 to eliminate an extra round-trip (while keeping `skill_view` for
                        // full L2/subfiles).
                        if let Some(top) = matched_skills.first()
                            && top.score >= zenko_core::SKILL_AUTO_INLINE_MIN_SCORE
                            && (top.exact_trigger_or_slug || !top.matched_paths.is_empty())
                            && top.skill.context_mode == zenko_core::SkillContextMode::Inline
                            && top.skill.token_estimate <= zenko_core::SKILL_AUTO_INLINE_MAX_TOKENS
                        {
                            let body = top.skill.content.trim();
                            let truncated =
                                body.chars().count() > zenko_core::SKILL_AUTO_INLINE_MAX_CHARS;
                            let excerpt = compact_preview(
                                body,
                                zenko_core::SKILL_AUTO_INLINE_MAX_CHARS,
                            );
                            if !top.skill.allowed_tools.is_empty() && !cfg.context.freeze_tool_schemas {
                                let _ = self.activate_deferred_tools(
                                    &session_id,
                                    &top.skill.allowed_tools,
                                );
                            }
                            let sub_hint = match (truncated, top.skill.subfiles.is_empty()) {
                                (true, _) => format!(
                                    "\n[Truncated preview — call `skill_view(slug=\"{}\")` for full L2 instructions]",
                                    top.skill.slug
                                ),
                                (false, false) => format!(
                                    "\n[Reference subfiles available via `skill_view(slug=\"{}\", file_path=...)`: {}]",
                                    top.skill.slug,
                                    top.skill.subfiles.join(", ")
                                ),
                                (false, true) => String::new(),
                            };
                            if !truncated {
                                self.mark_session_skill_loaded(&session_id, &top.skill.slug);
                                turn_loaded_skills.insert(top.skill.slug.clone());
                            }
                            tail_builder.push(
                                zenko_core::InstructionPrecedence::ScopedMemory,
                                "auto_inlined_skill",
                                false,
                                format!(
                                    "<auto_inlined_skill slug=\"{}\" score=\"{}\">\n{excerpt}{sub_hint}\n</auto_inlined_skill>",
                                    top.skill.slug, top.score
                                ),
                            );
                        }
                    }

                    let wf_tel = self.store.workflow_telemetry_map().unwrap_or_default();
                    let matched_workflows = zenko_memory::match_relevant_workflows_with_policy(
                        &tool_ctx.data_dir,
                        &tool_ctx.workspace_dir,
                        recall_query,
                        &wf_tel,
                        zenko_core::WORKFLOW_RECON_MAX_MATCHES,
                        cfg.skills.allow_workspace_overrides,
                    );
                    let mut turn_recommended_workflows: BTreeSet<String> = BTreeSet::new();
                    if !matched_workflows.is_empty() {
                        let mut wf_block = String::from(
                            "<recommended_workflows>\n\
                             Proven declarative DAG workflows matched this request — inspect via `read_file(path=\"zenko://workflows/<slug>\")` or run directly via `invoke_tool(tool=\"workflow_tool\", args={\"action\":\"run\",\"slug\":\"...\",\"goal\":\"...\"})`:\n",
                        );
                        for (wf, _score) in matched_workflows {
                            turn_recommended_workflows.insert(wf.slug.clone());
                            let chain: Vec<String> = wf
                                .stages
                                .iter()
                                .map(|s| format!("{}({})", s.id, s.kind.as_str()))
                                .collect();
                            let tel_tag = wf_tel
                                .get(&wf.slug)
                                .filter(|t| t.total_runs > 0)
                                .map(|t| {
                                    format!(
                                        " · {:.0}% pass ({} runs)",
                                        t.pass_rate * 100.0,
                                        t.total_runs
                                    )
                                })
                                .unwrap_or_default();
                            wf_block.push_str(&format!(
                                "- `zenko://workflows/{}` [{}]{tel_tag}: {}\n",
                                wf.slug,
                                chain.join(" -> "),
                                compact_preview(&wf.description, 120)
                            ));
                        }
                        wf_block.push_str("</recommended_workflows>");
                        tail_builder.push(
                            zenko_core::InstructionPrecedence::ScopedMemory,
                            "recommended_workflows",
                            false,
                            wf_block,
                        );
                        if !zenko_core::INTERNAL_NON_USER_CHANNELS
                            .contains(&session.channel.as_str())
                        {
                            let rec_slugs: Vec<String> =
                                turn_recommended_workflows.iter().cloned().collect();
                            let _ = self.store.record_workflow_recommended(&rec_slugs);
                        }
                    }

                    if let Ok(faq_hits) = self.store.match_faq(recall_query, Some(&lift_scope), 1)
                        && let Some(direct) = faq_hits.into_iter().find(|h| h.direct_hit)
                    {
                        tail_builder.push(
                            zenko_core::InstructionPrecedence::ScopedMemory,
                            "verified_faq",
                            false,
                            format!(
                                "<verified_faq score=\"{:.2}\">\nQ: {}\nA: {}\n</verified_faq>",
                                direct.score, direct.entry.question, direct.entry.answer
                            ),
                        );
                    }

                    if let Ok(prof) =
                        zenko_memory::build_static_dynamic_profile(&self.store, Some(&lift_scope))
                        && !prof.rendered_dynamic.is_empty()
                    {
                        // Relevance-filter dynamic focus lines against the active turn query so
                        // unrelated domain feedback (e.g. ZData rules on a music/app request)
                        // never pollutes small-context or off-topic turns.
                        let q_terms = zenko_memory::filter_query_terms(recall_query);
                        let relevant_lines: Vec<&str> = prof
                            .rendered_dynamic
                            .lines()
                            .filter(|line| {
                                let t = line.trim();
                                if !t.starts_with("- ") {
                                    return false;
                                }
                                if q_terms.is_empty() {
                                    return false;
                                }
                                let lower = t.to_ascii_lowercase();
                                q_terms.iter().any(|qt| lower.contains(qt.as_str()))
                            })
                            .collect();
                        if !relevant_lines.is_empty() {
                            tail_builder.push(
                                zenko_core::InstructionPrecedence::ScopedMemory,
                                "dynamic_focus_profile",
                                false,
                                format!(
                                    "<dynamic_focus_profile>\n[DYNAMIC FOCUS]\n{}\n</dynamic_focus_profile>",
                                    relevant_lines.join("\n")
                                ),
                            );
                        }
                    }

                    // Automatic zero-LLM cross-store `zenko://` hierarchical recall (research,
                    // cases, project brain, wiki, OKF, workflows, 2-hop linked artifacts) with zero /commands.
                    // Strictly exclude the active `session_id` so a live turn never recalls its own
                    // just-persisted user prompt into `<recalled_context>`.
                    let turn_mgr = SnapshotManager::new(&tool_ctx.data_dir, &tool_ctx.workspace_dir)
                        .with_hub_dir(&tool_ctx.hub_dir);
                    if let Ok(ctx_res) = zenko_memory::hierarchical_retrieve_for_session(
                        &self.store,
                        &turn_mgr,
                        &cfg.skills,
                        recall_query,
                        zenko_core::CONTEXT_URI_SCHEME,
                        zenko_core::ContextRetrieveMode::Quick,
                        zenko_core::CONTEXT_RECON_MAX_HITS,
                        Some(&session_id),
                    ) {
                        let self_session_uri = zenko_memory::format_context_uri(
                            Some(zenko_core::ContextRoot::Sessions),
                            &session_id,
                        );
                        let self_session_prefix = format!("{self_session_uri}/");
                        let tame_map = self.store.list_tame_trust_map(512).unwrap_or_default();
                        let mut filtered_hits: Vec<(_, Option<String>)> = ctx_res
                                .hits
                                .into_iter()
                                .filter(|h| h.final_score >= 0.28)
                                .filter(|h| {
                                    h.uri != self_session_uri
                                        && !h.uri.starts_with(&self_session_prefix)
                                })
                                .filter(|h| {
                                    !matches!(h.root, zenko_core::ContextRoot::Skills)
                                        || !turn_recommended_skills.iter().any(|slug| {
                                            h.uri.ends_with(&format!("/{slug}"))
                                        })
                                })
                                .filter(|h| {
                                    !matches!(h.root, zenko_core::ContextRoot::Workflows)
                                        || !turn_recommended_workflows.iter().any(|slug| {
                                            h.uri.ends_with(&format!("/{slug}"))
                                        })
                                })
                                // Read-time MIND guard: block recalled snippets carrying stealth Unicode/hijack directives.
                                .filter(|h| {
                                    zenko_core::screen_text_with_mind(&h.snippet).allowed
                                        && zenko_core::screen_text_with_mind(&h.title).allowed
                                })
                                .filter_map(|mut h| {
                                    let key = h.uri.to_ascii_lowercase();
                                    match tame_map.get(&key).map(|r| r.evaluate()) {
                                        Some(zenko_core::TameVerdict::BlockMisevolved { .. }) => {
                                            None
                                        }
                                        Some(zenko_core::TameVerdict::Attenuate {
                                            factor,
                                            warning,
                                        }) => {
                                            h.final_score *= factor;
                                            Some((h, Some(warning)))
                                        }
                                        Some(zenko_core::TameVerdict::SafeBoost(boost)) => {
                                            h.final_score *= boost;
                                            Some((h, None))
                                        }
                                        Some(zenko_core::TameVerdict::Pass) | None => {
                                            Some((h, None))
                                        }
                                    }
                                })
                                .collect();
                        filtered_hits.sort_by(|a, b| {
                            b.0.final_score
                                .total_cmp(&a.0.final_score)
                                .then_with(|| a.0.uri.cmp(&b.0.uri))
                        });
                        // Deduplicate repeated past session titles & cap session hits to at most 2
                        // so duplicate chats never crowd out `zenko://host/apps/*` & patterns!
                        let mut seen_session_titles: HashSet<String> = HashSet::new();
                        let mut session_hits_kept = 0usize;
                        let deduped_hits: Vec<_> = filtered_hits
                            .into_iter()
                            .filter(|(h, _)| {
                                if !matches!(h.root, zenko_core::ContextRoot::Sessions) {
                                    return true;
                                }
                                if session_hits_kept >= 2 {
                                    return false;
                                }
                                let norm_title = h
                                    .snippet
                                    .trim()
                                    .to_ascii_lowercase()
                                    .chars()
                                    .take(48)
                                    .collect::<String>();
                                if seen_session_titles.insert(norm_title) {
                                    session_hits_kept += 1;
                                    true
                                } else {
                                    false
                                }
                            })
                            .take(zenko_core::CONTEXT_RECON_MAX_HITS)
                            .collect();
                        // MemKernel Stage-1 Epistemic Zero-Inject Gate + StrideKV Hit-Compaction
                        // prefix preservation (retained URIs keep exact prior slot order across
                        // turns; newly retrieved URIs append at the tail).
                        let top_hit_score = deduped_hits
                            .first()
                            .map(|(h, _)| h.final_score)
                            .unwrap_or(0.0);
                        let ordered_hits = match top_hit_score
                            >= zenko_core::CONTEXT_ZERO_INJECT_MIN_SCORE
                        {
                            true => self.prefix_cache.compact_working_set_items(
                                &session_id,
                                deduped_hits,
                                |(h, _)| h.uri.as_str(),
                            ),
                            false => Vec::new(),
                        };
                        if !ordered_hits.is_empty() {
                            let recall_turn = self.next_session_recall_turn(&session_id);
                            let traj_line: Vec<String> = ctx_res
                                .trajectory
                                .into_iter()
                                .filter(|t| t.expanded && t.children_scored > 0)
                                .map(|t| format!("{}({})", t.scope_uri, t.children_scored))
                                .collect();
                            let mut ctx_block = format!(
                                "<recalled_context trajectory=\"{}\">\n\
                                 High-signal cross-store `zenko://` context auto-recalled for this turn — inspect L1/L2 on demand via `read_file(path=\"zenko://...\", mode=\"l1\"|\"l2\")`:\n",
                                traj_line.join(" -> ")
                            );
                            for (hit, tame_warn) in ordered_hits {
                                adaptive_loop.track_recalled_uri(hit.uri.clone());
                                let rel_tag = match hit.relation_boost > 0.0 {
                                    true => format!(" +rel:{:.2}", hit.relation_boost),
                                    false => String::new(),
                                };
                                let mut warns: Vec<String> = hit.conflict_warnings.clone();
                                if let Some(w) = tame_warn {
                                    warns.push(w);
                                }
                                let warn_tag = match warns.is_empty() {
                                    true => String::new(),
                                    false => format!(" [{}]", warns.join(" · ")),
                                };
                                match self.classify_session_context_dedup(
                                    &session_id,
                                    &hit.uri,
                                    recall_turn,
                                ) {
                                    zenko_memory::DedupAction::CollapseToPointer { prior_turn } => {
                                        ctx_block.push_str(&format!(
                                            "- `{}` [in-context @ turn {prior_turn}]{warn_tag}: {}\n",
                                            hit.uri,
                                            compact_preview(&hit.title, 72)
                                        ));
                                    }
                                    zenko_memory::DedupAction::EmitFull => {
                                        ctx_block.push_str(&format!(
                                            "- `{}` ({:.2}{rel_tag}){warn_tag}: {}\n",
                                            hit.uri,
                                            hit.final_score,
                                            compact_preview(&hit.snippet, 120)
                                        ));
                                    }
                                }
                            }
                            ctx_block.push_str("</recalled_context>");
                            tail_builder.push(
                                zenko_core::InstructionPrecedence::ScopedMemory,
                                "recalled_context",
                                false,
                                ctx_block,
                            );
                        } else if is_broad_orientation_prompt(user_text)
                            && let Ok(manifest) = zenko_memory::build_context_manifest(
                                &self.store,
                                &turn_mgr,
                                &cfg.skills,
                                zenko_core::CONTEXT_URI_SCHEME,
                                Some(user_text),
                                zenko_core::CONTEXT_MANIFEST_RECON_MAX_TOKENS,
                            )
                            && manifest.included_count > 0
                        {
                            tail_builder.push(
                                zenko_core::InstructionPrecedence::ScopedMemory,
                                "context_manifest",
                                false,
                                format!(
                                    "<context_manifest>\n{}\n</context_manifest>",
                                    manifest.rendered.trim()
                                ),
                            );
                        }
                    }
                }
            }
            if stage_a_advanced && iter_idx > 0 && !compacted_now {
                let live_tasks = self
                    .clarifications
                    .list_session_tasks(&session_id)
                    .unwrap_or_default();
                let has_open_tasks = live_tasks
                    .iter()
                    .any(|t| t.status != zenko_core::SessionTaskStatus::Done);
                if has_open_tasks
                    && let Some(dag_block) = format_session_tasks_prompt_block(&live_tasks)
                {
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::ActiveTaskState,
                        "post_microcompact_task_dag",
                        true,
                        format!(
                            "Older tool outputs were microcompacted — keep executing and updating your live SQLite Task DAG:\n{dag_block}"
                        ),
                    );
                }
            }
            if compacted_now {
                if iter_idx > 0 {
                    let live_tasks = self
                        .clarifications
                        .list_session_tasks(&session_id)
                        .unwrap_or_default();
                    if let Some(dag_block) = format_session_tasks_prompt_block(&live_tasks) {
                        tail_builder.push(
                            zenko_core::InstructionPrecedence::ActiveTaskState,
                            "post_compact_task_dag",
                            true,
                            format!(
                                "Context compacted — resume directly from the durable SQLite Task DAG below without re-planning:\n{dag_block}"
                            ),
                        );
                    } else if let Some(plan) = orch.guard.active_plan() {
                        tail_builder.push(
                            zenko_core::InstructionPrecedence::ActiveTaskState,
                            "post_compact_plan",
                            true,
                            format!(
                                "<active_execution_plan>\nContext compacted — treat existing plan as DECIDED work and resume directly without re-planning: {}\n</active_execution_plan>",
                                format_plan_summary(plan)
                            ),
                        );
                    }
                }
                // Oh My Pi post-compaction recall (placed in Tier-3 tail so Tier-1 KV cache stays frozen!)
                if let Ok(proj_mems) = self.store.search_memory_hybrid(
                    "",
                    Some(&project_scope),
                    false,
                    Some(&tool_ctx.workspace_dir),
                    3,
                )
                    && !proj_mems.is_empty() {
                        let bullets = proj_mems
                            .into_iter()
                            .map(|h| {
                                format!(
                                    "- [{}] {}: {}",
                                    h.entry.kind,
                                    h.entry.title,
                                    compact_preview(&h.entry.content, 120)
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        tail_builder.push(
                            zenko_core::InstructionPrecedence::ScopedMemory,
                            "post_compact_memories",
                            false,
                            format!(
                                "<project_memory_invariants>\nKey workspace invariants recalled post-compaction:\n{bullets}\n</project_memory_invariants>"
                            ),
                        );
                    }
                // Prime-Agent-style compaction-surviving scratchpad index (`session_vars`)
                if let Ok(vars) = self.store.list_session_vars(&session_id)
                    && !vars.is_empty()
                {
                    let var_lines = vars
                        .into_iter()
                        .map(|v| format!("- `{}` ({}B): {}", v.key, v.byte_len, v.summary))
                        .collect::<Vec<_>>()
                        .join("\n");
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::ScopedMemory,
                        "session_vars",
                        false,
                        format!(
                            "<session_vars>\nCompaction-surviving scratchpad variables (read via `invoke_tool(tool=\"{}\", args={{\"action\":\"get_var\",\"key\":\"...\"}})`):\n{var_lines}\n</session_vars>",
                            TOOL_MEMORY
                        ),
                    );
                }
                if let Some(zp_recall) = crate::zpowers::build_zpowers_recall_block(
                    &zpowers_ws,
                    &zpowers_sid,
                    cfg.orchestrator.zpowers.mode,
                ) {
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::ActiveTaskState,
                        "zpowers_recall",
                        true,
                        zp_recall,
                    );
                }
            }
            if !fresh_chat_fast_path
                && iter_idx == 0
                && !compacted_now
                && let Some(zp_recall) = crate::zpowers::build_zpowers_recall_block(
                    &zpowers_ws,
                    &zpowers_sid,
                    cfg.orchestrator.zpowers.mode,
                )
            {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::ActiveTaskState,
                    "zpowers_recall",
                    true,
                    zp_recall,
                );
            }
            for hint in pending_orch_hints.drain(..) {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::ActiveTaskState,
                    "orch_hint",
                    true,
                    hint,
                );
            }
            if let Some(ref sub_dir) = subagent_tail_directive {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::ActiveTaskState,
                    "subagent_directive",
                    true,
                    sub_dir.clone(),
                );
            }
            if !hoisted_volatile_bindings.is_empty() {
                let binding_lines: Vec<String> = hoisted_volatile_bindings
                    .iter()
                    .map(|(slot, val)| format!("- {slot} = `{val}`"))
                    .collect();
                tail_builder.push(
                    zenko_core::InstructionPrecedence::RuntimeSignals,
                    "volatile_prefix_bindings",
                    false,
                    format!(
                        "<runtime_volatile_bindings>\nDynamic runtime values hoisted from frozen prefix to preserve KV cache:\n{}\n</runtime_volatile_bindings>",
                        binding_lines.join("\n")
                    ),
                );
            }
            if !delta_micro_skills.is_empty() {
                if let Some(delta_ms_block) = render_repo_micro_skills_block(&delta_micro_skills) {
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::RuntimeSignals,
                        "delta_micro_skills",
                        false,
                        format!(
                            "{}\n{delta_ms_block}\n{}",
                            zenko_core::PREFIX_CACHE_TAIL_BLOCK_TAG_OPEN,
                            zenko_core::PREFIX_CACHE_TAIL_BLOCK_TAG_CLOSE
                        ),
                    );
                }
                delta_micro_skills.clear();
            }
            let fix_lessons = self.prefix_cache.verified_fix_lessons(&session_id);
            if !fix_lessons.is_empty() {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::RuntimeSignals,
                    "verified_fix_lessons",
                    false,
                    format!(
                        "<verified_fix_lessons>\nVerified causal Failure -> Fix lessons from this session (do not regress):\n- {}\n</verified_fix_lessons>",
                        fix_lessons.join("\n- ")
                    ),
                );
            }
            let mem_deltas = self.drain_memory_deltas(&session_id);
            if !mem_deltas.is_empty() {
                tail_builder.push(
                    zenko_core::InstructionPrecedence::ScopedMemory,
                    "memory_delta",
                    false,
                    format!(
                        "<memory_delta>\nPersistent memory updated mid-session (Tier-1/Tier-2 prefix stays frozen for KV cache):\n- {}\n</memory_delta>",
                        mem_deltas.join("\n- ")
                    ),
                );
            }
            let job_notices = self.drain_job_notices(&session_id);
            if !job_notices.is_empty() {
                let lines: Vec<&str> = job_notices.iter().map(WakeupNotice::as_text).collect();
                tail_builder.push(
                    zenko_core::InstructionPrecedence::RuntimeSignals,
                    "background_jobs",
                    true,
                    format!(
                        "<background_job_updates>\n{}\n</background_job_updates>",
                        lines.join("\n")
                    ),
                );
            }
            if let Ok(unread_mail) = self.store.drain_unread_agent_messages(&session_id)
                && !unread_mail.is_empty() {
                    let lines: Vec<String> = unread_mail
                        .into_iter()
                        .map(|m| format!("- [from {}]: {}", m.from_session_id, m.body))
                        .collect();
                    tail_builder.push(
                        zenko_core::InstructionPrecedence::RuntimeSignals,
                        "agent_mailbox",
                        false,
                        format!(
                            "<agent_mailbox>\nMessages received from related agents:\n{}\n</agent_mailbox>",
                            lines.join("\n")
                        ),
                    );
                }
            if !tail_builder.is_empty() {
                let effective_tail_budget = crate::control_math::compute_effective_tail_budget(
                    usize::try_from(context_window).unwrap_or(usize::MAX),
                );
                let assembled = tail_builder.build(effective_tail_budget, live_bpt);
                if !assembled.rendered.is_empty() {
                    if let Some(anchor_id) = ckpt_slice
                        .kept_events
                        .iter()
                        .rev()
                        .find(|ev| ev.role != EventRole::System)
                        .map(|ev| ev.id.clone())
                    {
                        self.record_anchored_reminder(
                            &session_id,
                            &anchor_id,
                            assembled.rendered.clone(),
                        );
                        turn_reminders
                            .entry(anchor_id)
                            .or_default()
                            .push(assembled.rendered.clone());
                    }
                    append_cache_safe_reminder(&mut messages, assembled.rendered);
                }
            }
            messages = sanitize_message_tool_pairs(messages);
            messages = crate::compaction::canonicalize_undeclared_tool_calls_for_wire(
                messages,
                &active_tool_specs,
            );

            let effective_effort = match (reasoning_effort, self.resolve_supports_reasoning(&model)) {
                (Some(_), Some(false)) => None,
                (eff, _) => eff,
            };

            let active_provider_id = cfg.provider.kind.as_str();
            let (resolved_primary_provider, resolved_primary_model) =
                match zenko_core::parse_fallback_route(&model, active_provider_id) {
                    Some((target_desc, target_model)) => (target_desc.id, target_model.to_string()),
                    None => (active_provider_id, model.clone()),
                };
            let phase_gating_active = active_role.is_none()
                && cfg.orchestrator.enabled
                && cfg.orchestrator.phase_gating;

            let mut stream_retry_attempt = 0usize;
            let (
                turn_id,
                iter_started,
                thinking_started,
                thinking_ended,
                wire_req_meta,
                sent_raw_bytes,
                served_provider,
                served_model,
                thinking_buf,
                marathon_thinking_abort,
                reasoning_items,
                text_buf,
                mut tool_calls,
                mut usage,
                finish_reason,
                spec_cancel,
                mut spec_futs,
                mut spec_done,
            ) = 'stream_retry: loop {
                let turn_id = new_id();
                let iter_started = std::time::Instant::now();
                let mut thinking_started: Option<std::time::Instant> = None;
                let mut thinking_ended: Option<std::time::Instant> = None;
                let mut overflow_attempt = 0usize;
                let mut attempt_bpt = live_bpt;

                let (routed_stream, wire_req_meta, sent_raw_bytes) = loop {
                    let prefix_eval = self.prefix_cache.evaluate_and_record(
                        &session_id,
                        &effective_system_prompt,
                        &active_tool_specs,
                        &messages,
                        compacted_now || overflow_attempt > 0 || stream_retry_attempt > 0,
                    );
                    last_prompt_cache_key = Some(prefix_eval.prompt_cache_key.clone());
                    if overflow_attempt == 0
                        && stream_retry_attempt == 0
                        && !matches!(
                            prefix_eval.drift_reason,
                            zenko_core::PrefixDriftReason::FirstTurn
                                | zenko_core::PrefixDriftReason::FullHit
                        )
                        && prefix_eval.busted_tokens > 0
                    {
                        last_orch_stage = zenko_core::ORCH_STAGE_PREFIX_CACHE.to_string();
                        self.emit(AgentEvent::OrchestratorUpdated {
                            session_id: session_id.clone(),
                            stage: zenko_core::ORCH_STAGE_PREFIX_CACHE.into(),
                            tier: orch.triage.tier,
                            detail: format!(
                                "Prefix {} ({}% reused · {} tok kept · {} tok busted)",
                                prefix_eval.drift_reason.as_str(),
                                prefix_eval.hit_ratio_pct,
                                prefix_eval.reusable_tokens,
                                prefix_eval.busted_tokens
                            ),
                            model: None,
                        });
                    }

                    let sent_raw_bytes = effective_system_prompt.len()
                        + tool_specs_raw_bytes(&active_tool_specs)
                        + messages.iter().map(message_raw_bytes).sum::<usize>();

                    let llama_prefix_toks = estimate_text_tokens_calibrated(
                        &effective_system_prompt,
                        live_bpt,
                    )
                    .saturating_add(
                        ((tool_specs_raw_bytes(&active_tool_specs) as f64) / live_bpt.max(1.0))
                            .ceil() as usize,
                    );
                    let (llama_slot_id, llama_n_keep) = match cfg.provider.kind == zenko_core::PROVIDER_ID_LLAMA_CPP {
                        true => (
                            Some(zenko_core::compute_deterministic_llama_slot(
                                &session_id,
                                self.local_runtimes.active_llama_slot_count(),
                            )),
                            zenko_core::compute_llama_n_keep(
                                llama_prefix_toks,
                                usize::try_from(context_window).unwrap_or(usize::MAX),
                            ),
                        ),
                        false => (None, None),
                    };

                    let is_local_llama =
                        resolved_primary_provider == zenko_core::PROVIDER_ID_LLAMA_CPP;
                    let matched_local_cfg = match is_local_llama {
                        true => cfg
                            .provider
                            .find_local_runtime(resolved_primary_provider, &resolved_primary_model),
                        false => None,
                    };
                    let mut local_controls = zenko_core::LocalInferenceControls::default();
                    if is_local_llama {
                        local_controls.omit_temperature =
                            matched_local_cfg.map_or(true, |e| e.use_server_sampling);
                        local_controls.sampling =
                            matched_local_cfg.and_then(|e| e.sampling.clone());
                        if matched_local_cfg.is_some_and(|e| e.disable_thinking) {
                            local_controls.chat_template_kwargs =
                                Some(json!({ "enable_thinking": false }));
                        }
                        if is_local_compact_mode && !active_tool_specs.is_empty() {
                            local_controls.parallel_tool_calls = Some(false);
                        }
                        if is_local_compact_mode && !matched_local_cfg.is_some_and(|e| e.disable_thinking) {
                            local_controls.thinking_budget_tokens =
                                Some(zenko_core::LOCAL_COMPACT_THINKING_BUDGET_TOKENS);
                        }
                        if is_tscg_gbnf_mode
                            && active_tool_specs.is_empty()
                            && let Some(ref gbnf) = crane_lazy_gbnf
                        {
                            local_controls.grammar = Some(gbnf.grammar.clone());
                            local_controls.grammar_lazy = gbnf.lazy;
                            local_controls.grammar_triggers = gbnf.triggers.clone();
                        }
                    }

                    let wire_messages = match is_tscg_gbnf_mode && active_tool_specs.is_empty() {
                        true => project_messages_for_tscg_wire(&messages),
                        false => messages.clone(),
                    };

                    let chat_req = ChatRequest {
                        session_id: session_id.clone(),
                        model: model.clone(),
                        fallbacks: cfg.provider.fallbacks.clone(),
                        system_prompt: effective_system_prompt.clone(),
                        messages: wire_messages,
                        tools: active_tool_specs.clone(),
                        disable_tool_calls: false,
                        temperature: cfg.provider.temperature,
                        max_tokens: active_max_tokens,
                        enable_streaming: cfg.provider.enable_streaming,
                        enable_prompt_caching: cfg.provider.enable_prompt_caching,
                        sticky_session_routing: cfg.provider.sticky_session_routing,
                        provider_sort: cfg.provider.provider_sort.clone(),
                        reasoning_effort: effective_effort,
                        prompt_cache_key: Some(prefix_eval.prompt_cache_key),
                        output_schema: opts.output_schema.clone(),
                        disable_strict_schemas: false,
                        preserve_vision_payload: false,
                        cache_salt: Some(self.session_kv_cache_salt(&session_id, &model)),
                        skip_kv_cache_save: self.is_session_untrusted_tainted(&session_id)
                            || self.session_quarantined_count(&session_id) > 0,
                        prompt_cache_ttl: cfg.provider.prompt_cache_ttl.clone(),
                        llama_slot_id,
                        llama_n_keep,
                        local_controls,
                    };

                    let wire_req_meta = match wire_debug_enabled() {
                        true => Some(json!({
                            "iteration": iter_idx,
                            "overflow_attempt": overflow_attempt,
                            "stream_retry_attempt": stream_retry_attempt,
                            "system_prompt_chars": chat_req.system_prompt.len(),
                            "message_count": chat_req.messages.len(),
                            "messages": &chat_req.messages,
                            "tools_count": chat_req.tools.len(),
                            "temperature": chat_req.temperature,
                            "max_tokens": chat_req.max_tokens,
                            "enable_streaming": chat_req.enable_streaming,
                        })),
                        false => None,
                    };

                    match self
                        .stream_chat_with_fallbacks_excluding(
                            cfg,
                            chat_req,
                            cancel.clone(),
                            &session_id,
                            orch.triage.tier,
                            &mut turn_excluded_routes,
                        )
                        .await
                    {
                        Ok(s) => break (s, wire_req_meta, sent_raw_bytes),
                        Err(err)
                            if is_provider_context_overflow_error(&err)
                                && overflow_attempt
                                    < zenko_core::COMPACTION_OVERFLOW_MAX_RETRIES =>
                        {
                            let aggressive_ratio = zenko_core::COMPACTION_OVERFLOW_BUDGET_RATIOS
                                .get(overflow_attempt)
                                .copied()
                                .or_else(|| {
                                    zenko_core::COMPACTION_OVERFLOW_BUDGET_RATIOS.last().copied()
                                })
                                .unwrap_or(zenko_core::DEFAULT_COMPACTION_TRIGGER_RATIO);
                            overflow_attempt += 1;
                            attempt_bpt = (attempt_bpt
                                * zenko_core::COMPACTION_OVERFLOW_BPT_DECAY)
                                .max(zenko_core::TOKEN_CALIBRATION_MIN_BYTES_PER_TOK);
                            let rec_prefix_tokens = estimate_text_tokens_calibrated(
                                &effective_system_prompt,
                                attempt_bpt,
                            ) + estimate_tool_specs_tokens_calibrated(
                                &active_tool_specs,
                                attempt_bpt,
                            );
                            messages = microcompact_messages_calibrated(
                                messages,
                                context_window,
                                active_max_tokens,
                                rec_prefix_tokens,
                                zenko_core::COMPACTION_OVERFLOW_MICRO_TRIGGER,
                                attempt_bpt,
                            )
                            .0;
                            messages = compact_messages_to_budget_calibrated(
                                messages,
                                context_window,
                                active_max_tokens,
                                rec_prefix_tokens,
                                aggressive_ratio,
                                attempt_bpt,
                            );
                            messages = sanitize_message_tool_pairs(messages);
                            messages = crate::compaction::canonicalize_undeclared_tool_calls_for_wire(
                                messages,
                                &active_tool_specs,
                            );
                            self.emit(AgentEvent::OrchestratorUpdated {
                                session_id: session_id.clone(),
                                stage: zenko_core::ORCH_STAGE_OVERFLOW_RECOVERY.into(),
                                tier: orch.triage.tier,
                                detail: format!(
                                    "Recovered from provider context overflow (attempt {overflow_attempt}/{}, tightened density to {:.2} B/tok)",
                                    zenko_core::COMPACTION_OVERFLOW_MAX_RETRIES,
                                    attempt_bpt
                                ),
                                model: None,
                            });
                        }
                        Err(err) => return Err(err),
                    }
                };

                let RoutedChatStream {
                    mut stream,
                    provider_id: served_provider,
                    model_id: served_model,
                } = routed_stream;
                last_served_provider = served_provider.clone();
                last_served_model = served_model.clone();

                let mut thinking_buf = String::new();
                let mut thinking_guard_next_check = zenko_core::THINKING_GUARD_MIN_CHARS;
                let mut marathon_thinking_abort: Option<String> = None;
                let mut reasoning_items: Vec<Value> = Vec::new();
                let mut text_buf = String::new();
                let mut tool_calls: Vec<ToolCall> = Vec::new();
                let mut usage = UsageStats::default();
                let mut finish_reason: Option<String> = None;

                // Streaming Read-Only Tool Pre-Execution (Claude Code `StreamingToolExecutor` pattern):
                // As soon as a completed pure read-only `ToolConcurrency::Shared` tool call arrives on
                // `LlmDelta::ToolCallComplete`, overlap its I/O concurrently with the remainder of the
                // LLM stream (bounded by `MAX_PARALLEL_TOOLS`, silent on the event bus until verified
                // post-stream, and auto-cancelled on stream error / truncation / budget guard).
                let spec_sem = Arc::new(tokio::sync::Semaphore::new(MAX_PARALLEL_TOOLS));
                let spec_cancel = cancel.child_token();
                let mut spec_futs: futures_util::stream::FuturesUnordered<
                    std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = (usize, Result<ExecutedToolCall>)>
                                + Send
                                + '_,
                        >,
                    >,
                > = futures_util::stream::FuturesUnordered::new();
                let mut spec_done: HashMap<usize, ExecutedToolCall> = HashMap::new();
                // Causal Read-After-Write barrier: once ANY non-Shared (Keyed/Global/excluded)
                // tool call streams in, stop speculatively pre-executing subsequent calls in this
                // wave so reads can NEVER observe stale pre-write state.
                let mut seen_non_shared_in_wave = false;
                let mut mid_stream_err: Option<ZenkoError> = None;

                loop {
                    tokio::select! {
                        biased;
                        Some((done_idx, done_res)) = spec_futs.next(), if !spec_futs.is_empty() => {
                            if let Ok(exec) = done_res {
                                spec_done.insert(done_idx, exec);
                            }
                        }
                        next_item = stream.next() => {
                            let Some(item) = next_item else {
                                break;
                            };
                            let delta = match item {
                                Ok(d) => d,
                                Err(err) => {
                                    mid_stream_err = Some(err);
                                    break;
                                }
                            };
                            match delta {
                                LlmDelta::Thinking(t) => {
                                    let now = std::time::Instant::now();
                                    thinking_started.get_or_insert(now);
                                    thinking_ended = Some(now);
                                    thinking_buf.push_str(&t);
                                    self.emit(AgentEvent::ThinkingDelta {
                                        session_id: session_id.clone(),
                                        turn_id: turn_id.clone(),
                                        text: t,
                                    });
                                    if cfg.orchestrator.enabled
                                        && cfg.orchestrator.loop_circuit_breaker
                                        && text_buf.is_empty()
                                        && tool_calls.is_empty()
                                        && thinking_buf.len() >= thinking_guard_next_check
                                    {
                                        thinking_guard_next_check = thinking_buf
                                            .len()
                                            .saturating_add(zenko_core::THINKING_GUARD_CHECK_INTERVAL_BYTES);
                                        if let Some(reason) =
                                            crate::orchestrator::detect_midstream_marathon_thinking(
                                                &thinking_buf,
                                            )
                                        {
                                            last_orch_stage =
                                                zenko_core::ORCH_STAGE_THINKING_GUARD.to_string();
                                            self.emit(AgentEvent::OrchestratorUpdated {
                                                session_id: session_id.clone(),
                                                stage: zenko_core::ORCH_STAGE_THINKING_GUARD.into(),
                                                tier: orch.triage.tier,
                                                detail: reason.clone(),
                                                model: Some(served_model.clone()),
                                            });
                                            marathon_thinking_abort = Some(reason);
                                            break;
                                        }
                                    }
                                }
                                LlmDelta::ReasoningItem(ri) => {
                                    reasoning_items.push(ri);
                                }
                                LlmDelta::Text(t) => {
                                    text_buf.push_str(&t);
                                    self.emit(AgentEvent::TextDelta {
                                        session_id: session_id.clone(),
                                        turn_id: turn_id.clone(),
                                        text: t,
                                    });
                                }
                                LlmDelta::ToolCallComplete(tc) => {
                                    let tc_idx = tool_calls.len();
                                    tool_calls.push(tc.clone());
                                    if !seen_non_shared_in_wave
                                        && let Some((canon_tc, was_coerced)) = self
                                            .check_streaming_preexec_eligible(
                                                cfg,
                                                effective_permission,
                                                &session_scope,
                                                phase_gating_active,
                                                &orch.guard,
                                                tc,
                                            )
                                    {
                                        let sem = Arc::clone(&spec_sem);
                                        let sid = session_id.clone();
                                        let ctx_ref = tool_ctx.clone();
                                        let cancel_ref = spec_cancel.clone();
                                        let headless = opts.headless_no_wait;
                                        spec_futs.push(Box::pin(async move {
                                            let Ok(_permit) = sem.acquire_owned().await else {
                                                return (tc_idx, Err(ZenkoError::Cancelled));
                                            };
                                            let res = self
                                                .execute_single_tool_call_with_options(
                                                    cfg,
                                                    &sid,
                                                    effective_permission,
                                                    &ctx_ref,
                                                    headless,
                                                    canon_tc,
                                                    tool_router::DispatchOptions {
                                                        pre_coerced: was_coerced,
                                                        skip_deferred_activation: true,
                                                        suppress_events: true,
                                                    },
                                                    &cancel_ref,
                                                )
                                                .await;
                                            (tc_idx, res)
                                        }));
                                    } else {
                                        seen_non_shared_in_wave = true;
                                    }
                                }
                                LlmDelta::Usage(u) => {
                                    usage = u;
                                }
                                LlmDelta::Done { finish_reason: fr } => {
                                    finish_reason = fr;
                                }
                            }
                        }
                    }
                }

                if let Some(err) = mid_stream_err {
                    spec_cancel.cancel();
                    drop(spec_futs);
                    let retryable = crate::compaction::is_transient_stream_read_error(&err)
                        && text_buf.trim().is_empty()
                        && !cancel.is_cancelled()
                        && stream_retry_attempt < zenko_core::STREAM_READ_MAX_RETRIES;
                    if !retryable {
                        return Err(err);
                    }
                    let route_key = (
                        served_provider.to_ascii_lowercase(),
                        served_model.to_ascii_lowercase(),
                    );
                    let drops = route_drop_counts.entry(route_key).or_insert(0);
                    *drops += 1;
                    let bypassed = *drops >= zenko_core::STREAM_ROUTE_EXCLUDE_AFTER_DROPS
                        && self.has_alternate_route(
                            cfg,
                            active_provider_id,
                            resolved_primary_provider,
                            &resolved_primary_model,
                            &turn_excluded_routes,
                            &served_provider,
                            &served_model,
                        );
                    if bypassed
                        && !is_route_excluded(&turn_excluded_routes, &served_provider, &served_model)
                    {
                        turn_excluded_routes.push((served_provider.clone(), served_model.clone()));
                    }
                    let backoff_ms = zenko_core::STREAM_READ_RETRY_BACKOFF_MS
                        .get(stream_retry_attempt)
                        .copied()
                        .or_else(|| zenko_core::STREAM_READ_RETRY_BACKOFF_MS.last().copied())
                        .unwrap_or(1_000);
                    stream_retry_attempt += 1;
                    last_orch_stage = zenko_core::ORCH_STAGE_STREAM_RETRY.to_string();
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: zenko_core::ORCH_STAGE_STREAM_RETRY.into(),
                        tier: orch.triage.tier,
                        detail: format!(
                            "Transient SSE drop on {}::{} (retry {stream_retry_attempt}/{}, {} in {backoff_ms}ms): {}",
                            served_provider,
                            served_model,
                            zenko_core::STREAM_READ_MAX_RETRIES,
                            match bypassed {
                                true => "failing over to fallback route",
                                false => "retrying route",
                            },
                            compact_preview(&err.to_string(), 100),
                        ),
                        model: Some(served_model.clone()),
                    });
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                        _ = tokio::time::sleep(std::time::Duration::from_millis(backoff_ms)) => {}
                    }
                    continue 'stream_retry;
                }

                if marathon_thinking_abort.is_some() && thinking_buf.len() > 2_048 {
                    let head: String = thinking_buf.chars().take(400).collect();
                    let raw_len = thinking_buf.len();
                    let offloaded = crate::artifacts::persist_raw_ccr_artifact(
                        &tool_ctx.data_dir,
                        &session_id,
                        &format!("thinking_{}", new_id()),
                        &thinking_buf,
                    )
                    .await;
                    thinking_buf = match offloaded {
                        Some(rec) => format!(
                            "{head}\n... [marathon thinking offloaded losslessly ({raw_len} bytes) -> `{}`; inspect via `read_file` if needed]",
                            rec.handle
                        ),
                        None => format!(
                            "{head}\n... [marathon thinking aborted mid-stream at {raw_len} bytes to preserve context & token budget]"
                        ),
                    };
                }

                break 'stream_retry (
                    turn_id,
                    iter_started,
                    thinking_started,
                    thinking_ended,
                    wire_req_meta,
                    sent_raw_bytes,
                    served_provider,
                    served_model,
                    thinking_buf,
                    marathon_thinking_abort,
                    reasoning_items,
                    text_buf,
                    tool_calls,
                    usage,
                    finish_reason,
                    spec_cancel,
                    spec_futs,
                    spec_done,
                );
            };

            if let Some(req_meta) = wire_req_meta {
                self.log_sink.record_wire_exchange(
                    &session_id,
                    &turn_id,
                    &served_provider,
                    &served_model,
                    req_meta,
                    json!({
                        "thinking": &thinking_buf,
                        "text": &text_buf,
                        "tool_calls": &tool_calls,
                        "usage": &usage,
                    }),
                );
            }

            self.hydrate_usage_cost_for(Some(&served_provider), &served_model, &mut usage);
            total_usage.prompt_tokens += usage.prompt_tokens;
            total_usage.completion_tokens += usage.completion_tokens;
            total_usage.cache_read_tokens += usage.cache_read_tokens;
            total_usage.cost_usd += usage.cost_usd;

            if usage.prompt_tokens > 0 {
                let _ = self.prefix_cache.record_prompt_token_sample(
                    &session_id,
                    sent_raw_bytes,
                    usage.prompt_tokens,
                );
            }
            self.persist_session_prefix_cache(&session_id);

            if usage.prompt_tokens > 0 || usage.completion_tokens > 0 || usage.cost_usd > 0.0 {
                let _ = self.store.record_usage(
                    &session_id,
                    &served_provider,
                    &served_model,
                    &usage,
                );
            }

            // Live mid-turn spend-limit guard (checks BOTH global daily cap and per-subagent cost ceiling)
            let live_daily_cost = self.store.daily_cost_usd().unwrap_or(total_usage.cost_usd);
            let daily_exceeded = cfg.general.daily_spend_limit_usd > 0.0
                && total_usage.cost_usd > 0.0
                && live_daily_cost >= cfg.general.daily_spend_limit_usd;
            let turn_cap_exceeded = opts
                .max_cost_usd_override
                .filter(|cap| *cap > 0.0)
                .is_some_and(|cap| total_usage.cost_usd >= cap);
            let budget_exceeded = daily_exceeded || turn_cap_exceeded;

            let iter_duration_ms = iter_started.elapsed().as_millis() as u64;
            let thinking_ms = match (thinking_started, thinking_ended) {
                (Some(start), Some(end)) if !thinking_buf.is_empty() => {
                    end.saturating_duration_since(start).as_millis().max(100) as u64
                }
                _ => 0,
            };

            // Universal Polyglot Tool-Call Recovery: when SLMs or reasoning models emit structured
            // tool markup (`<tool_call>`, `<function=...>`, `<invoke name=...>`, `[TOOL_CALLS]`,
            // `<|tool_call_start|>`, Gemma-4, Llama-3, or bare JSON/Pythonic calls for registered
            // tools) in text instead of native tool-call slots, recover executable calls in-place.
            let mut recovered_polyglot_text: Option<String> = None;
            let has_any_callable_tools =
                !active_tool_specs.is_empty() || !tscg_active_specs.is_empty();
            if tool_calls.is_empty() && has_any_callable_tools && !budget_exceeded {
                let extracted =
                    zenko_tools::polyglot::extract_polyglot_tool_calls_with_registry(
                        &text_buf,
                        |name| {
                            let mut probe_args = json!({});
                            let canon = zenko_core::resolve_tool_alias_and_shim(
                                name,
                                &mut probe_args,
                            );
                            self.tools.get(canon).is_some()
                        },
                    );
                if !extracted.calls.is_empty() {
                    let valid_calls: Vec<ToolCall> = extracted
                        .calls
                        .into_iter()
                        .filter(|tc| {
                            let mut probe_args = tc.arguments.clone();
                            let canon = zenko_core::resolve_tool_alias_and_shim(
                                &tc.name,
                                &mut probe_args,
                            );
                            self.tools.get(canon).is_some()
                                || self
                                    .tools
                                    .resolve_unambiguous_permitted_tool(
                                        &tc.name,
                                        &session_scope.availability,
                                        |spec| session_scope.permits_spec(spec),
                                    )
                                    .is_some()
                        })
                        .collect();
                    if !valid_calls.is_empty() {
                        let count = valid_calls.len();
                        tool_calls = valid_calls;
                        recovered_polyglot_text = Some(extracted.cleaned_text);
                        if !is_tscg_gbnf_mode {
                            turn_json_coercions = turn_json_coercions.saturating_add(count as u32);
                        }
                        self.emit(AgentEvent::OrchestratorUpdated {
                            session_id: session_id.clone(),
                            stage: ORCH_STAGE_MODEL_BOOSTER.into(),
                            tier: orch.triage.tier,
                            detail: format!(
                                "Recovered {count} {} tool call(s) deterministically",
                                match is_tscg_gbnf_mode {
                                    true => "CRANE-GBNF",
                                    false => "polyglot text-embedded",
                                }
                            ),
                            model: None,
                        });
                    }
                }
            }

            let raw_tool_leak = recovered_polyglot_text.is_none() && has_leaked_tool_markup(&text_buf);
            let was_truncated = finish_reason.as_deref() == Some("length")
                || (tool_calls.is_empty() && text_buf.trim().is_empty())
                || (tool_calls.is_empty() && raw_tool_leak);

            // Suppress persisting corrupted raw XML tool-call leaks (`]<]minimax[>[<invoke ...>`,
            // `<tool_call>`) or empty truncated turns when we can immediately recover cleanly —
            // preventing WebUI transcript pollution and wasted history tokens on every later call!
            if tool_calls.is_empty()
                && !budget_exceeded
                && was_truncated
                && iter_idx + 1 < max_iters
                && truncation_retries < ORCH_MAX_TRUNCATION_RETRIES
            {
                truncation_retries += 1;
                let cap = self
                    .resolve_max_output_tokens_for(Some(&served_provider), &served_model)
                    .unwrap_or(ORCH_REASONING_MAX_OUTPUT_CAP)
                    .min(ORCH_REASONING_MAX_OUTPUT_CAP);
                active_max_tokens = active_max_tokens
                    .saturating_mul(2)
                    .clamp(active_max_tokens, cap.max(active_max_tokens));
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: ORCH_STAGE_TRUNCATION_RECOVERY.into(),
                    tier: orch.triage.tier,
                    detail: format!(
                        "Suppressed & recovering {} response (finish_reason={:?}, text_chars={}, max_tokens={active_max_tokens}; retry {truncation_retries}/{ORCH_MAX_TRUNCATION_RETRIES})",
                        match raw_tool_leak {
                            true => "leaked-tool-markup",
                            false => "truncated/empty",
                        },
                        finish_reason,
                        text_buf.len()
                    ),
                    model: None,
                });
                pending_orch_hints.push(format!(
                    "<orchestrator_hint type=\"truncation_recovery\">\n\
                     Your previous response was cut off (finish_reason={:?}) or emitted raw unparsed tool markup in prose instead of a native tool call. \
                     Keep your internal reasoning brief, do NOT write XML/markup tool tags in text, and immediately emit a valid native tool call or complete final answer NOW.\n\
                     </orchestrator_hint>",
                    finish_reason.as_deref().unwrap_or("empty")
                ));
                continue;
            }

            let sanitized_text = match (recovered_polyglot_text, raw_tool_leak) {
                (Some(cleaned), _) => cleaned,
                (None, true) => strip_leaked_tool_markup(&text_buf),
                (None, false) => text_buf.clone(),
            };

            let mut assistant_payload = json!({
                "text": sanitized_text,
                "thinking": thinking_buf,
                "tool_calls": tool_calls,
                "model": served_model,
                "provider": served_provider,
                "duration_ms": iter_duration_ms,
                "thinking_ms": thinking_ms,
                "orchestrator_tier": orch.triage.tier,
                "orchestrator_stage": last_orch_stage,
            });
            if fresh_chat_fast_path
                && let Some(obj) = assistant_payload.as_object_mut()
            {
                obj.insert("fast_path".into(), Value::Bool(true));
            }
            if !reasoning_items.is_empty()
                && let Some(obj) = assistant_payload.as_object_mut()
            {
                obj.insert("reasoning_items".into(), Value::Array(reasoning_items));
            }
            let assistant_ev = self.store.append_event(
                &session_id,
                head_id.as_deref(),
                EventRole::Assistant,
                match tool_calls.is_empty() {
                    true => EventKind::Message,
                    false => EventKind::ToolCall,
                },
                assistant_payload,
                &usage,
            )?;
            head_id = Some(assistant_ev.id.clone());

            self.emit(AgentEvent::TurnCompleted {
                session_id: session_id.clone(),
                turn_id,
                event_id: assistant_ev.id,
                usage,
            });

            let doom_reason = match cfg.orchestrator.enabled && cfg.orchestrator.loop_circuit_breaker
            {
                true => marathon_thinking_abort
                    .or_else(|| detect_text_doom_loop(&sanitized_text))
                    .or_else(|| detect_text_doom_loop(&thinking_buf)),
                false => None,
            };

            if !sanitized_text.is_empty() && !(was_truncated && raw_tool_leak) {
                final_assistant_text = sanitized_text;
            }

            if budget_exceeded {
                spec_cancel.cancel();
                drop(spec_futs);
                // Keep session history 100% protocol-valid if the LLM emitted tool_calls on the halting iteration
                for tc in &tool_calls {
                    let skip_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::Tool,
                        EventKind::ToolResult,
                        json!({
                            "tool_call_id": tc.id,
                            "tool_name": tc.name,
                            "content": "Skipped: daily spend limit reached mid-turn.",
                            "is_error": true,
                            "diff": Value::Null,
                            "duration_ms": 0,
                        }),
                        &UsageStats::default(),
                    )?;
                    head_id = Some(skip_ev.id);
                }
                let msg = match (turn_cap_exceeded, opts.max_cost_usd_override) {
                    (true, Some(cap)) => format!(
                        "Paused turn cleanly: subagent spend limit (${cap:.4}) reached mid-turn (${:.4} spent).",
                        total_usage.cost_usd
                    ),
                    _ => format!(
                        "Paused turn cleanly: daily spend limit (${:.2}) reached mid-turn (${:.4} spent today).",
                        cfg.general.daily_spend_limit_usd, live_daily_cost
                    ),
                };
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: ORCH_STAGE_BUDGET_GUARD.into(),
                    tier: orch.triage.tier,
                    detail: msg.clone(),
                    model: None,
                });
                let budget_ev = self.store.append_event(
                    &session_id,
                    head_id.as_deref(),
                    EventRole::Assistant,
                    EventKind::Message,
                    json!({
                        "text": msg,
                        "thinking": "",
                        "tool_calls": [],
                        "model": served_model,
                        "provider": served_provider,
                        "orchestrator_tier": orch.triage.tier,
                        "orchestrator_stage": ORCH_STAGE_BUDGET_GUARD,
                    }),
                    &UsageStats::default(),
                )?;
                self.emit(AgentEvent::TurnCompleted {
                    session_id: session_id.clone(),
                    turn_id: new_id(),
                    event_id: budget_ev.id,
                    usage: UsageStats::default(),
                });
                final_assistant_text = msg;
                ended_with_final_text = true;
                break;
            }

            if tool_calls.is_empty() {
                if let Some(reason) = doom_reason {
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: ORCH_STAGE_CIRCUIT_BREAKER.into(),
                        tier: orch.triage.tier,
                        detail: reason.clone(),
                        model: None,
                    });
                    if iter_idx + 1 < max_iters && orch.guard.pivot_count() == 0 {
                        orch.guard.record_text_doom_pivot();
                        let (next_model, next_effort, src) = escalate_on_pivot(
                            cfg,
                            &model,
                            reasoning_effort,
                            orch.has_explicit_model_override,
                        );
                        if next_model != model {
                            let _ = self.ensure_local_runtime_for_model(cfg, &next_model).await;
                            context_window = self.resolve_context_window(&next_model);
                        }
                        model = next_model;
                        self.update_active_scope_model(&session_id, &model);
                        reasoning_effort = next_effort;
                        pending_orch_hints.push(format!(
                            "<orchestrator_hint type=\"text_doom_loop\">\n\
                             Repetitive output detected ({reason}; escalated={src}). Provide a concise, non-repetitive final answer or concrete next tool call.\n\
                             </orchestrator_hint>"
                        ));
                        continue;
                    }
                    ended_with_final_text = true;
                    break;
                }
                let trailing_steers = self.drain_steering(&session_id);
                if !trailing_steers.is_empty() {
                    for steer_text in trailing_steers {
                        let steer_ev = self.store.append_event(
                            &session_id,
                            head_id.as_deref(),
                            EventRole::User,
                            EventKind::Message,
                            json!({
                                "text": format!("[Live Steering Update] {steer_text}"),
                                "steering": true,
                            }),
                            &UsageStats::default(),
                        )?;
                        head_id = Some(steer_ev.id);
                    }
                    continue;
                }
                if iter_idx + 1 < max_iters {
                    if let Some(ref schema) = opts.output_schema
                        && schema_retries < SUBAGENT_SCHEMA_MAX_RETRIES {
                            let schema_err = match extract_json_for_schema(&final_assistant_text, schema) {
                                Some(parsed) => match validate_json_schema(schema, &parsed) {
                                    Ok(()) => None,
                                    Err(errs) => Some(errs.join("; ")),
                                },
                                None => Some("Response did not contain a valid JSON value.".into()),
                            };
                            if let Some(reason) = schema_err {
                                schema_retries += 1;
                                pending_orch_hints.push(format!(
                                    "<orchestrator_hint type=\"schema_repair\">\n\
                                     Your final reply violated the required JSON Schema contract ({reason}). \
                                     Respond immediately with strictly valid JSON matching the schema and zero extra prose.\n\
                                     </orchestrator_hint>"
                                ));
                                continue;
                            }
                        }
                    if active_role.is_none() && !effective_permission.is_read_only_plan()
                        && let Some(nudge) = orch.guard.check_completion_gate(
                            cfg.orchestrator.enabled && cfg.orchestrator.verification_gate,
                        ) {
                            self.emit(AgentEvent::OrchestratorUpdated {
                                session_id: session_id.clone(),
                                stage: ORCH_STAGE_VERIFICATION_GATE.into(),
                                tier: orch.triage.tier,
                                detail: format!(
                                    "Completion/verification gate active (phase={}, modified={})",
                                    orch.guard.phase().as_str(),
                                    orch.guard.mutated_files_count()
                                ),
                                model: None,
                            });
                            pending_orch_hints.push(nudge);
                            continue;
                        }
                    if active_role.is_none()
                        && !effective_permission.is_read_only_plan()
                        && !stop_hygiene_nudged
                        && orch.guard.mutated_files_count() > 0
                        && let Some(hygiene_nudge) = crate::quality_hooks::run_stop_diff_hygiene(
                            &cfg.policy,
                            &tool_ctx.workspace_dir,
                        )
                        .await
                    {
                        stop_hygiene_nudged = true;
                        self.emit(AgentEvent::OrchestratorUpdated {
                            session_id: session_id.clone(),
                            stage: zenko_core::ORCH_STAGE_QUALITY_GATE.into(),
                            tier: orch.triage.tier,
                            detail: format!(
                                "Stop diff hygiene gate flagged residual issues across {} modified file(s)",
                                orch.guard.mutated_files_count()
                            ),
                            model: None,
                        });
                        pending_orch_hints.push(hygiene_nudge);
                        continue;
                    }
                }
                ended_with_final_text = true;
                break;
            }

            // Drain any remaining speculative read-only futures launched during SSE streaming.
            while let Some((done_idx, done_res)) = spec_futs.next().await {
                if let Ok(exec) = done_res {
                    spec_done.insert(done_idx, exec);
                }
            }
            drop(spec_futs);

            // Pre-tool deterministic Role Policy Guard (subagent allowlist/denylist) +
            // Phase Gate (`Recon -> Plan -> Execute` on Orchestrated turns) & Read-Only Intent Gate.
            let total_wave_calls = tool_calls.len();
            let mut permitted_indexed: Vec<(usize, ToolCall)> =
                Vec::with_capacity(total_wave_calls);
            let mut pre_coerced_ids: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            let mut redirected_indexed: Vec<(usize, ExecutedToolCall)> = Vec::new();
            let mut pre_executed_indexed: Vec<(usize, ExecutedToolCall)> = Vec::new();
            let mut phase_gate_event: Option<(&'static str, String, String)> = None;
            let mut saw_phase_gate_redirect = false;

            for (idx, mut tc) in tool_calls.into_iter().enumerate() {
                if let Some(exec) = spec_done.remove(&idx) {
                    tool_router::emit_replayed_tool_events(self, &session_id, &exec);
                    tool_calls_count += 1;
                    pre_executed_indexed.push((idx, exec));
                    continue;
                }

                // Canonicalize tool-name aliases FIRST (defeats CWE-180: validate-before-canonicalize)
                // so coercion, session scope, phase gating, checkpointing, and wave scheduling all
                // evaluate the exact canonical tool name.
                let canonical = zenko_core::resolve_tool_name_alias(&tc.name);
                if canonical != tc.name {
                    tc.name = canonical.to_string();
                }

                // Schema-guided argument coercion & `_raw` JSON repair runs BEFORE role/policy
                // inspection and wave lock classification so every downstream check sees clean args.
                let (mut coerced_args, mut was_coerced) =
                    self.coerce_tool_call_args_tracked(&tc.name, tc.arguments);
                // 1-Shot GBNF Constrained Repair Micro-Retry on `llama_cpp` when broken `_raw`
                // JSON survived deterministic repair — guarantees valid JSON before tool execution.
                if served_provider == zenko_core::PROVIDER_ID_LLAMA_CPP
                    && let Some(raw_str) = coerced_args
                        .as_object()
                        .filter(|m| m.len() == 1)
                        .and_then(|m| m.get("_raw"))
                        .and_then(Value::as_str)
                        .map(String::from)
                    && let Some(repaired) = self
                        .repair_raw_tool_args_with_gbnf(
                            cfg,
                            &session_id,
                            &served_model,
                            &tc.name,
                            &raw_str,
                            &cancel,
                        )
                        .await
                {
                    coerced_args = repaired;
                    was_coerced = true;
                    turn_json_coercions = turn_json_coercions.saturating_add(1);
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: ORCH_STAGE_MODEL_BOOSTER.into(),
                        tier: orch.triage.tier,
                        detail: format!(
                            "GBNF 1-shot constrained repair healed malformed JSON for `{}`",
                            tc.name
                        ),
                        model: Some(served_model.clone()),
                    });
                }
                tc.arguments = coerced_args;
                if was_coerced {
                    pre_coerced_ids.insert(tc.id.clone());
                }

                if let Err(denied) = session_scope.permits_invocation(&tc.name, &tc.arguments) {
                    redirected_indexed.push((
                        idx,
                        ExecutedToolCall {
                            tool_call_id: tc.id,
                            tool_name: tc.name.clone(),
                            arguments: tc.arguments,
                            output: ToolOutput::err(denied),
                            duration_ms: 0,
                            was_coerced,
                            via_invoke_proxy: false,
                        },
                    ));
                    continue;
                }
                permitted_indexed.push((idx, tc));
            }

            // Two-stage wave ordering: if the model emitted a planning/fast-track tool alongside
            // sibling workspace mutations in the SAME wave (e.g. `session_task(batch)` + `write_file`),
            // run the planning call(s) first and feed their real outcome into `orch.guard` so sibling
            // mutations evaluate against the freshly persisted plan instead of suffering a false redirect.
            if phase_gating_active {
                let has_plan_call = permitted_indexed
                    .iter()
                    .any(|(_, tc)| orchestrator::call_satisfies_plan_gate(&tc.name, &tc.arguments));
                let has_gated_sibling = permitted_indexed.iter().any(|(_, tc)| {
                    !orchestrator::call_satisfies_plan_gate(&tc.name, &tc.arguments)
                        && !matches!(
                            orch.guard
                                .check_pre_tool_phase_gate(true, &tc.name, &tc.arguments),
                            PhaseGateDecision::Allow
                        )
                });
                if has_plan_call && has_gated_sibling {
                    let (plan_stage, rest_stage): (Vec<_>, Vec<_>) =
                        permitted_indexed.into_iter().partition(|(_, tc)| {
                            orchestrator::call_satisfies_plan_gate(&tc.name, &tc.arguments)
                        });
                    permitted_indexed = rest_stage;
                    let plan_calls: Vec<ToolCall> =
                        plan_stage.iter().map(|(_, tc)| tc.clone()).collect();
                    match execute_tool_waves(
                        plan_calls,
                        MAX_PARALLEL_TOOLS,
                        |tc| self.classify_tool_call(cfg, effective_permission, tc),
                        |tc| {
                            let sid = session_id.clone();
                            let ctx_ref = tool_ctx.clone();
                            let cancel_ref = cancel.clone();
                            let pre_coerced = pre_coerced_ids.contains(&tc.id);
                            async move {
                                self.execute_single_tool_call_with_options(
                                    cfg,
                                    &sid,
                                    effective_permission,
                                    &ctx_ref,
                                    opts.headless_no_wait,
                                    tc,
                                    tool_router::DispatchOptions {
                                        pre_coerced,
                                        skip_deferred_activation: false,
                                        suppress_events: false,
                                    },
                                    &cancel_ref,
                                )
                                .await
                            }
                        },
                    )
                    .await
                    {
                        Ok(results) => {
                            tool_calls_count += results.len();
                            for ((idx, _), exec) in plan_stage.into_iter().zip(results) {
                                orch.guard.apply_same_wave_planning_outcome(
                                    &exec.tool_name,
                                    &exec.arguments,
                                    exec.output.is_error,
                                );
                                pre_executed_indexed.push((idx, exec));
                            }
                        }
                        Err(err) => {
                            let abort_msg = match err {
                                ZenkoError::Cancelled => {
                                    "Skipped: tool execution cancelled by user.".to_string()
                                }
                                ref other => format!("Skipped: tool wave aborted ({other})."),
                            };
                            for (_, tc) in plan_stage.iter().chain(permitted_indexed.iter()) {
                                if let Ok(skip_ev) = self.store.append_event(
                                    &session_id,
                                    head_id.as_deref(),
                                    EventRole::Tool,
                                    EventKind::ToolResult,
                                    json!({
                                        "tool_call_id": tc.id,
                                        "tool_name": tc.name,
                                        "content": abort_msg,
                                        "is_error": true,
                                        "diff": Value::Null,
                                        "duration_ms": 0,
                                    }),
                                    &UsageStats::default(),
                                ) {
                                    head_id = Some(skip_ev.id);
                                }
                            }
                            for (_, redir) in &redirected_indexed {
                                if let Ok(skip_ev) = self.store.append_event(
                                    &session_id,
                                    head_id.as_deref(),
                                    EventRole::Tool,
                                    EventKind::ToolResult,
                                    json!({
                                        "tool_call_id": redir.tool_call_id,
                                        "tool_name": redir.tool_name,
                                        "content": redir.output.content,
                                        "is_error": true,
                                        "diff": Value::Null,
                                        "duration_ms": 0,
                                    }),
                                    &UsageStats::default(),
                                ) {
                                    head_id = Some(skip_ev.id);
                                }
                            }
                            return Err(err);
                        }
                    }
                }
            }

            let mut allowed_indexed: Vec<(usize, ToolCall)> =
                Vec::with_capacity(permitted_indexed.len());
            for (idx, tc) in permitted_indexed {
                match phase_gating_active {
                    true => match orch
                        .guard
                        .check_pre_tool_phase_gate(true, &tc.name, &tc.arguments)
                    {
                        PhaseGateDecision::Allow => allowed_indexed.push((idx, tc)),
                        PhaseGateDecision::Redirect {
                            stage,
                            reason,
                            hint,
                        } => {
                            if stage == ORCH_STAGE_PHASE_GATE {
                                saw_phase_gate_redirect = true;
                            }
                            if phase_gate_event.is_none() {
                                phase_gate_event = Some((stage, reason.clone(), hint));
                            }
                            let tool_err = match stage {
                                ORCH_STAGE_INTENT_GATE => format!(
                                    "Read-only intent gate: {reason}. Answer strictly via read-only inspection without mutating files or state."
                                ),
                                _ => format!(
                                    "Phase gate redirect: {reason}. Inspect files with read-only tools, create todos via `session_task(action=\"batch\", tasks=[...])`, or call `invoke_tool(tool=\"zpowers\", args={{\"action\":\"fast_track\",\"reason\":\"...\"}})`."
                                ),
                            };
                            let was_coerced = pre_coerced_ids.contains(&tc.id);
                            redirected_indexed.push((
                                idx,
                                ExecutedToolCall {
                                    tool_call_id: tc.id,
                                    tool_name: tc.name,
                                    arguments: tc.arguments,
                                    output: ToolOutput::err(tool_err),
                                    duration_ms: 0,
                                    was_coerced,
                                    via_invoke_proxy: false,
                                },
                            ));
                        }
                    },
                    false => allowed_indexed.push((idx, tc)),
                }
            }

            if saw_phase_gate_redirect {
                orch.guard.record_phase_gate_nudge();
            }

            if let Some((stage, reason, hint)) = phase_gate_event {
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: stage.into(),
                    tier: orch.triage.tier,
                    detail: reason,
                    model: None,
                });
                pending_orch_hints.push(hint);
            }

            tool_calls_count += allowed_indexed.len();

            // Phase 6 Lazy Pre-Mutation Workspace Checkpoint:
            // Captures at most once per turn right before the first workspace-mutating tool call
            // (file edits, non-read-only shell, worktree merge, or inherited mutating subagent).
            // Never snapshot bare `$HOME` (non-git home directory) so ad-hoc probes stay instant.
            let is_bare_home_non_git = zenko_core::is_user_home_dir(&tool_ctx.workspace_dir)
                && !tool_ctx.workspace_dir.join(".git").exists();
            if cfg.checkpoints.enabled
                && turn_checkpoint_id.is_none()
                && effective_permission != PermissionMode::Plan
                && !is_bare_home_non_git
            {
                let mutating_trigger = allowed_indexed
                    .iter()
                    .find_map(|(_, tc)| is_workspace_mutating_call(tc));
                if let Some(trigger_tool) = mutating_trigger {
                    match self
                        .checkpoints
                        .capture_checkpoint(
                            &cfg.checkpoints,
                            &session_id,
                            &format!("turn_{}", self.turn_seq.load(Ordering::Relaxed)),
                            turn_checkpoint_event_id.clone(),
                            &tool_ctx.workspace_dir,
                            trigger_tool,
                            turn_checkpoint_label.clone(),
                            false,
                        )
                        .await
                    {
                        Ok(cp) => {
                            self.emit(AgentEvent::OrchestratorUpdated {
                                session_id: session_id.clone(),
                                stage: ORCH_STAGE_CHECKPOINT.into(),
                                tier: orch.triage.tier,
                                detail: format!(
                                    "Saved pre-mutation checkpoint {} ({}) before `{trigger_tool}`",
                                    &cp.id[..cp.id.len().min(8)],
                                    cp.backend.as_str()
                                ),
                                model: None,
                            });
                            *turn_checkpoint_id = Some(cp.id);
                        }
                        Err(e) => {
                            warn!(error = %e, "pre-mutation workspace checkpoint skipped");
                        }
                    }
                }
            }

            let executed_allowed: Vec<ExecutedToolCall> = match allowed_indexed.is_empty() {
                true => Vec::new(),
                false => {
                    let calls_to_run: Vec<ToolCall> =
                        allowed_indexed.iter().map(|(_, tc)| tc.clone()).collect();
                    match execute_tool_waves(
                        calls_to_run,
                        MAX_PARALLEL_TOOLS,
                        |tc| self.classify_tool_call(cfg, effective_permission, tc),
                        |tc| {
                            let sid = session_id.clone();
                            let ctx_ref = tool_ctx.clone();
                            let cancel_ref = cancel.clone();
                            let pre_coerced = pre_coerced_ids.contains(&tc.id);
                            async move {
                                self.execute_single_tool_call_with_options(
                                    cfg,
                                    &sid,
                                    effective_permission,
                                    &ctx_ref,
                                    opts.headless_no_wait,
                                    tc,
                                    tool_router::DispatchOptions {
                                        pre_coerced,
                                        skip_deferred_activation: false,
                                        suppress_events: false,
                                    },
                                    &cancel_ref,
                                )
                                .await
                            }
                        },
                    )
                    .await
                    {
                        Ok(results) => results,
                        Err(err) => {
                            // Keep SQLite protocol-valid: every emitted `Assistant(tool_calls)` MUST
                            // have matching `Tool(ToolResult)` events so future turns never 400!
                            let abort_msg = match err {
                                ZenkoError::Cancelled => {
                                    "Skipped: tool execution cancelled by user.".to_string()
                                }
                                ref other => format!("Skipped: tool wave aborted ({other})."),
                            };
                            for (_, exec) in &pre_executed_indexed {
                                if let Ok(done_ev) = self.store.append_event(
                                    &session_id,
                                    head_id.as_deref(),
                                    EventRole::Tool,
                                    EventKind::ToolResult,
                                    json!({
                                        "tool_call_id": exec.tool_call_id,
                                        "tool_name": exec.tool_name,
                                        "content": exec.output.content,
                                        "is_error": exec.output.is_error,
                                        "diff": exec.output.diff,
                                        "duration_ms": exec.duration_ms,
                                    }),
                                    &UsageStats::default(),
                                ) {
                                    head_id = Some(done_ev.id);
                                }
                            }
                            for (_, tc) in &allowed_indexed {
                                if let Ok(skip_ev) = self.store.append_event(
                                    &session_id,
                                    head_id.as_deref(),
                                    EventRole::Tool,
                                    EventKind::ToolResult,
                                    json!({
                                        "tool_call_id": tc.id,
                                        "tool_name": tc.name,
                                        "content": abort_msg,
                                        "is_error": true,
                                        "diff": Value::Null,
                                        "duration_ms": 0,
                                    }),
                                    &UsageStats::default(),
                                ) {
                                    head_id = Some(skip_ev.id);
                                }
                            }
                            for (_, redir) in &redirected_indexed {
                                if let Ok(skip_ev) = self.store.append_event(
                                    &session_id,
                                    head_id.as_deref(),
                                    EventRole::Tool,
                                    EventKind::ToolResult,
                                    json!({
                                        "tool_call_id": redir.tool_call_id,
                                        "tool_name": redir.tool_name,
                                        "content": redir.output.content,
                                        "is_error": true,
                                        "diff": Value::Null,
                                        "duration_ms": 0,
                                    }),
                                    &UsageStats::default(),
                                ) {
                                    head_id = Some(skip_ev.id);
                                }
                            }
                            return Err(err);
                        }
                    }
                }
            };

            let mut ordered_results: Vec<Option<(ExecutedToolCall, bool)>> =
                (0..total_wave_calls).map(|_| None).collect();
            for (idx, exec) in pre_executed_indexed {
                ordered_results[idx] = Some((exec, false));
            }
            for ((idx, _), exec) in allowed_indexed.into_iter().zip(executed_allowed) {
                ordered_results[idx] = Some((exec, false));
            }
            for (idx, redir) in redirected_indexed {
                ordered_results[idx] = Some((redir, true));
            }

            let mut escalate_trigger: Option<(String, String)> = None;
            let mut wave_had_plan_or_mutation = false;
            let mut wave_mutated_files = false;
            let mut wave_updated_tasks = false;
            let mut wave_emitted_plan_note = false;

            for (mut done, was_phase_redirect) in ordered_results.into_iter().flatten() {
                if !was_phase_redirect && !done.output.is_error {
                    let cat = orchestrator::classify_tool_category(&done.tool_name, &done.arguments);
                    if matches!(
                        cat,
                        orchestrator::ToolCategory::Planning | orchestrator::ToolCategory::Mutation
                    ) {
                        wave_had_plan_or_mutation = true;
                    }
                    if cat == orchestrator::ToolCategory::Mutation {
                        wave_mutated_files = true;
                    }
                }
                // Unwrap KV-cache-safe `invoke_tool` proxy so memory deltas, plan updates,
                // and structured branch notes persist identically for deferred tools.
                let (eff_tool_name, eff_tool_args) = match done.tool_name.as_str() {
                    TOOL_INVOKE_TOOL => zenko_core::peek_invoke_proxy_target(&done.arguments)
                        .unwrap_or((done.tool_name.as_str(), &done.arguments)),
                    other => (other, &done.arguments),
                };

                let mutated_memory_surface = !was_phase_redirect
                    && !done.output.is_error
                    && match eff_tool_name {
                        TOOL_MEMORY => {
                            let act = eff_tool_args
                                .get("action")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            is_memory_mutating_action(act)
                        }
                        zenko_core::TOOL_PROJECT_BRAIN => {
                            zenko_core::is_brain_tool_args_mutating(eff_tool_args)
                        }
                        zenko_core::TOOL_KNOWLEDGE_CATALOG => {
                            zenko_core::is_okf_tool_args_mutating(eff_tool_args)
                        }
                        _ => false,
                    };
                if mutated_memory_surface {
                    self.record_memory_delta(
                        &session_id,
                        compact_preview(&done.output.content, 160),
                    );
                }
                if !was_phase_redirect && eff_tool_name == TOOL_PLAN_UPDATE && !done.output.is_error
                    && let Some(plan) = done
                        .output
                        .metadata
                        .as_ref()
                        .and_then(|v| serde_json::from_value::<ExecutionPlan>(v.clone()).ok())
                    {
                        orch.guard.update_active_plan(plan);
                        wave_updated_tasks = true;
                        wave_emitted_plan_note = true;
                    }
                let session_task_mutated = eff_tool_name == TOOL_SESSION_TASK
                    && eff_tool_args
                        .get("action")
                        .and_then(Value::as_str)
                        .and_then(zenko_core::SessionTaskAction::parse)
                        .is_some_and(|act| !matches!(act, zenko_core::SessionTaskAction::List));
                let batch_touched_tasks = eff_tool_name == TOOL_BATCH_TOOLS
                    && eff_tool_args
                        .get("calls")
                        .and_then(Value::as_array)
                        .is_some_and(|calls| {
                            calls.iter().any(|c| {
                                matches!(
                                    c.get("tool").or_else(|| c.get("name")).and_then(Value::as_str),
                                    Some(TOOL_SESSION_TASK | TOOL_PLAN_UPDATE | zenko_core::TOOL_ZPOWERS)
                                )
                            })
                        });
                if !was_phase_redirect
                    && (session_task_mutated
                        || batch_touched_tasks
                        || (eff_tool_name == zenko_core::TOOL_ZPOWERS
                            && eff_tool_args
                                .get("action")
                                .and_then(Value::as_str)
                                .is_some_and(|a| a.eq_ignore_ascii_case("write_plan"))))
                    && !done.output.is_error
                    && let Ok(live_tasks) = self.clarifications.list_session_tasks(&session_id)
                        && let Some(plan) =
                            execution_plan_from_session_tasks(&session.title, &live_tasks)
                        {
                            orch.guard.update_active_plan(plan);
                            wave_updated_tasks = true;
                        }

                if !was_phase_redirect && !done.output.is_error
                    && let Some((stub, saved_tok, short_hash)) =
                        self.prefix_cache.check_or_record_read_chunk(
                            &session_id,
                            &tool_ctx.workspace_dir,
                            eff_tool_name,
                            eff_tool_args,
                            &done.output.content,
                            session_step,
                        )
                {
                    done.output.content = stub;
                    let meta_obj = done
                        .output
                        .metadata
                        .get_or_insert_with(|| json!({}));
                    if let Some(m) = meta_obj.as_object_mut() {
                        m.insert(
                            zenko_core::PREFIX_CACHE_CHUNK_REF_META_KEY.into(),
                            json!({
                                "sha256": short_hash,
                                "tokens_saved": saved_tok,
                            }),
                        );
                        m.insert(
                            zenko_core::PREFIX_CACHE_CHUNK_REF_TOKENS_SAVED_KEY.into(),
                            json!(saved_tok),
                        );
                    }
                    economy_trace.prefix_chunk_ref_hits =
                        economy_trace.prefix_chunk_ref_hits.saturating_add(1);
                    economy_trace.prefix_chunk_ref_tokens_saved = economy_trace
                        .prefix_chunk_ref_tokens_saved
                        .saturating_add(saved_tok);
                }

                if done.was_coerced {
                    turn_json_coercions = turn_json_coercions.saturating_add(1);
                }
                let batch_made_progress = eff_tool_name == TOOL_BATCH_TOOLS
                    && done
                        .output
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("succeeded"))
                        .and_then(Value::as_u64)
                        .is_some_and(|n| n > 0);
                let batch_had_partial_failure = eff_tool_name == TOOL_BATCH_TOOLS
                    && done
                        .output
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("failed"))
                        .and_then(Value::as_u64)
                        .is_some_and(|n| n > 0);
                let effective_is_error = done.output.is_error || batch_had_partial_failure;
                let guard_is_error = done.output.is_error
                    || (batch_had_partial_failure && !batch_made_progress);
                if !was_phase_redirect {
                    match effective_is_error {
                        true => {
                            turn_tool_errors = turn_tool_errors.saturating_add(1);
                            *turn_tool_error_counts
                                .entry(eff_tool_name.to_string())
                                .or_insert(0) += 1;
                            turn_failed_tools.insert(eff_tool_name.to_string());
                            if let Some(drift_hint) =
                                crate::orchestrator::guard::detect_transcription_prefix_drift(
                                    &thinking_buf,
                                    eff_tool_name,
                                    eff_tool_args,
                                    true,
                                )
                            {
                                pending_orch_hints.push(drift_hint);
                            }
                            if let Some(action) = adaptive_loop.on_tool_failure(
                                &self.store,
                                &tool_ctx.workspace_dir,
                                eff_tool_name,
                                eff_tool_args,
                                &done.output.content,
                                booster_profile.compact_rails,
                            ) {
                                self.emit(AgentEvent::OrchestratorUpdated {
                                    session_id: session_id.clone(),
                                    stage: ORCH_STAGE_ADAPTIVE_LOOP.into(),
                                    tier: orch.triage.tier,
                                    detail: action.detail,
                                    model: None,
                                });
                                pending_orch_hints.push(action.hint_xml);
                                // Automatic Strike-2/3 upward model escalation for hard repair steps
                                // (strictly monotonic rank via `escalate_on_pivot`; never downgrades
                                // and never escalates on expected pre-mutation Red-phase test runs).
                                let is_pre_mutation_red_verify = orch.guard.mutated_files_count() == 0
                                    && crate::orchestrator::classify_tool_category(
                                        eff_tool_name,
                                        eff_tool_args,
                                    ) == crate::orchestrator::ToolCategory::Verification;
                                if action.strikes >= MODEL_BOOSTER_ESCALATE_STRIKE_THRESHOLD
                                    && !is_pre_mutation_red_verify
                                    && !orch.has_explicit_model_override
                                    && cfg.orchestrator.enabled
                                    && cfg.orchestrator.adaptive_model_routing
                                {
                                    let (next_model, next_effort, src) = escalate_on_pivot(
                                        cfg,
                                        &model,
                                        reasoning_effort,
                                        false,
                                    );
                                    if next_model != model {
                                        let prev_model = model.clone();
                                        let _ = self
                                            .ensure_local_runtime_for_model(cfg, &next_model)
                                            .await;
                                        model = next_model.clone();
                                        self.update_active_scope_model(&session_id, &model);
                                        context_window = self.resolve_context_window(&model);
                                        reasoning_effort = next_effort;
                                        active_max_tokens = self.effective_output_budget_for_effort(
                                            cfg.provider.max_tokens,
                                            &model,
                                            true,
                                            reasoning_effort,
                                        );
                                        let (esc_provider, esc_bare_model) =
                                            self.resolve_route_target(&model, None);
                                        booster_profile =
                                            crate::adaptive_loop::evaluate_model_booster_profile_for_zmode(
                                                &self.store,
                                                esc_provider.id,
                                                esc_bare_model,
                                                &task_kind,
                                                context_window,
                                                active_zmode,
                                            );
                                        turn_booster_escalations =
                                            turn_booster_escalations.saturating_add(1);
                                        self.emit(AgentEvent::OrchestratorUpdated {
                                            session_id: session_id.clone(),
                                            stage: ORCH_STAGE_MODEL_BOOSTER.into(),
                                            tier: orch.triage.tier,
                                            detail: format!(
                                                "Strike #{} upward escalation: `{prev_model}` -> `{model}` ({src})",
                                                action.strikes
                                            ),
                                            model: Some(model.clone()),
                                        });
                                        pending_orch_hints.push(format!(
                                            "<model_booster_escalation from=\"{prev_model}\" to=\"{model}\" strikes=\"{}\" source=\"{src}\">\nEscalated mid-turn after repeated failure on `{eff_tool_name}`. Inspect root cause cleanly and apply a verified fix.\n</model_booster_escalation>",
                                            action.strikes
                                        ));
                                    }
                                }
                            }
                        }
                        false => {
                            if let Some(loaded_slug) = extract_loaded_skill_slug(
                                eff_tool_name,
                                eff_tool_args,
                                done.output.metadata.as_ref(),
                            ) {
                                adaptive_loop.track_recalled_uri(format!(
                                    "{}skills/{loaded_slug}",
                                    zenko_core::CONTEXT_URI_SCHEME
                                ));
                                self.mark_session_skill_loaded(&session_id, &loaded_slug);
                                turn_loaded_skills.insert(loaded_slug);
                            }
                            if eff_tool_name == zenko_core::TOOL_READ_FILE
                                && let Some(path) =
                                    eff_tool_args.get("path").and_then(Value::as_str)
                            {
                                adaptive_loop.track_recalled_uri(path);
                            }
                            record_tool_provenance_relations(
                                &self.store,
                                &session_id,
                                eff_tool_name,
                                eff_tool_args,
                                done.output.metadata.as_ref(),
                            );
                        }
                    }
                    crate::economy::record_tool_outcome_in_economy_trace(
                        &mut economy_trace,
                        eff_tool_name,
                        eff_tool_args,
                        &done.output,
                    );
                    if eff_tool_name == TOOL_BATCH_TOOLS {
                        unwrap_batch_steps_into_traces(
                            eff_tool_args,
                            done.output.metadata.as_ref(),
                            &mut case_trace,
                            &mut workflow_trace,
                        );
                    } else {
                        case_trace.record_tool_outcome(
                            eff_tool_name,
                            eff_tool_args,
                            done.output.is_error,
                            &done.output.content,
                        );
                    }
                    if eff_tool_name == TOOL_SHELL_EXEC {
                        let cmd = eff_tool_args
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if crate::orchestrator::is_verification_command(cmd) {
                            match done.output.is_error {
                                true => self.prefix_cache.record_verification_failure(
                                    &session_id,
                                    cmd,
                                    &done.tool_call_id,
                                    &done.output.content,
                                ),
                                false => {
                                    let _ =
                                        self.prefix_cache.record_verification_pass(&session_id, cmd);
                                }
                            }
                        }
                    } else if !done.output.is_error
                        && (zenko_core::MUTATING_FILE_TOOLS.contains(&eff_tool_name)
                            || eff_tool_name == zenko_core::TOOL_CODE_REFACTOR)
                    {
                        let mut touched: Vec<String> = Vec::new();
                        for key in ["path", "file_path", "target"] {
                            if let Some(p) = eff_tool_args
                                .get(key)
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                touched.push(p.to_string());
                            }
                        }
                        if !touched.is_empty() {
                            self.prefix_cache
                                .record_post_failure_mutation(&session_id, &touched);
                        }
                    }
                    if eff_tool_name != TOOL_BATCH_TOOLS {
                        workflow_trace.record_tool_outcome_with_meta(
                            eff_tool_name,
                            eff_tool_args,
                            done.output.metadata.as_ref(),
                            done.output.is_error,
                        );
                    }
                    if cfg.economy.enabled
                        && cfg.economy.auto_bloat_hint
                        && !(orch.short_trivial_turn && iter_idx == 0)
                        && let Some(min_hint) = crate::economy::maybe_emit_bloat_hint(
                            active_minimalism_mode,
                            &mut economy_trace,
                        )
                    {
                        self.emit(AgentEvent::OrchestratorUpdated {
                            session_id: session_id.clone(),
                            stage: ORCH_STAGE_MINIMALISM.into(),
                            tier: orch.triage.tier,
                            detail: format!(
                                "Diff minimalism check (+{} / -{} LOC, {} new file(s))",
                                economy_trace.lines_added,
                                economy_trace.lines_deleted,
                                economy_trace.new_files_created
                            ),
                            model: None,
                        });
                        pending_orch_hints.push(min_hint);
                    }
                }

                if !was_phase_redirect
                    && cfg.orchestrator.enabled
                    && cfg.orchestrator.loop_circuit_breaker
                {
                    let had_p90_redirect = orch.guard.p90_redirect_triggered();
                    let phase_before_outcome = orch.guard.phase();
                    let verified_before_outcome = orch.guard.verification_ran();
                    match orch.guard.record_tool_outcome(
                        &done.tool_name,
                        &done.arguments,
                        guard_is_error,
                        &done.output.content,
                        done.output.metadata.as_ref(),
                    ) {
                        GuardVerdict::Continue => {
                            if matches!(
                                phase_before_outcome,
                                zenko_core::OrchestratorPhase::Recon
                                    | zenko_core::OrchestratorPhase::Plan
                            ) && orch.guard.phase() == zenko_core::OrchestratorPhase::Execute
                                && let Some(focus) =
                                    crate::compaction::evaluate_strategic_phase_compaction(
                                        cfg.context.enabled
                                            && cfg.context.strategic_phase_compaction,
                                        crate::compaction::StrategicBoundaryKind::ReconToExecute,
                                        raw_total_tokens,
                                        prefix_tokens,
                                        usable_window,
                                        stage_b_budget,
                                        ckpt_slice.kept_events.len(),
                                        strategic_compactions_this_turn,
                                        pending_compact_request.is_some(),
                                    )
                            {
                                strategic_compactions_this_turn += 1;
                                pending_compact_request = Some(Some(focus));
                                self.emit(AgentEvent::OrchestratorUpdated {
                                    session_id: session_id.clone(),
                                    stage: ORCH_STAGE_COMPACTION.into(),
                                    tier: orch.triage.tier,
                                    detail: format!(
                                        "Strategic phase-boundary compaction scheduled (Recon -> Execute at {:.0}% fill)",
                                        (raw_total_tokens as f64 / usable_window.max(1) as f64)
                                            * 100.0
                                    ),
                                    model: None,
                                });
                            }
                            if !done.output.is_error
                                && !orch.guard.mutated_files_set().is_empty()
                                && (zenko_core::MUTATING_FILE_TOOLS.contains(&eff_tool_name)
                                    || eff_tool_name == TOOL_BATCH_TOOLS
                                    || (eff_tool_name == TOOL_LSP
                                        && is_lsp_tool_args_mutating(eff_tool_args)))
                            {
                                crate::zpowers::record_mutation_if_materialized(
                                    &zpowers_ws,
                                    &zpowers_sid,
                                    &session.title,
                                    session.parent_session_id.as_deref(),
                                    orch.guard.mutated_files_set(),
                                    &cfg.orchestrator.zpowers,
                                );
                            }
                            if eff_tool_name == TOOL_SHELL_EXEC {
                                let cmd = eff_tool_args
                                    .get("command")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let substantive_verified = !done.output.is_error
                                    && !verified_before_outcome
                                    && orch.guard.verification_ran();
                                if crate::orchestrator::is_verification_command(cmd)
                                    || substantive_verified
                                {
                                    crate::zpowers::record_verification_if_materialized(
                                        &zpowers_ws,
                                        &zpowers_sid,
                                        &session.title,
                                        session.parent_session_id.as_deref(),
                                        cmd,
                                        !done.output.is_error,
                                        &done.output.content,
                                        orch.guard.mutated_files_set(),
                                        &cfg.orchestrator.zpowers,
                                    );
                                }
                            }
                        }
                        GuardVerdict::Pivot { reason, mut hint } => {
                            pending_detour_fold = true;
                            if orch.guard.zpowers_debug_triggered() {
                                orch.guard.clear_zpowers_debug_triggered();
                                let _ = crate::zpowers::log_debug_entry(
                                    &zpowers_ws,
                                    &zpowers_sid,
                                    &session.title,
                                    session.parent_session_id.as_deref(),
                                    &format!("Auto-captured 3-strike pivot: {reason}"),
                                    &format!(
                                        "Last failing tool `{}`: {}",
                                        done.tool_name,
                                        compact_preview(&done.output.content, 260)
                                    ),
                                    "Circuit breaker paused mutations; re-evaluate root cause.",
                                    true,
                                    &cfg.orchestrator.zpowers,
                                );
                            }
                            if !had_p90_redirect && orch.guard.p90_redirect_triggered() {
                                economy_trace.loop_guard_interventions =
                                    economy_trace.loop_guard_interventions.saturating_add(1);
                                if cfg.economy.optional_fast_judge
                                    && let Some(judge_note) = self
                                        .run_optional_economy_loop_judge(
                                            cfg,
                                            &repo_scope,
                                            &reason,
                                            &done.tool_name,
                                            &done.output.content,
                                            &cancel,
                                        )
                                        .await
                                {
                                    hint.push_str("\nFast-Judge Diagnosis: ");
                                    hint.push_str(&judge_note);
                                }
                            }
                            let (next_model, next_effort, src) = escalate_on_pivot(
                                cfg,
                                &model,
                                reasoning_effort,
                                orch.has_explicit_model_override,
                            );
                            let switched_model = match next_model != model {
                                true => {
                                    let _ = self
                                        .ensure_local_runtime_for_model(cfg, &next_model)
                                        .await;
                                    context_window = self.resolve_context_window(&next_model);
                                    Some(next_model.clone())
                                }
                                false => None,
                            };
                            model = next_model;
                            self.update_active_scope_model(&session_id, &model);
                            reasoning_effort = next_effort;
                            self.emit(AgentEvent::OrchestratorUpdated {
                                session_id: session_id.clone(),
                                stage: ORCH_STAGE_CIRCUIT_BREAKER.into(),
                                tier: orch.triage.tier,
                                detail: format!("{reason} ({src})"),
                                model: switched_model,
                            });
                            if let Some(focus) =
                                crate::compaction::evaluate_strategic_phase_compaction(
                                    cfg.context.enabled && cfg.context.strategic_phase_compaction,
                                    crate::compaction::StrategicBoundaryKind::DebugPivot,
                                    raw_total_tokens,
                                    prefix_tokens,
                                    usable_window,
                                    stage_b_budget,
                                    ckpt_slice.kept_events.len(),
                                    strategic_compactions_this_turn,
                                    pending_compact_request.is_some(),
                                )
                            {
                                strategic_compactions_this_turn += 1;
                                pending_compact_request = Some(Some(focus));
                                self.emit(AgentEvent::OrchestratorUpdated {
                                    session_id: session_id.clone(),
                                    stage: ORCH_STAGE_COMPACTION.into(),
                                    tier: orch.triage.tier,
                                    detail: format!(
                                        "Strategic phase-boundary compaction scheduled (Debug Pivot at {:.0}% fill)",
                                        (raw_total_tokens as f64 / usable_window.max(1) as f64)
                                            * 100.0
                                    ),
                                    model: None,
                                });
                            }
                            pending_orch_hints.push(hint);
                        }
                        GuardVerdict::Escalate { reason, summary } => {
                            self.emit(AgentEvent::OrchestratorUpdated {
                                session_id: session_id.clone(),
                                stage: ORCH_STAGE_ESCALATED.into(),
                                tier: orch.triage.tier,
                                detail: summary.clone(),
                                model: None,
                            });
                            escalate_trigger = Some((reason, summary));
                        }
                    }
                }

                let mut tool_payload = json!({
                    "tool_call_id": done.tool_call_id,
                    "tool_name": done.tool_name,
                    "content": done.output.content,
                    "is_error": done.output.is_error,
                    "diff": done.output.diff,
                    "duration_ms": done.duration_ms,
                });
                if eff_tool_name != done.tool_name
                    && let Some(obj) = tool_payload.as_object_mut()
                {
                    obj.insert("effective_tool".into(), json!(eff_tool_name));
                }
                if let Some(rl_meta) = done.output.metadata.as_ref().and_then(|m| m.get("read_less"))
                    && let Some(obj) = tool_payload.as_object_mut()
                {
                    obj.insert("read_less".into(), rl_meta.clone());
                }
                if let Some(scoped_meta) = done
                    .output
                    .metadata
                    .as_ref()
                    .and_then(|m| m.get(zenko_core::DOX_SCOPED_RULES_META_KEY))
                    && let Some(obj) = tool_payload.as_object_mut()
                {
                    obj.insert(zenko_core::DOX_SCOPED_RULES_META_KEY.into(), scoped_meta.clone());
                }
                if done
                    .output
                    .metadata
                    .as_ref()
                    .and_then(|m| m.get("vision_attached"))
                    .and_then(Value::as_bool)
                    == Some(true)
                    && let Some(meta) = done.output.metadata.as_ref()
                    && let Some(obj) = tool_payload.as_object_mut()
                {
                    if let Some(paths) = meta
                        .get("preview_image_paths")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToOwned::to_owned)
                                .collect::<Vec<_>>()
                        })
                        .filter(|v| !v.is_empty())
                    {
                        obj.insert("image_path".into(), json!(paths[0]));
                        obj.insert("image_paths".into(), json!(paths));
                    } else if let Some(img_path) = meta
                        .get("preview_image_path")
                        .or_else(|| meta.get("image_path"))
                        .or_else(|| meta.get("path"))
                        .and_then(Value::as_str)
                    {
                        obj.insert("image_path".into(), json!(img_path));
                    }
                }
                let ev = self.store.append_event(
                    &session_id,
                    head_id.as_deref(),
                    EventRole::Tool,
                    EventKind::ToolResult,
                    tool_payload,
                    &UsageStats::default(),
                )?;
                head_id = Some(ev.id);

                // Persist structured orchestrator artifacts strictly onto the active branch
                let note_payload = match (
                    was_phase_redirect,
                    eff_tool_name,
                    done.output.is_error,
                ) {
                    (false, TOOL_RECORD_BRAINSTORM, false) => {
                        if done
                            .output
                            .metadata
                            .as_ref()
                            .and_then(|m| m.get("status"))
                            .and_then(Value::as_str)
                            == Some("committed")
                            && zenko_memory::brain::has_project_brain(&tool_ctx.workspace_dir)
                        {
                            pending_orch_hints.push(format!(
                                "<orchestrator_hint type=\"project_brain_capture\">This repo maintains a Project Brain (`{}/`). If this committed design introduces or reverses a durable architectural decision, persist it via `invoke_tool(tool=\"{}\", ...)` (`update_truth` or `create_page`).</orchestrator_hint>",
                                zenko_core::BRAIN_DIR_NAME,
                                zenko_core::TOOL_PROJECT_BRAIN,
                            ));
                        }
                        done.output.metadata.as_ref().map(|spec| {
                            json!({
                                "note_kind": NOTE_KIND_BRAINSTORM_SPEC,
                                "spec": spec,
                            })
                        })
                    }
                    (false, TOOL_PLAN_UPDATE, false) => done.output.metadata.as_ref().map(|plan| {
                        json!({
                            "note_kind": NOTE_KIND_EXECUTION_PLAN,
                            "plan": plan,
                        })
                    }),
                    (false, TOOL_ASK_USER | TOOL_ASK_CLARIFICATION, false) => {
                        done.output.metadata.as_ref().map(|dec| {
                            json!({
                                "note_kind": NOTE_KIND_CLARIFICATION_DECISION,
                                "decision": dec,
                            })
                        })
                    }
                    (false, TOOL_ORCHESTRATE_CONTROL, false) => {
                        done.output.metadata.as_ref().map(|ctrl| {
                            json!({
                                "note_kind": NOTE_KIND_ORCHESTRATE_CONTROL,
                                "control": ctrl,
                            })
                        })
                    }
                    (false, TOOL_TOOL_SEARCH | zenko_core::TOOL_SKILL_VIEW | zenko_core::TOOL_READ_FILE, false) => done
                        .output
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("activated_tools"))
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .filter(|name| persisted_deferred.insert((*name).to_string()))
                                .map(|name| Value::String(name.to_string()))
                                .collect::<Vec<_>>()
                        })
                        .filter(|newly| !newly.is_empty())
                        .map(|newly| {
                            json!({
                                "note_kind": NOTE_KIND_DEFERRED_TOOLS,
                                "tools": newly,
                            })
                        }),
                    (false, name, false)
                        if !done.via_invoke_proxy
                            && self.tools.is_deferred(name)
                            && persisted_deferred.insert(name.to_string()) =>
                    {
                        Some(json!({
                            "note_kind": NOTE_KIND_DEFERRED_TOOLS,
                            "tools": [name],
                        }))
                    }
                    _ => None,
                };
                if let Some(payload) = note_payload {
                    let note_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::System,
                        EventKind::SystemNote,
                        payload,
                        &UsageStats::default(),
                    )?;
                    head_id = Some(note_ev.id);
                }
                // Persist structured Skill CRUD operations independently so both deferred-tool
                // activation and turn-end WebUI Skill CRUD badges survive reloads seamlessly.
                if !was_phase_redirect
                    && matches!(
                        eff_tool_name,
                        zenko_core::TOOL_SKILL_MANAGE | zenko_core::TOOL_SKILL_COMPILE
                    )
                    && !done.output.is_error
                    && let Some(crud_op) = done
                        .output
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("skill_crud"))
                {
                    let crud_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::System,
                        EventKind::SystemNote,
                        json!({
                            "note_kind": NOTE_KIND_SKILL_CRUD,
                            "op": crud_op,
                        }),
                        &UsageStats::default(),
                    )?;
                    head_id = Some(crud_ev.id);
                }
            }

            if let Some((reason, summary)) = escalate_trigger {
                let halt_message: Option<String> =
                    match opts.headless_no_wait || iter_idx + 1 >= max_iters {
                        true => Some(format!(
                            "Stopped cleanly after circuit-breaker escalation: {summary}"
                        )),
                    false => {
                        let ans = self
                            .clarifications
                            .request_clarification(
                                &session_id,
                                &format!("Execution loop detected: {reason}. How should Zenko proceed?"),
                                &summary,
                                vec![
                                    ClarificationOption {
                                        id: ESCALATION_OPT_PIVOT.into(),
                                        label: "Pivot strategy & retry".into(),
                                        description: "Try a fundamentally different approach or inspect ground truth.".into(),
                                        recommended: true,
                                    },
                                    ClarificationOption {
                                        id: ESCALATION_OPT_STOP.into(),
                                        label: "Stop here & report".into(),
                                        description: "Halt tool execution and summarize the blocker.".into(),
                                        recommended: false,
                                    },
                                ],
                                false,
                                cancel.clone(),
                            )
                            .await?;
                        match ans.selected_option_id.as_str() {
                            ESCALATION_OPT_STOP => Some(format!(
                                "Halted by user after loop escalation: {summary}"
                            )),
                            _ => {
                                orch.guard.reset_after_escalation();
                                let note = ans.custom_answer.unwrap_or_default();
                                pending_orch_hints.push(format!(
                                    "<orchestrator_hint type=\"escalation_guidance\">\n\
                                     User chose `{}` after loop escalation ({reason}). {note} Change strategy fundamentally.\n\
                                     </orchestrator_hint>",
                                    ans.selected_option_id
                                ));
                                None
                            }
                        }
                    }
                };
                if let Some(msg) = halt_message {
                    let halt_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::Assistant,
                        EventKind::Message,
                        json!({
                            "text": msg,
                            "thinking": "",
                            "tool_calls": [],
                            "model": last_served_model,
                            "provider": last_served_provider,
                        }),
                        &UsageStats::default(),
                    )?;
                    self.emit(AgentEvent::TurnCompleted {
                        session_id: session_id.clone(),
                        turn_id: new_id(),
                        event_id: halt_ev.id,
                        usage: UsageStats::default(),
                    });
                    final_assistant_text = msg;
                    ended_with_final_text = true;
                    break;
                }
            }

            // Persist one unified per-turn `execution_plan` snapshot whenever `session_task` or
            // `zpowers.write_plan` mutated the DAG without `plan_update`, so historical turns in
            // WebUI always retain their exact inline todo checklist across multi-turn sessions.
            if wave_updated_tasks && !wave_emitted_plan_note
                && let Some(plan) = orch.guard.active_plan()
                && let Ok(plan_val) = serde_json::to_value(plan)
                && let Ok(note_ev) = self.store.append_event(
                    &session_id,
                    head_id.as_deref(),
                    EventRole::System,
                    EventKind::SystemNote,
                    json!({
                        "note_kind": NOTE_KIND_EXECUTION_PLAN,
                        "plan": plan_val,
                    }),
                    &UsageStats::default(),
                )
            {
                head_id = Some(note_ev.id);
            }

            // Live Todo-DAG drift guard + task-aware pacing: catch both edit waves with stale
            // todos AND prolonged recon/stall loops while open tasks exist, and surface open
            // todos when the turn budget enters the final wrap-up window.
            if cfg.orchestrator.enabled {
                let live_tasks = self
                    .clarifications
                    .list_session_tasks(&session_id)
                    .unwrap_or_default();
                let mut todo_dag_surfaced = false;
                if let Some((detail, drift_hint)) = orch.guard.check_todo_drift(
                    wave_mutated_files,
                    wave_updated_tasks,
                    &live_tasks,
                ) {
                    todo_dag_surfaced = true;
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: ORCH_STAGE_TODO_SYNC.into(),
                        tier: orch.triage.tier,
                        detail,
                        model: None,
                    });
                    pending_orch_hints.push(drift_hint);
                }

                if let Some((detail, hint)) = orch.guard.check_iteration_pacing(
                    true,
                    iter_idx,
                    max_iters,
                    wave_had_plan_or_mutation,
                    &live_tasks,
                    todo_dag_surfaced,
                ) {
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: session_id.clone(),
                        stage: ORCH_STAGE_PACING.into(),
                        tier: orch.triage.tier,
                        detail,
                        model: None,
                    });
                    pending_orch_hints.push(hint);
                }
            }
        }

        // Tool-free final wrap-up synthesis pass if max_iters ended on a tool-calling turn,
        // preventing stale intermediate filler prose from being returned as the final answer.
        if !ended_with_final_text && !cancel.is_cancelled() {
            last_orch_stage = ORCH_STAGE_SYNTHESIS.to_string();
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.clone(),
                stage: ORCH_STAGE_SYNTHESIS.into(),
                tier: orch.triage.tier,
                detail: format!("Max tool iterations ({max_iters}) reached; running tool-free wrap-up synthesis"),
                model: Some(model.clone()),
            });
            let branch_events = self.store.get_active_branch(&session_id)?;
            let ckpt_slice = slice_from_latest_checkpoint(&branch_events);
            let mut raw_messages = events_to_chat_messages_with_reminders(
                &ckpt_slice.kept_events,
                &model,
                &turn_reminders,
            );
            if let Some(ref ckpt) = ckpt_slice.checkpoint {
                prepend_checkpoint_to_messages(&mut raw_messages, ckpt);
            }
            let synth_bpt = self.prefix_cache.calibrated_bpt(&session_id);
            let synth_prefix_tokens =
                estimate_text_tokens_calibrated(&effective_system_prompt, synth_bpt)
                    + estimate_tool_specs_tokens_calibrated(&last_active_tool_specs, synth_bpt);
            // Keep message prefix byte-identical with the preceding iteration on synthesis:
            // strictly replay microcompaction at the exact pinned cut without ever advancing it.
            let mc_messages = match cfg.context.enabled && (last_iter_microcompacted || last_microcompact_cut > 0) {
                true => microcompact_messages_at_pinned_cut(
                    raw_messages,
                    synth_bpt,
                    last_microcompact_cut,
                )
                .0,
                false => raw_messages,
            };
            let mut messages = compact_messages_to_budget_calibrated(
                mc_messages,
                context_window,
                active_max_tokens,
                synth_prefix_tokens,
                cfg.context.compaction_trigger_ratio,
                synth_bpt,
            );
            let synth_live_tasks = self
                .clarifications
                .list_session_tasks(&session_id)
                .unwrap_or_default();
            let open_synth_list: Vec<String> = synth_live_tasks
                .iter()
                .filter(|t| t.status != zenko_core::SessionTaskStatus::Done)
                .map(|t| format!("- `{}` [{}]: {}", t.id, t.status.as_str(), t.title))
                .collect();
            let open_synth_tasks = open_synth_list.len();
            let (verify_ok, verify_failed) = orch.guard.verification_state();
            let mut honesty_notes: Vec<String> = Vec::new();
            if open_synth_tasks > 0 {
                let preview = open_synth_list
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                let more = match open_synth_tasks > 6 {
                    true => format!("\n- ... (+{} more)", open_synth_tasks - 6),
                    false => String::new(),
                };
                honesty_notes.push(format!(
                    "Tracked todos status: {}/{} completed ({open_synth_tasks} still open). Do NOT claim the overall task is fully done while tracked todos remain open — report exact completed vs. remaining status honestly:\n{preview}{more}",
                    synth_live_tasks.len().saturating_sub(open_synth_tasks),
                    synth_live_tasks.len()
                ));
            }
            if orch.guard.mutated_files_count() > 0 && !verify_ok {
                let reason = match verify_failed {
                    true => "your latest verification check FAILED",
                    false => "no passing post-edit verification has been recorded yet",
                };
                honesty_notes.push(format!(
                    "Verification warning: {} file(s) were modified and {reason}. Do NOT claim full completion — state clearly what succeeded, what failed or remains unverified, and the exact next step.",
                    orch.guard.mutated_files_count()
                ));
            }
            let honesty_suffix = match honesty_notes.is_empty() {
                true => String::new(),
                false => format!("\n{}", honesty_notes.join("\n")),
            };
            append_cache_safe_reminder(
                &mut messages,
                format!(
                    "<orchestrator_hint type=\"final_synthesis\">\n\
                     Tool iteration budget ({max_iters}) reached after {tool_calls_count} tool call(s). Tools are disabled for this wrap-up turn — do NOT emit any tool calls.\n\
                     Synthesize a clear, honest final Markdown answer directly from the evidence above.{honesty_suffix}\n\
                     </orchestrator_hint>"
                ),
            );
            messages = sanitize_message_tool_pairs(messages);
            messages = crate::compaction::canonicalize_undeclared_tool_calls_for_wire(
                messages,
                &last_active_tool_specs,
            );
            let effective_effort = match (reasoning_effort, self.resolve_supports_reasoning(&model)) {
                (Some(_), Some(false)) => None,
                (eff, _) => eff,
            };
            let mut synth_attempt = 0usize;
            let mut synth_attempt_bpt = synth_bpt;
            let synth_stream = loop {
                let synth_llama_prefix_toks = estimate_text_tokens_calibrated(
                    &effective_system_prompt,
                    synth_attempt_bpt,
                );
                let (synth_llama_slot, synth_llama_keep) = match cfg.provider.kind == zenko_core::PROVIDER_ID_LLAMA_CPP {
                    true => (
                        Some(zenko_core::compute_deterministic_llama_slot(
                            &session_id,
                            self.local_runtimes.active_llama_slot_count(),
                        )),
                        zenko_core::compute_llama_n_keep(
                            synth_llama_prefix_toks,
                            usize::try_from(context_window).unwrap_or(usize::MAX),
                        ),
                    ),
                    false => (None, None),
                };
                let is_synth_llama = cfg.provider.kind == zenko_core::PROVIDER_ID_LLAMA_CPP;
                let (synth_tools, synth_disable_tools, synth_messages, synth_local_controls) =
                    match is_synth_llama {
                        true => (
                            Vec::new(),
                            false,
                            project_messages_for_tscg_wire(&messages),
                            zenko_core::LocalInferenceControls {
                                omit_temperature: true,
                                thinking_budget_tokens: Some(0),
                                chat_template_kwargs: Some(json!({ "enable_thinking": false })),
                                ..Default::default()
                            },
                        ),
                        false => (
                            last_active_tool_specs.clone(),
                            true,
                            messages.clone(),
                            zenko_core::LocalInferenceControls::default(),
                        ),
                    };
                let synth_req = ChatRequest {
                    session_id: session_id.clone(),
                    model: model.clone(),
                    fallbacks: cfg.provider.fallbacks.clone(),
                    system_prompt: effective_system_prompt.clone(),
                    messages: synth_messages,
                    tools: synth_tools,
                    disable_tool_calls: synth_disable_tools,
                    temperature: cfg.provider.temperature,
                    max_tokens: active_max_tokens,
                    enable_streaming: cfg.provider.enable_streaming,
                    enable_prompt_caching: cfg.provider.enable_prompt_caching,
                    sticky_session_routing: cfg.provider.sticky_session_routing,
                    provider_sort: cfg.provider.provider_sort.clone(),
                    reasoning_effort: effective_effort,
                    prompt_cache_key: last_prompt_cache_key.clone(),
                    output_schema: opts.output_schema.clone(),
                    disable_strict_schemas: false,
                        preserve_vision_payload: false,
                    cache_salt: Some(self.session_kv_cache_salt(&session_id, &model)),
                    skip_kv_cache_save: self.is_session_untrusted_tainted(&session_id)
                        || self.session_quarantined_count(&session_id) > 0,
                    prompt_cache_ttl: cfg.provider.prompt_cache_ttl.clone(),
                    llama_slot_id: synth_llama_slot,
                    llama_n_keep: synth_llama_keep,
                    local_controls: synth_local_controls,
                };
                match self
                    .stream_chat_with_fallbacks_excluding(
                        cfg,
                        synth_req,
                        cancel.clone(),
                        &session_id,
                        orch.triage.tier,
                        &mut turn_excluded_routes,
                    )
                    .await
                {
                    Ok(s) => break Ok(s),
                    Err(err)
                        if is_provider_context_overflow_error(&err)
                            && synth_attempt < zenko_core::COMPACTION_OVERFLOW_MAX_RETRIES =>
                    {
                        let aggressive_ratio = zenko_core::COMPACTION_OVERFLOW_BUDGET_RATIOS
                            .get(synth_attempt)
                            .copied()
                            .or_else(|| zenko_core::COMPACTION_OVERFLOW_BUDGET_RATIOS.last().copied())
                            .unwrap_or(zenko_core::DEFAULT_COMPACTION_TRIGGER_RATIO);
                        synth_attempt += 1;
                        synth_attempt_bpt = (synth_attempt_bpt
                            * zenko_core::COMPACTION_OVERFLOW_BPT_DECAY)
                            .max(zenko_core::TOKEN_CALIBRATION_MIN_BYTES_PER_TOK);
                        let tightened_sys =
                            estimate_text_tokens_calibrated(&effective_system_prompt, synth_attempt_bpt);
                        messages = microcompact_messages_calibrated(
                            messages,
                            context_window,
                            active_max_tokens,
                            tightened_sys,
                            zenko_core::COMPACTION_OVERFLOW_MICRO_TRIGGER,
                            synth_attempt_bpt,
                        )
                        .0;
                        messages = compact_messages_to_budget_calibrated(
                            messages,
                            context_window,
                            active_max_tokens,
                            tightened_sys,
                            aggressive_ratio,
                            synth_attempt_bpt,
                        );
                        messages = sanitize_message_tool_pairs(messages);
                        messages = crate::compaction::canonicalize_undeclared_tool_calls_for_wire(
                            messages,
                            &last_active_tool_specs,
                        );
                    }
                    Err(err) => break Err(err),
                }
            };
            if let Ok(RoutedChatStream {
                mut stream,
                provider_id: synth_provider,
                model_id: synth_model,
            }) = synth_stream
            {
                last_served_provider = synth_provider.clone();
                last_served_model = synth_model.clone();
                let synth_turn_id = new_id();
                let synth_started = std::time::Instant::now();
                let mut synth_think_start: Option<std::time::Instant> = None;
                let mut synth_think_end: Option<std::time::Instant> = None;
                let mut synth_thinking = String::new();
                let mut synth_text = String::new();
                let mut synth_usage = UsageStats::default();
                let mut synth_stream_err: Option<String> = None;
                while let Some(item) = stream.next().await {
                    match item {
                        Ok(delta) => match delta {
                            LlmDelta::Thinking(t) => {
                                let now = std::time::Instant::now();
                                synth_think_start.get_or_insert(now);
                                synth_think_end = Some(now);
                                synth_thinking.push_str(&t);
                                self.emit(AgentEvent::ThinkingDelta {
                                    session_id: session_id.clone(),
                                    turn_id: synth_turn_id.clone(),
                                    text: t,
                                });
                            }
                            LlmDelta::Text(t) => {
                                synth_text.push_str(&t);
                                self.emit(AgentEvent::TextDelta {
                                    session_id: session_id.clone(),
                                    turn_id: synth_turn_id.clone(),
                                    text: t,
                                });
                            }
                            LlmDelta::Usage(u) => synth_usage = u,
                            LlmDelta::ReasoningItem(_)
                            | LlmDelta::ToolCallComplete(_)
                            | LlmDelta::Done { .. } => {}
                        },
                        Err(err) => {
                            synth_stream_err = Some(err.to_string());
                            break;
                        }
                    }
                }
                self.hydrate_usage_cost_for(
                    Some(&synth_provider),
                    &synth_model,
                    &mut synth_usage,
                );
                total_usage.prompt_tokens += synth_usage.prompt_tokens;
                total_usage.completion_tokens += synth_usage.completion_tokens;
                total_usage.cache_read_tokens += synth_usage.cache_read_tokens;
                total_usage.cost_usd += synth_usage.cost_usd;
                if synth_usage.prompt_tokens > 0
                    || synth_usage.completion_tokens > 0
                    || synth_usage.cost_usd > 0.0
                {
                    let _ = self.store.record_usage(
                        &session_id,
                        &synth_provider,
                        &synth_model,
                        &synth_usage,
                    );
                }
                let clean_synth_text = match has_leaked_tool_markup(&synth_text) {
                    true => strip_leaked_tool_markup(&synth_text),
                    false => synth_text,
                };
                if let Some(err_msg) = synth_stream_err {
                    warn!(
                        session_id = %session_id,
                        error = %err_msg,
                        "wrap-up synthesis stream failed; skipping partial assistant persistence"
                    );
                } else if !cancel.is_cancelled() && !clean_synth_text.trim().is_empty() {
                    let synth_duration_ms = synth_started.elapsed().as_millis() as u64;
                    let synth_thinking_ms = match (synth_think_start, synth_think_end) {
                        (Some(start), Some(end)) if !synth_thinking.is_empty() => {
                            end.saturating_duration_since(start).as_millis().max(100) as u64
                        }
                        _ => 0,
                    };
                    let synth_ev = self.store.append_event(
                        &session_id,
                        head_id.as_deref(),
                        EventRole::Assistant,
                        EventKind::Message,
                        json!({
                            "text": clean_synth_text,
                            "thinking": synth_thinking,
                            "tool_calls": [],
                            "model": synth_model,
                            "provider": synth_provider,
                            "duration_ms": synth_duration_ms,
                            "thinking_ms": synth_thinking_ms,
                            "orchestrator_tier": orch.triage.tier,
                            "orchestrator_stage": last_orch_stage,
                        }),
                        &synth_usage,
                    )?;
                    self.emit(AgentEvent::TurnCompleted {
                        session_id: session_id.clone(),
                        turn_id: synth_turn_id,
                        event_id: synth_ev.id,
                        usage: synth_usage,
                    });
                    final_assistant_text = clean_synth_text;
                }
            }
            if final_assistant_text.trim().is_empty() {
                final_assistant_text = format!(
                    "Reached max tool iterations ({max_iters}) after {tool_calls_count} tool calls without a final summary."
                );
            }
        }

        let _ = run_hooks(
            &cfg.hooks,
            &cfg.policy,
            HookEvent::Stop,
            None,
            json!({ "session_id": session_id }),
        )
        .await;

        let is_user_root_session = session.parent_session_id.is_none()
            && !zenko_core::INTERNAL_NON_USER_CHANNELS.contains(&session.channel.as_str());

        if is_user_root_session {
            let lift_scope = zenko_memory::project_scope_for_workspace(&tool_ctx.workspace_dir);
            let live_skills_for_lift =
                self.live_skills_for_workspace(&tool_ctx.workspace_dir, &cfg);
            // Fair skill-attributed turn work tokens (completion output + loaded skill footprint)
            // instead of blaming skills for 50k+ tokens of pre-existing conversation history.
            let loaded_skill_tokens: u64 = turn_loaded_skills
                .iter()
                .filter_map(|slug| {
                    live_skills_for_lift
                        .iter()
                        .find(|s| s.slug.eq_ignore_ascii_case(slug))
                        .map(|s| s.token_estimate as u64)
                })
                .sum();
            let attributed_turn_tokens = total_usage
                .completion_tokens
                .saturating_add(loaded_skill_tokens);
            // Stratify baseline: exclude trivial 0-tool Q&A turns from skill_lift_baselines.
            let record_domain_baseline =
                tool_calls_count > 0 || !turn_recommended_skills.is_empty();
            let per_skill_errors: Option<std::collections::BTreeMap<String, u32>> =
                match turn_loaded_skills.len() > 1 && turn_tool_errors > 0 {
                    true => {
                        let mut map = std::collections::BTreeMap::new();
                        for slug in &turn_loaded_skills {
                            let low = slug.trim().to_ascii_lowercase();
                            let attributed = live_skills_for_lift
                                .iter()
                                .find(|s| s.slug.eq_ignore_ascii_case(&low))
                                .filter(|s| !s.allowed_tools.is_empty())
                                .map(|s| {
                                    s.allowed_tools
                                        .iter()
                                        .filter_map(|t| turn_tool_error_counts.get(t).copied())
                                        .sum::<u32>()
                                })
                                .unwrap_or(turn_tool_errors);
                            map.insert(low, attributed);
                        }
                        Some(map)
                    }
                    false => None,
                };
            let _ = self.store.record_turn_skill_lift_observation_stratified(
                &lift_scope,
                &turn_recommended_skills,
                &turn_loaded_skills,
                per_skill_errors.as_ref(),
                ended_with_final_text,
                turn_tool_errors,
                attributed_turn_tokens,
                record_domain_baseline,
            );
            let _ = self.store.record_turn_context_outcomes(
                adaptive_loop.recalled_uris(),
                ended_with_final_text,
                turn_tool_errors,
            );
            // Update TAME Executor-Evaluator `(utility_ema, safety_ema)` ledger for recalled URIs.
            let tame_utility = match (ended_with_final_text, turn_tool_errors) {
                (true, 0) => 0.90,
                (true, _) => 0.65,
                (false, _) => 0.25,
            };
            let tame_safety = match self.session_quarantined_count(&session_id) > 0 {
                true => 0.70,
                false => 1.0,
            };
            let _ = self.store.record_tame_observations(
                adaptive_loop.recalled_uris(),
                tame_utility,
                tame_safety,
                None,
            );
            let _ = self
                .store
                .record_model_turn_reliability(&ModelTurnObservation {
                    provider_kind: last_served_provider.clone(),
                    model_id: last_served_model.clone(),
                    task_kind: task_kind.clone(),
                    passed: ended_with_final_text,
                    tool_calls: tool_calls_count as u64,
                    tool_errors: u64::from(turn_tool_errors),
                    json_coercions: u64::from(turn_json_coercions),
                    adaptive_retries: u64::from(adaptive_loop.interventions),
                    escalations: u64::from(turn_booster_escalations),
                });
            if ended_with_final_text {
                let known_secrets = self.vault.all_values();
                let _ = crate::case_miner::persist_mined_case(
                    &self.store,
                    &tool_ctx.workspace_dir,
                    &session_id,
                    &case_trace,
                    &known_secrets,
                );
                if turn_tool_errors <= zenko_core::WORKFLOW_MINER_MAX_TURN_ERRORS {
                    let _ = crate::workflow_miner::enrich_host_pattern_from_trace(
                        &self.store,
                        &cfg.policy,
                        &workflow_trace,
                        &known_secrets,
                    );
                    if let Some(draft_wf) = crate::workflow_miner::mine_turn_workflow_trajectory(
                        &self.store,
                        &cfg.policy,
                        &tool_ctx.data_dir,
                        &tool_ctx.workspace_dir,
                        &session_id,
                        &workflow_trace,
                        &known_secrets,
                    ) {
                        self.notify_workflow_updated(
                            &draft_wf.slug,
                            "awm_mined",
                            draft_wf.status.as_str(),
                        );
                        self.emit(AgentEvent::OrchestratorUpdated {
                            session_id: session_id.clone(),
                            stage: zenko_core::ORCH_STAGE_WORKFLOW.into(),
                            tier: orch.triage.tier,
                            detail: format!(
                                "AWM auto-mined draft workflow `zenko://workflows/{}` (approve to activate)",
                                draft_wf.slug
                            ),
                            model: None,
                        });
                    }
                }
            }
            if ended_with_final_text
                && turn_tool_errors >= zenko_core::SKILL_HIGH_FRICTION_ERROR_THRESHOLD
                && tool_calls_count >= zenko_core::SKILL_HIGH_FRICTION_MIN_TOOLS
            {
                let failed_list: Vec<String> = turn_failed_tools.into_iter().collect();
                let loaded_list: Vec<String> = turn_loaded_skills.into_iter().collect();
                let _ = self.store.append_event(
                    &session_id,
                    head_id.as_deref(),
                    EventRole::System,
                    EventKind::SystemNote,
                    json!({
                        "note_kind": NOTE_KIND_FRICTION_SIGNAL,
                        "tool_errors": turn_tool_errors,
                        "tool_calls": tool_calls_count,
                        "failed_tools": failed_list,
                        "loaded_skills": loaded_list,
                    }),
                    &UsageStats::default(),
                );
            }
        }

        if cfg.economy.enabled && is_user_root_session {
            let mut econ_update = crate::economy::after_turn_update(
                &self.store,
                &cfg.economy,
                &session_id,
                &eager_tool_costs,
                &economy_trace,
                tool_calls_count,
                ended_with_final_text,
            );
            econ_update.pruned_deferred_to_next_session = cfg.context.freeze_tool_schemas;
            if let Some(detail) = econ_update.summary_line() {
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.clone(),
                    stage: ORCH_STAGE_ECONOMY.into(),
                    tier: orch.triage.tier,
                    detail,
                    model: None,
                });
            }
        }

        if cfg.memory.dream_enabled && is_user_root_session {
            self.dream_notify.notify_one();
        }

        self.persist_session_prefix_cache(&session_id);
        let mut touched_set: BTreeSet<String> = case_trace.all_mutated_files().into_iter().collect();
        touched_set.extend(orch.guard.mutated_files_set().iter().cloned());
        let touched_files: Vec<String> = touched_set.into_iter().collect();
        Ok(TurnResult {
            session_id,
            reply: final_assistant_text,
            model: last_served_model,
            usage: total_usage,
            tool_calls_count,
            hit_max_iterations: !ended_with_final_text && !cancel.is_cancelled(),
            tool_errors: turn_tool_errors,
            touched_files,
        })
    }

    pub(super) fn classify_tool_call(
        &self,
        cfg: &ZenkoConfig,
        effective_permission: PermissionMode,
        tc: &ToolCall,
    ) -> ToolConcurrency {
        tool_router::classify_tool_call(self, cfg, effective_permission, tc)
    }

    /// Determines whether an incoming streamed `ToolCall` is strictly eligible for speculative
    /// read-only pre-execution while the LLM is still streaming subsequent tool calls.
    ///
    /// Guarantees:
    /// 1. Only pure `ToolConcurrency::Shared` calls passing `ExecPolicy::Allow` (never HITL/Deny/Keyed/Global).
    /// 2. Excludes tools that dispatch nested calls or mutate session state (`STREAMING_PREEXEC_EXCLUDED_TOOLS`).
    /// 3. Enforces alias canonicalization, schema coercion, `SessionToolScope`, and `phase_gating`.
    pub(super) fn check_streaming_preexec_eligible(
        &self,
        cfg: &ZenkoConfig,
        effective_permission: PermissionMode,
        session_scope: &SessionToolScope,
        phase_gating_active: bool,
        guard: &crate::orchestrator::guard::ExecutionGuard,
        mut tc: ToolCall,
    ) -> Option<(ToolCall, bool)> {
        let canonical = zenko_core::resolve_tool_name_alias(&tc.name);
        if canonical != tc.name {
            tc.name = canonical.to_string();
        }
        let (coerced_args, was_coerced) = self.coerce_tool_call_args_tracked(&tc.name, tc.arguments);
        tc.arguments = coerced_args;
        if tc.arguments.get("_raw").is_some() {
            return None;
        }
        if zenko_core::STREAMING_PREEXEC_EXCLUDED_TOOLS.contains(&tc.name.as_str()) {
            return None;
        }
        if tc.name == TOOL_INVOKE_TOOL {
            let (inner_name, inner_args) = zenko_core::peek_invoke_proxy_target(&tc.arguments)?;
            let inner_canon = zenko_core::resolve_tool_name_alias(inner_name);
            if zenko_core::STREAMING_PREEXEC_EXCLUDED_TOOLS.contains(&inner_canon) {
                return None;
            }
            if inner_args.get("_raw").is_some() {
                return None;
            }
            if session_scope
                .permits_invocation(inner_canon, inner_args)
                .is_err()
            {
                return None;
            }
        }
        if session_scope
            .permits_invocation(&tc.name, &tc.arguments)
            .is_err()
        {
            return None;
        }
        if phase_gating_active
            && !matches!(
                guard.check_pre_tool_phase_gate(true, &tc.name, &tc.arguments),
                PhaseGateDecision::Allow
            )
        {
            return None;
        }
        match self.classify_tool_call(cfg, effective_permission, &tc) {
            ToolConcurrency::Shared => Some((tc, was_coerced)),
            ToolConcurrency::Keyed(_) | ToolConcurrency::Global => None,
        }
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_single_tool_call(
        &self,
        cfg: &ZenkoConfig,
        session_id: &str,
        effective_permission: PermissionMode,
        tool_ctx: &ToolContext,
        headless_no_wait: bool,
        tc: ToolCall,
        cancel: &CancellationToken,
    ) -> Result<ExecutedToolCall> {
        self.execute_single_tool_call_with_options(
            cfg,
            session_id,
            effective_permission,
            tool_ctx,
            headless_no_wait,
            tc,
            tool_router::DispatchOptions::default(),
            cancel,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_single_tool_call_with_options(
        &self,
        cfg: &ZenkoConfig,
        session_id: &str,
        effective_permission: PermissionMode,
        tool_ctx: &ToolContext,
        headless_no_wait: bool,
        tc: ToolCall,
        opts: tool_router::DispatchOptions,
        cancel: &CancellationToken,
    ) -> Result<ExecutedToolCall> {
        tool_router::dispatch_tool_call_with_options(
            self,
            cfg,
            session_id,
            effective_permission,
            tool_ctx,
            headless_no_wait,
            tc,
            opts,
            cancel,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn request_hitl_approval(
        &self,
        session_id: &str,
        call_id: &str,
        tool_name: &str,
        args_preview: &str,
        args_hash: &str,
        risk: zenko_core::RiskLevel,
        cancel: &CancellationToken,
    ) -> Result<(String, ApprovalDecision)> {
        let approval_id = new_id();
        let record = ApprovalRecord {
            id: approval_id.clone(),
            session_id: session_id.to_string(),
            call_id: call_id.to_string(),
            tool_name: tool_name.to_string(),
            args_preview: args_preview.to_string(),
            args_hash: args_hash.to_string(),
            risk,
            status: ApprovalStatus::Pending,
            resolved_by: None,
            created_at: Utc::now(),
            resolved_at: None,
        };

        self.store.insert_approval(&record)?;
        self.store
            .update_session_status(session_id, SessionStatus::WaitingApproval)?;
        self.emit(AgentEvent::SessionUpdated {
            session_id: session_id.to_string(),
            status: SessionStatus::WaitingApproval,
            title: None,
        });

        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.pending_approvals.lock() {
            map.insert(approval_id.clone(), (session_id.to_string(), tx));
        }

        self.emit(AgentEvent::ToolApprovalRequested { approval: record });

        let decision = tokio::select! {
            _ = cancel.cancelled() => {
                if let Ok(mut map) = self.pending_approvals.lock() {
                    map.remove(&approval_id);
                }
                let _ = self.store.resolve_approval(&approval_id, ApprovalDecision::Deny, APPROVAL_RESOLVER_CANCELLED);
                return Err(ZenkoError::Cancelled);
            }
            res = tokio::time::timeout(Duration::from_secs(DEFAULT_APPROVAL_TIMEOUT_SECS), rx) => {
                match res {
                    Ok(Ok(d)) => d,
                    _ => {
                        if let Ok(mut map) = self.pending_approvals.lock() {
                            map.remove(&approval_id);
                        }
                        let _ = self.store.resolve_approval(&approval_id, ApprovalDecision::Deny, APPROVAL_RESOLVER_TIMEOUT);
                        ApprovalDecision::Deny
                    }
                }
            }
        };

        self.store
            .update_session_status(session_id, SessionStatus::Running)?;
        self.emit(AgentEvent::SessionUpdated {
            session_id: session_id.to_string(),
            status: SessionStatus::Running,
            title: None,
        });

        Ok((approval_id, decision))
    }

}

/// Deterministic detector for raw unparsed XML/MiniMax tool-call markup leaked into prose.
pub(crate) fn has_leaked_tool_markup(text: &str) -> bool {
    LEAKED_TOOL_MARKUP_MARKERS.iter().any(|marker| text.contains(marker))
}

/// Projects `messages` for `CompactTscgGbnf` mode where OpenAI `tools[]` is intentionally omitted
/// on the wire (respecting `ik_llama.cpp`'s mutual-exclusion invariant between `tools[]` and
/// custom `grammar`): encodes assistant `tool_calls` as `<tool_call>{...}</tool_call>` text and
/// `EventRole::Tool` results as `<tool_response name="...">...</tool_response>` user messages so
/// every Jinja chat template maintains valid role alternation and 100% KV-cache continuity.
fn project_messages_for_tscg_wire(messages: &[ChatMessage]) -> Vec<ChatMessage> {
    let mut out = Vec::with_capacity(messages.len());
    for msg in messages {
        match msg.role {
            EventRole::Assistant if !msg.tool_calls.is_empty() => {
                let mut body = msg.content.clone();
                for tc in &msg.tool_calls {
                    if !body.is_empty() && !body.ends_with('\n') {
                        body.push('\n');
                    }
                    let call_json = json!({
                        "name": tc.name,
                        "arguments": tc.arguments,
                    });
                    body.push_str(&format!(
                        "{}{call_json}{}",
                        zenko_core::GBNF_TOOL_CALL_OPEN_TAG,
                        zenko_core::GBNF_TOOL_CALL_CLOSE_TAG
                    ));
                }
                out.push(ChatMessage {
                    role: EventRole::Assistant,
                    content: body,
                    reasoning_content: msg.reasoning_content.clone(),
                    reasoning_items: Vec::new(),
                    tool_calls: Vec::new(),
                    tool_call_id: None,
                    name: None,
                    images: Vec::new(),
                });
            }
            EventRole::Tool => {
                let tool_name = msg.name.as_deref().unwrap_or("tool");
                let wrapped = format!(
                    "<tool_response name=\"{tool_name}\">\n{}\n</tool_response>",
                    msg.content
                );
                // Merge consecutive tool responses into a single User turn for strict alternation.
                if let Some(prev) = out.last_mut()
                    && prev.role == EventRole::User
                    && prev.content.starts_with("<tool_response ")
                {
                    prev.content.push('\n');
                    prev.content.push_str(&wrapped);
                } else {
                    out.push(ChatMessage {
                        role: EventRole::User,
                        content: wrapped,
                        reasoning_content: None,
                        reasoning_items: Vec::new(),
                        tool_calls: Vec::new(),
                        tool_call_id: None,
                        name: None,
                        images: Vec::new(),
                    });
                }
            }
            _ => out.push(msg.clone()),
        }
    }
    out
}

/// Strips trailing leaked tool-call markup at the earliest marker boundary while preserving
/// any clean prose emitted prior to the leak (zero regex).
pub(crate) fn strip_leaked_tool_markup(text: &str) -> String {
    match LEAKED_TOOL_MARKUP_MARKERS
        .iter()
        .filter_map(|marker| text.find(marker))
        .min()
    {
        Some(idx) => text[..idx].trim_end().to_string(),
        None => text.to_string(),
    }
}

/// Returns `true` when the user prompt requests a broad orientation / overview / inventory
/// (checked deterministically against `CONTEXT_BROAD_ORIENTATION_SIGNALS`, zero regex).
pub(crate) fn is_broad_orientation_prompt(prompt: &str) -> bool {
    let tokens = zenko_memory::tokenize_terms(prompt);
    tokens.iter().any(|tok| {
        zenko_core::CONTEXT_BROAD_ORIENTATION_SIGNALS
            .iter()
            .any(|sig| tok.eq_ignore_ascii_case(sig))
    })
}

/// Unwraps inner `batch_tools` step executions into both `case_trace` and `workflow_trace` so
/// batched edits, verification shells, desktop launches, and research writes are never blind spots
/// for Case Mining or AWM Workflow Mining.
pub(crate) fn unwrap_batch_steps_into_traces(
    batch_args: &Value,
    batch_meta: Option<&Value>,
    case_trace: &mut crate::case_miner::TurnCaseTrace,
    workflow_trace: &mut crate::workflow_miner::TurnWorkflowTrace,
) {
    let calls = batch_args
        .get("calls")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let Some(steps) = batch_meta
        .and_then(|m| m.get("steps"))
        .and_then(Value::as_array)
    else {
        return;
    };
    for step in steps {
        let status = step.get("status").and_then(Value::as_str).unwrap_or("");
        if status.eq_ignore_ascii_case("skipped") {
            continue;
        }
        let is_err = status.eq_ignore_ascii_case("error");
        let idx = step.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let tool_name = step
            .get("tool")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                calls
                    .get(idx)
                    .and_then(|c| c.get("tool").or_else(|| c.get("name")))
                    .and_then(Value::as_str)
            });
        let Some(tool_name) = tool_name else {
            continue;
        };
        let mut inner_args = calls
            .get(idx)
            .and_then(|c| {
                zenko_core::PROXY_ARG_CONTAINER_KEYS
                    .iter()
                    .find_map(|k| c.get(*k))
                    .cloned()
                    .or_else(|| Some(c.clone()))
            })
            .unwrap_or_else(|| json!({}));
        if let Some(cmd) = step.get("shell_command").and_then(Value::as_str)
            && let Some(obj) = inner_args.as_object_mut()
            && !obj.contains_key("command")
        {
            obj.insert("command".into(), Value::String(cmd.to_string()));
        }
        let preview = step
            .get("output_preview")
            .and_then(Value::as_str)
            .unwrap_or("");
        case_trace.record_tool_outcome(tool_name, &inner_args, is_err, preview);
        workflow_trace.record_tool_outcome_with_meta(tool_name, &inner_args, Some(step), is_err);
    }
}

/// Extracts the canonical lowercase skill slug when either `skill_view` or
/// `read_file(path="zenko://skills/<slug>...")` loads a skill so telemetry and
/// `allowed_tools` activation stay unified across both interfaces.
pub(crate) fn extract_loaded_skill_slug(
    tool_name: &str,
    tool_args: &Value,
    metadata: Option<&Value>,
) -> Option<String> {
    let raw = match tool_name {
        zenko_core::TOOL_SKILL_VIEW => metadata
            .and_then(|m| m.get("skill"))
            .and_then(|s| s.get("slug"))
            .and_then(Value::as_str)
            .or_else(|| tool_args.get("slug").and_then(Value::as_str))
            .map(str::to_string),
        zenko_core::TOOL_READ_FILE => {
            let tier_is_l0 = metadata
                .and_then(|m| m.get("tier"))
                .and_then(Value::as_str)
                .is_some_and(|t| t.eq_ignore_ascii_case("l0"))
                || tool_args
                    .get("mode")
                    .and_then(Value::as_str)
                    .is_some_and(|m| m.eq_ignore_ascii_case("l0"));
            if tier_is_l0 {
                None
            } else {
                metadata
                    .and_then(|m| m.get("skill_slug"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            }
        }
        _ => None,
    }?;
    let trimmed = raw.trim();
    match trimmed.is_empty() {
        true => None,
        false => Some(trimmed.to_ascii_lowercase()),
    }
}

/// Automatically records typed cross-store provenance edges (`context_relations`) when
/// knowledge/skill/brain/research mutations succeed during a session (catches both direct
/// tool calls and `invoke_tool` proxies in one centralized place).
pub(crate) fn record_tool_provenance_relations(
    store: &SqliteStore,
    session_id: &str,
    tool_name: &str,
    tool_args: &Value,
    metadata: Option<&Value>,
) {
    let sid = session_id.trim();
    if sid.is_empty() {
        return;
    }
    let session_uri = format!("{}sessions/{sid}", zenko_core::CONTEXT_URI_SCHEME);
    let action = tool_args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    match tool_name {
        zenko_core::TOOL_SKILL_MANAGE => match action.as_str() {
            "create" | "save" | "upsert" | "patch" | "edit" | "write_subfile" | "write_file" => {
                if let Some(slug) = metadata
                    .and_then(|m| m.get("skill_crud"))
                    .and_then(|c| c.get("slug"))
                    .and_then(Value::as_str)
                    .or_else(|| tool_args.get("slug").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let _ = store.upsert_context_relation(
                        &format!("{}skills/{slug}", zenko_core::CONTEXT_URI_SCHEME),
                        &session_uri,
                        zenko_core::ContextRelationKind::DerivedFrom,
                        &format!("Skill {action} during session"),
                        None,
                    );
                    if matches!(action.as_str(), "patch" | "edit" | "save" | "upsert") {
                        let _ = store.record_skill_patch_baseline(slug);
                    }
                }
            }
            "delete" | "remove" => {
                if let Some(slug) = metadata
                    .and_then(|m| m.get("skill_crud"))
                    .and_then(|c| c.get("slug"))
                    .and_then(Value::as_str)
                    .or_else(|| tool_args.get("slug").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let skill_uri = format!(
                        "{}skills/{}",
                        zenko_core::CONTEXT_URI_SCHEME,
                        slug.to_ascii_lowercase()
                    );
                    let _ = store.purge_context_uri(&skill_uri);
                }
            }
            _ => {}
        },
        zenko_core::TOOL_PROJECT_BRAIN => match action.as_str() {
            "create_page" | "update_truth" | "append_timeline" => {
                let root = match tool_args
                    .get("scope")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("hub" | "wiki") => zenko_core::ContextRoot::Wiki,
                    _ => zenko_core::ContextRoot::Brain,
                };
                if let Some(id) = metadata
                    .and_then(|m| m.get("page"))
                    .and_then(|p| p.get("id"))
                    .and_then(Value::as_str)
                    .or_else(|| tool_args.get("id").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let page_uri = format!("{}{}/{id}", zenko_core::CONTEXT_URI_SCHEME, root.as_str());
                    let _ = store.upsert_context_relation(
                        &page_uri,
                        &session_uri,
                        zenko_core::ContextRelationKind::DerivedFrom,
                        &format!("Project Brain {action} during session"),
                        None,
                    );
                    if let Some(affects) = tool_args.get("affects").and_then(Value::as_array) {
                        for aff in affects
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(id))
                            .take(8)
                        {
                            let target_uri = format!(
                                "{}{}/{aff}",
                                zenko_core::CONTEXT_URI_SCHEME,
                                root.as_str()
                            );
                            let _ = store.upsert_context_relation(
                                &page_uri,
                                &target_uri,
                                zenko_core::ContextRelationKind::RelatedTo,
                                "Declared in brain page affects",
                                None,
                            );
                        }
                    }
                }
            }
            _ => {}
        },
        zenko_core::TOOL_RESEARCH_VAULT => match action.as_str() {
            "upsert" | "save" | "create" | "update" | "patch" | "edit" => {
                if let Some(slug) = metadata
                    .and_then(|m| m.get("topic"))
                    .and_then(|t| t.get("slug"))
                    .and_then(Value::as_str)
                    .or_else(|| tool_args.get("slug").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let _ = store.upsert_context_relation(
                        &format!("{}research/{slug}", zenko_core::CONTEXT_URI_SCHEME),
                        &session_uri,
                        zenko_core::ContextRelationKind::DerivedFrom,
                        &format!("Research dossier {action} during session"),
                        None,
                    );
                }
            }
            _ => {}
        },
        zenko_core::TOOL_KNOWLEDGE_CATALOG => match action.as_str() {
            "create" | "update" | "upsert" => {
                if let Some(id) = metadata
                    .and_then(|m| m.get("concept"))
                    .and_then(|c| c.get("id"))
                    .and_then(Value::as_str)
                    .or_else(|| tool_args.get("id").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let _ = store.upsert_context_relation(
                        &format!("{}knowledge/{id}", zenko_core::CONTEXT_URI_SCHEME),
                        &session_uri,
                        zenko_core::ContextRelationKind::DerivedFrom,
                        &format!("OKF concept {action} during session"),
                        None,
                    );
                }
            }
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
mod leak_guard_tests {
    use super::*;

    #[test]
    fn detects_and_strips_minimax_and_xml_leaked_tool_markup() {
        let leaked = "Updating the remaining tasks now.\n]<]minimax[>[<invoke name=\"session_task\">]<]minimax[>[<action>batch]</invoke>";
        assert!(has_leaked_tool_markup(leaked));
        assert_eq!(
            strip_leaked_tool_markup(leaked),
            "Updating the remaining tasks now."
        );

        let pure_leak = "]<]minimax[>[<invoke name=\"write_file\">";
        assert!(has_leaked_tool_markup(pure_leak));
        assert_eq!(strip_leaked_tool_markup(pure_leak), "");

        let xml_leak = "Done!\n<tool_call>{\"name\":\"shell_exec\"}</tool_call>";
        assert!(has_leaked_tool_markup(xml_leak));
        assert_eq!(strip_leaked_tool_markup(xml_leak), "Done!");

        let clean = "All 7 checks passed cleanly.";
        assert!(!has_leaked_tool_markup(clean));
        assert_eq!(strip_leaked_tool_markup(clean), clean);
    }

    #[test]
    fn fallback_usage_cost_applies_cache_read_discount_and_preserves_provider_cost() {
        // 1M total prompt (800k cached @ 0.10x = 80k eff + 200k uncached = 280k eff) * $0.30/M = $0.084
        // + 50k completion * $1.20/M = $0.060 => $0.144 total
        let usage = UsageStats {
            prompt_tokens: 1_000_000,
            completion_tokens: 50_000,
            cache_read_tokens: 800_000,
            cost_usd: 0.0,
        };
        let cost = compute_fallback_usage_cost(&usage, 0.30, 1.20);
        assert!(
            (cost - 0.144).abs() < 1e-9,
            "expected $0.144, got {cost}"
        );

        // Provider-reported non-zero cost is preserved untouched.
        let billed = UsageStats {
            cost_usd: 0.42,
            ..usage
        };
        assert!((compute_fallback_usage_cost(&billed, 0.30, 1.20) - 0.42).abs() < 1e-9);
    }
}
