use super::*;

pub(super) struct RuntimeContextBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeContextBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Option<Arc<AgentRuntime>> {
        self.runtime.get().and_then(Weak::upgrade)
    }
}

#[async_trait]
impl ContextBridge for RuntimeContextBridge {
    fn search_and_activate_deferred_tools(
        &self,
        session_id: &str,
        query: &str,
        limit: usize,
    ) -> Vec<ToolSpec> {
        self.activate_deferred_by_scope(session_id, None, false, &[], Some(query), limit)
    }

    fn activate_deferred_by_scope(
        &self,
        session_id: &str,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
    ) -> Vec<ToolSpec> {
        self.activate_deferred_with_frontier(session_id, toolset, activate_all, names, query, limit)
            .ready_tools
    }

    fn activate_deferred_with_frontier(
        &self,
        session_id: &str,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
    ) -> zenko_core::ReadyFrontierReport {
        let Some(rt) = self.upgrade() else {
            return zenko_core::ReadyFrontierReport::default();
        };
        let scope = rt.effective_session_scope(session_id);
        let demoted = rt.economy_demoted_tools_for_session(session_id);
        let health_multipliers = rt.tool_health.ranking_multipliers();
        let expanded_query = query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| rt.expand_query_with_glossary(q));
        let effective_query = expanded_query.as_deref();
        let jargon_boosts = match effective_query {
            Some(q) if !q.trim().is_empty() => {
                let vocab = rt.tools.known_vocabulary();
                rt.jargon_aligner.compute_boosts(q, &vocab)
            }
            _ => HashMap::new(),
        };
        let graph_boosts = rt
            .last_succeeded_tool(session_id)
            .map(|prev| rt.tool_graph.boosts_after(&prev))
            .unwrap_or_default();
        let overrides = zenko_tools::HybridSearchOverrides {
            health_multipliers,
            jargon_boosts,
            graph_boosts,
        };
        let world = rt.snapshot_session_world_state(session_id);
        let report = rt.tools.select_deferred_with_frontier(
            toolset,
            activate_all,
            names,
            effective_query,
            limit,
            &demoted,
            &scope.availability,
            |spec| scope.permits_spec(spec),
            &overrides,
            &world,
        );
        let selected_names: Vec<String> = report.ready_tools.iter().map(|s| s.name.clone()).collect();
        if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
            rt.set_last_search_query(session_id, q, &selected_names);
        }
        let newly = rt.activate_deferred_tools(session_id, &selected_names);
        if !newly.is_empty() {
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_TOOL_ACTIVATED.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("Activated deferred tool(s): {}", newly.join(", ")),
                model: None,
            });
        }
        report
    }

    fn list_permitted_toolsets(&self, session_id: &str) -> Vec<ToolSetSummary> {
        let Some(rt) = self.upgrade() else {
            return Vec::new();
        };
        let scope = rt.effective_session_scope(session_id);
        let demoted = rt.economy_demoted_tools_for_session(session_id);
        rt.tools
            .list_toolsets_with_demotions(&demoted, &scope.availability, |spec| {
                scope.permits_spec(spec)
            })
    }

    async fn inspect_session_context(&self, session_id: &str) -> Result<ContextBreakdown> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.inspect_session_context(session_id).await
    }

    async fn inspect_token_attribution_and_forecast(
        &self,
        session_id: &str,
        top_k: usize,
        upcoming_turns: usize,
    ) -> Result<zenko_core::ContextAttributionForecast> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.inspect_token_attribution_and_forecast(session_id, top_k, upcoming_turns)
            .await
    }

    async fn request_focused_compaction(
        &self,
        session_id: &str,
        focus_query: Option<&str>,
    ) -> Result<String> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.request_focused_compaction(session_id, focus_query).await
    }

    fn pin_context_with_lease(
        &self,
        session_id: &str,
        target: &str,
        reason: &str,
        ttl_turns: Option<u64>,
    ) -> Result<zenko_core::ContextPinLease> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.pin_context_with_lease(session_id, target, reason, ttl_turns)
    }

    fn unpin_context(&self, session_id: &str, target: &str) -> Result<bool> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.unpin_context(session_id, target)
    }

    fn list_context_pins(&self, session_id: &str) -> Vec<zenko_core::ContextPinLease> {
        let Some(rt) = self.upgrade() else {
            return Vec::new();
        };
        rt.list_context_pins(session_id)
    }

    async fn trigger_markov_horizon_reset(
        &self,
        session_id: &str,
        focus_note: Option<&str>,
    ) -> Result<String> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.trigger_markov_horizon_reset(session_id, focus_note)
            .await
    }

    async fn export_universal_handoff_packet(
        &self,
        session_id: &str,
    ) -> Result<zenko_core::UniversalHandoffPacket> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.export_universal_handoff_packet(session_id).await
    }

    async fn forget_semantic(
        &self,
        session_id: &str,
        query: &str,
        reason: &str,
        dry_run: bool,
    ) -> Result<zenko_core::ErasureReceipt> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.forget_semantic(session_id, query, reason, dry_run).await
    }

    fn register_glossary_link(
        &self,
        source: &str,
        target: &str,
        kind: zenko_core::GlossaryLinkKind,
    ) -> Result<zenko_core::GlossaryLink> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.register_glossary_link(source, target, kind)
    }

    fn list_glossary_links(&self) -> Vec<zenko_core::GlossaryLink> {
        self.upgrade()
            .map(|rt| rt.list_glossary_links())
            .unwrap_or_default()
    }

    async fn retrieve_ranked_context(
        &self,
        session_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<zenko_core::ContextRetrievalReport> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.retrieve_ranked_context(session_id, query, limit).await
    }

    async fn run_harness_audit(
        &self,
        workspace_dir: &std::path::Path,
    ) -> Result<zenko_core::HarnessAuditReport> {
        let Some(rt) = self.upgrade() else {
            return Err(ZenkoError::Config(
                "runtime context bridge unavailable".into(),
            ));
        };
        rt.run_harness_audit(Some(workspace_dir))
    }

    async fn hook_profile_status(&self) -> Option<zenko_core::HookProfileStatus> {
        let rt = self.upgrade()?;
        Some(rt.hook_profile_status())
    }

    async fn recommend_starter_packs(
        &self,
        workspace_dir: &std::path::Path,
    ) -> Option<zenko_core::StarterPackRecommendationReport> {
        let rt = self.upgrade()?;
        Some(rt.recommend_starter_packs(Some(workspace_dir)))
    }
}

/// Leak-free `Weak<AgentRuntime>` bridge executing `batch_tools` through the runtime's
/// full role scope, schema coercion, hooks, ExecPolicy, LSP diagnostics, and 3-state wave scheduler.
pub(super) struct RuntimeBatchBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeBatchBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime batch bridge unavailable".into()))
    }
}

#[async_trait]
impl ToolBatchBridge for RuntimeBatchBridge {
    async fn invoke_single(
        &self,
        ctx: &ToolContext,
        tool: String,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let rt = self.upgrade()?;
        let cfg = rt.config();
        let scope = rt.effective_session_scope(&ctx.session_id);
        let tool = zenko_core::resolve_tool_name_alias(&tool).to_string();
        let (coerced_args, was_coerced) = rt.coerce_tool_call_args_tracked(&tool, args);
        if let Err(denied) = scope.permits_invocation(&tool, &coerced_args) {
            return Ok(ToolOutput::err(denied));
        }
        let exec = rt
            .execute_single_tool_call_with_options(
                &cfg,
                &ctx.session_id,
                scope.permission,
                ctx,
                ctx.headless_no_wait,
                ToolCall::new(format!("invoke_{}", new_id()), tool, coerced_args),
                crate::tool_router::DispatchOptions {
                    pre_coerced: was_coerced,
                    skip_deferred_activation: true,
                    suppress_events: false,
                },
                &cancel,
            )
            .await?;
        Ok(exec.output)
    }

    async fn execute_batch(
        &self,
        ctx: &ToolContext,
        req: BatchToolRequest,
        cancel: CancellationToken,
    ) -> Result<Vec<BatchToolStepOutcome>> {
        let rt = self.upgrade()?;
        let cfg = rt.config();
        let scope = rt.effective_session_scope(&ctx.session_id);
        let total = req.calls.len();
        let known_vault_secrets = rt.vault.all_values();
        let mut bound_vars: HashMap<String, String> = HashMap::new();
        let mut bound_taints: HashMap<String, (zenko_core::ConfidentialityTier, bool)> =
            HashMap::new();

        // Helper closure: propagate joined (Confidentiality, Untrusted) IFC taint from any
        // `${var}` referenced by a downstream step before execution (Code-Mode IFC conservation).
        let propagate_var_taints = |raw_args: &Value,
                                    taints: &HashMap<String, (zenko_core::ConfidentialityTier, bool)>| {
            let mut max_conf = zenko_core::ConfidentialityTier::Public;
            let mut any_untrusted = false;
            for var_name in zenko_tools::batch::referenced_template_vars(raw_args) {
                if let Some(&(c, u)) = taints.get(&var_name) {
                    if c == zenko_core::ConfidentialityTier::Secret {
                        max_conf = zenko_core::ConfidentialityTier::Secret;
                    }
                    any_untrusted |= u;
                }
            }
            if max_conf == zenko_core::ConfidentialityTier::Secret {
                rt.elevate_session_confidentiality(&ctx.session_id, max_conf);
            }
            if any_untrusted {
                rt.mark_session_untrusted_taint(&ctx.session_id);
            }
        };

        let compute_step_taint = |tool_name: &str, raw_output: &str| -> (zenko_core::ConfidentialityTier, bool) {
            let is_non_conf = zenko_core::IFC_NON_CONFIDENTIAL_BUILTIN_TOOLS.contains(&tool_name);
            let conf = match !is_non_conf
                && (zenko_core::contains_high_confidence_secret(raw_output, &known_vault_secrets)
                    || rt.session_confidentiality(&ctx.session_id)
                        == zenko_core::ConfidentialityTier::Secret)
            {
                true => zenko_core::ConfidentialityTier::Secret,
                false => zenko_core::ConfidentialityTier::Public,
            };
            let untrusted = zenko_core::resolve_tool_metadata(tool_name).produces_untrusted_content
                || rt.is_session_untrusted_tainted(&ctx.session_id);
            (conf, untrusted)
        };

        let finalize_step = |idx: usize,
                             exec: crate::runtime::ExecutedToolCall,
                             shell_command: Option<String>,
                             extract_opt: Option<&str>,
                             bind_as: Option<String>,
                             quiet: bool,
                             bound_vars: &mut HashMap<String, String>,
                             bound_taints: &mut HashMap<
            String,
            (zenko_core::ConfidentialityTier, bool),
        >|
         -> BatchToolStepOutcome {
            let raw_output_preview = match exec.tool_name.as_str() == TOOL_SHELL_EXEC {
                true => Some(
                    exec.output
                        .content
                        .chars()
                        .take(ECONOMY_SHELL_OUTPUT_PREVIEW_CHARS)
                        .collect(),
                ),
                false => None,
            };
            let output_dedup_tokens_saved = exec
                .output
                .metadata
                .as_ref()
                .and_then(|m| m.get("output_dedup"))
                .and_then(|od| od.get("tokens_saved"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let read_less_tokens_saved = match output_dedup_tokens_saved > 0 {
                true => 0,
                false => exec
                    .output
                    .metadata
                    .as_ref()
                    .and_then(|m| m.get("read_less"))
                    .and_then(|rl| rl.get("tokens_saved"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            };
            let shunt_tokens_saved = exec
                .output
                .metadata
                .as_ref()
                .and_then(|m| m.get(zenko_core::SHUNT_META_KEY))
                .and_then(|s| s.get(zenko_core::SHUNT_META_FIELD_TOKENS_SAVED))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let ccr_recovery = exec
                .output
                .metadata
                .as_ref()
                .and_then(|m| m.get("ccr_recovery"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let step_taint = compute_step_taint(&exec.tool_name, &exec.output.content);
            let projected = match exec.output.is_error {
                true => exec.output.content,
                false => zenko_tools::batch::extract_step_output(&exec.output.content, extract_opt),
            };
            if !exec.output.is_error
                && let Some(ref var_name) = bind_as
            {
                bound_vars.insert(var_name.clone(), projected.clone());
                bound_taints.insert(var_name.clone(), step_taint);
            }
            let vision_image_path = match exec
                .output
                .metadata
                .as_ref()
                .and_then(|m| m.get("vision_attached"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                true => exec
                    .output
                    .metadata
                    .as_ref()
                    .and_then(|m| m.get("preview_image_path").or_else(|| m.get("path")))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned),
                false => None,
            };
            BatchToolStepOutcome {
                index: idx,
                tool: exec.tool_name,
                is_error: exec.output.is_error,
                skipped: false,
                quiet,
                bound_var: bind_as,
                duration_ms: exec.duration_ms,
                content: projected,
                diff: exec.output.diff,
                shell_command,
                raw_output_preview,
                read_less_tokens_saved,
                output_dedup_tokens_saved,
                shunt_tokens_saved,
                ccr_recovery,
                vision_image_path,
            }
        };

        if req.stop_on_error {
            let mut outcomes = Vec::with_capacity(total);
            let mut halted = false;
            for (idx, item) in req.calls.into_iter().enumerate() {
                if cancel.is_cancelled() {
                    return Err(ZenkoError::Cancelled);
                }
                if halted {
                    outcomes.push(BatchToolStepOutcome {
                        index: idx,
                        tool: item.tool,
                        is_error: false,
                        skipped: true,
                        quiet: item.quiet,
                        bound_var: item.bind_as,
                        duration_ms: 0,
                        content: "Skipped because an earlier batch step failed (`stop_on_error: true`).".into(),
                        diff: None,
                        shell_command: None,
                        raw_output_preview: None,
                        read_less_tokens_saved: 0,
                        output_dedup_tokens_saved: 0,
                        shunt_tokens_saved: 0,
                        ccr_recovery: false,
                        vision_image_path: None,
                    });
                    continue;
                }
                let tool_name = zenko_core::resolve_tool_name_alias(&item.tool).to_string();
                propagate_var_taints(&item.args, &bound_taints);
                let interpolated =
                    zenko_tools::batch::interpolate_args_templates(item.args, &bound_vars);
                let (coerced_args, was_coerced) =
                    rt.coerce_tool_call_args_tracked(&tool_name, interpolated);
                let shell_command = match tool_name.as_str() == TOOL_SHELL_EXEC {
                    true => coerced_args
                        .get("command")
                        .and_then(Value::as_str)
                        .map(String::from),
                    false => None,
                };
                if let Err(denied) = scope.permits_invocation(&tool_name, &coerced_args) {
                    outcomes.push(BatchToolStepOutcome {
                        index: idx,
                        tool: tool_name,
                        is_error: true,
                        skipped: false,
                        quiet: false,
                        bound_var: None,
                        duration_ms: 0,
                        content: denied,
                        diff: None,
                        shell_command: None,
                        raw_output_preview: None,
                        read_less_tokens_saved: 0,
                        output_dedup_tokens_saved: 0,
                        shunt_tokens_saved: 0,
                        ccr_recovery: false,
                        vision_image_path: None,
                    });
                    halted = true;
                    continue;
                }
                let exec = rt
                    .execute_single_tool_call_with_options(
                        &cfg,
                        &ctx.session_id,
                        scope.permission,
                        ctx,
                        ctx.headless_no_wait,
                        ToolCall::new(format!("batch_{}_{}", idx, new_id()), tool_name, coerced_args),
                        crate::tool_router::DispatchOptions {
                            pre_coerced: was_coerced,
                            skip_deferred_activation: true,
                            suppress_events: false,
                        },
                        &cancel,
                    )
                    .await?;
                if exec.output.is_error {
                    halted = true;
                }
                outcomes.push(finalize_step(
                    idx,
                    exec,
                    shell_command,
                    item.extract.as_deref(),
                    item.bind_as,
                    item.quiet,
                    &mut bound_vars,
                    &mut bound_taints,
                ));
            }
            return Ok(outcomes);
        }

        // Dynamic Ready-Frontier DAG Scheduler (zero synchronous level-barriers):
        // Unblocks any dependent step the millisecond its own `${var}` producers complete,
        // while preserving 3-state lock algebra (`Shared` / disjoint `Keyed` / exclusive `Global`)
        // and causal read-after-write / write-after-read ordering.
        let deps = zenko_tools::batch::compute_batch_dag_deps(&req.calls);
        let mut in_degree: Vec<usize> = deps.iter().map(Vec::len).collect();
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); total];
        let mut ready: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        for (idx, step_deps) in deps.iter().enumerate() {
            if step_deps.is_empty() {
                ready.insert(idx);
            } else {
                for &prod in step_deps {
                    dependents[prod].push(idx);
                }
            }
        }

        struct PreparedStep {
            tc: ToolCall,
            was_coerced: bool,
            mode: ToolConcurrency,
            extract: Option<String>,
            bind_as: Option<String>,
            quiet: bool,
        }

        let mut items_by_idx: Vec<Option<zenko_core::BatchToolCallItem>> =
            req.calls.into_iter().map(Some).collect();
        let mut prepared: Vec<Option<PreparedStep>> = (0..total).map(|_| None).collect();
        let mut slots: Vec<Option<BatchToolStepOutcome>> = vec![None; total];
        let mut completed_count = 0usize;

        let mut in_flight_shared = 0usize;
        let mut in_flight_keys: HashSet<zenko_core::ResourceLockKey> = HashSet::new();
        let mut in_flight_global = false;
        let max_parallel = MAX_PARALLEL_TOOLS.max(1);

        let mut join_set: tokio::task::JoinSet<(
            usize,
            ToolCall,
            ToolConcurrency,
            Option<String>,
            Option<String>,
            bool,
            Result<ExecutedToolCall>,
        )> = tokio::task::JoinSet::new();

        while completed_count < total {
            if cancel.is_cancelled() {
                join_set.abort_all();
                return Err(ZenkoError::Cancelled);
            }

            // Prepare any newly unblocked steps once; resolve scope denials immediately so their
            // dependents unblock cleanly without consuming a worker slot.
            let mut newly_denied: Vec<usize> = Vec::new();
            let ready_snapshot: Vec<usize> = ready.iter().copied().collect();
            for idx in ready_snapshot {
                if prepared[idx].is_some() {
                    continue;
                }
                let Some(item) = items_by_idx[idx].take() else {
                    ready.remove(&idx);
                    continue;
                };
                let tool_name = zenko_core::resolve_tool_name_alias(&item.tool).to_string();
                propagate_var_taints(&item.args, &bound_taints);
                let interpolated =
                    zenko_tools::batch::interpolate_args_templates(item.args, &bound_vars);
                let (coerced_args, was_coerced) =
                    rt.coerce_tool_call_args_tracked(&tool_name, interpolated);
                let call_id = format!("batch_{}_{}", idx, new_id());
                let tc = ToolCall::new(call_id, tool_name, coerced_args);
                if let Err(denied) = scope.permits_invocation(&tc.name, &tc.arguments) {
                    ready.remove(&idx);
                    slots[idx] = Some(BatchToolStepOutcome {
                        index: idx,
                        tool: tc.name,
                        is_error: true,
                        skipped: false,
                        quiet: false,
                        bound_var: None,
                        duration_ms: 0,
                        content: denied,
                        diff: None,
                        shell_command: None,
                        raw_output_preview: None,
                        read_less_tokens_saved: 0,
                        output_dedup_tokens_saved: 0,
                        shunt_tokens_saved: 0,
                        ccr_recovery: false,
                        vision_image_path: None,
                    });
                    completed_count += 1;
                    newly_denied.push(idx);
                } else {
                    let mode = rt.classify_tool_call(&cfg, scope.permission, &tc);
                    prepared[idx] = Some(PreparedStep {
                        tc,
                        was_coerced,
                        mode,
                        extract: item.extract,
                        bind_as: item.bind_as,
                        quiet: item.quiet,
                    });
                }
            }
            for done_idx in newly_denied {
                for &dep_idx in &dependents[done_idx] {
                    in_degree[dep_idx] = in_degree[dep_idx].saturating_sub(1);
                    if in_degree[dep_idx] == 0 {
                        ready.insert(dep_idx);
                    }
                }
            }

            // Dispatch compatible ready steps in deterministic ascending index order up to
            // `max_parallel`, respecting causal lock barriers (`Shared` vs `Keyed` vs `Global`).
            let mut deferred_shared = false;
            let mut deferred_keyed = false;
            let mut deferred_global = false;
            let mut launched_ids: Vec<usize> = Vec::new();

            for &idx in &ready {
                let in_flight_total = in_flight_shared
                    + in_flight_keys.len()
                    + usize::from(in_flight_global);
                if in_flight_total >= max_parallel || in_flight_global || deferred_global {
                    break;
                }
                let Some(prep) = prepared[idx].as_ref() else {
                    continue;
                };
                let can_launch = match &prep.mode {
                    ToolConcurrency::Shared => {
                        in_flight_keys.is_empty() && !deferred_keyed
                    }
                    ToolConcurrency::Keyed(k) => {
                        in_flight_shared == 0
                            && !in_flight_keys.contains(k)
                            && !deferred_shared
                    }
                    ToolConcurrency::Global => in_flight_total == 0 && !deferred_shared && !deferred_keyed,
                };
                if !can_launch {
                    match &prep.mode {
                        ToolConcurrency::Shared => deferred_shared = true,
                        ToolConcurrency::Keyed(_) => deferred_keyed = true,
                        ToolConcurrency::Global => deferred_global = true,
                    }
                    continue;
                }
                let Some(step) = prepared[idx].take() else {
                    continue;
                };
                launched_ids.push(idx);
                match &step.mode {
                    ToolConcurrency::Shared => in_flight_shared += 1,
                    ToolConcurrency::Keyed(k) => {
                        in_flight_keys.insert(k.clone());
                    }
                    ToolConcurrency::Global => in_flight_global = true,
                }
                let rt_c = rt.clone();
                let cfg_c = cfg.clone();
                let ctx_c = ctx.clone();
                let cancel_c = cancel.clone();
                let perm = scope.permission;
                let tc_for_exec = step.tc.clone();
                let pre_coerced = step.was_coerced;
                join_set.spawn(async move {
                    let res = rt_c
                        .execute_single_tool_call_with_options(
                            &cfg_c,
                            &ctx_c.session_id,
                            perm,
                            &ctx_c,
                            ctx_c.headless_no_wait,
                            tc_for_exec,
                            crate::tool_router::DispatchOptions {
                                pre_coerced,
                                skip_deferred_activation: true,
                                suppress_events: false,
                            },
                            &cancel_c,
                        )
                        .await;
                    (idx, step.tc, step.mode, step.extract, step.bind_as, step.quiet, res)
                });
            }
            for idx in launched_ids {
                ready.remove(&idx);
            }

            if join_set.is_empty() {
                if !ready.is_empty() {
                    // Defensive progress guard: should never happen since `in_flight_total == 0`
                    // allows any mode to launch, but prevents any theoretical spin.
                    continue;
                }
                break;
            }

            match join_set.join_next().await {
                Some(Ok((idx, tc, mode, extract_opt, bind_as, quiet, exec_res))) => {
                    match mode {
                        ToolConcurrency::Shared => {
                            in_flight_shared = in_flight_shared.saturating_sub(1);
                        }
                        ToolConcurrency::Keyed(k) => {
                            in_flight_keys.remove(&k);
                        }
                        ToolConcurrency::Global => in_flight_global = false,
                    }
                    let exec = match exec_res {
                        Ok(ex) => ex,
                        Err(e) => {
                            join_set.abort_all();
                            return Err(e);
                        }
                    };
                    let shell_command = match exec.tool_name.as_str() == TOOL_SHELL_EXEC {
                        true => tc
                            .arguments
                            .get("command")
                            .and_then(Value::as_str)
                            .map(String::from),
                        false => None,
                    };
                    slots[idx] = Some(finalize_step(
                        idx,
                        exec,
                        shell_command,
                        extract_opt.as_deref(),
                        bind_as,
                        quiet,
                        &mut bound_vars,
                        &mut bound_taints,
                    ));
                    completed_count += 1;
                    for &dep_idx in &dependents[idx] {
                        in_degree[dep_idx] = in_degree[dep_idx].saturating_sub(1);
                        if in_degree[dep_idx] == 0 {
                            ready.insert(dep_idx);
                        }
                    }
                }
                Some(Err(join_err)) => {
                    join_set.abort_all();
                    return Err(ZenkoError::Tool(format!(
                        "batch DAG worker failed: {join_err}"
                    )));
                }
                None => break,
            }
        }

        Ok(slots.into_iter().flatten().collect())
    }
}

/// Leak-free `Weak<AgentRuntime>` bridge connecting Phase 5 subagent tools (`spawn_agent`,
/// `agent_list`, `agent_message`, `agent_wait`, `agent_kill`) to `SubagentSupervisor`.
pub(super) struct RuntimeSubagentBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeSubagentBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime subagent bridge unavailable".into()))
    }
}

#[async_trait]
impl SubagentBridge for RuntimeSubagentBridge {
    async fn evaluate_subagent_split(
        &self,
        req: &SubagentSpawnRequest,
    ) -> Result<zenko_core::SubagentSplitEvaluation> {
        let rt = self.upgrade()?;
        Ok(rt.subagents.evaluate_subagent_split(&rt, req).await)
    }

    async fn spawn_agent(&self, req: SubagentSpawnRequest) -> Result<SubagentRecord> {
        let rt = self.upgrade()?;
        rt.subagents.spawn_agent(&rt, req).await
    }

    fn list_agents(
        &self,
        parent_session_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SubagentRecord>> {
        let rt = self.upgrade()?;
        rt.store.list_subagents(parent_session_id, limit)
    }

    fn get_agent(&self, agent_id: &str) -> Result<Option<SubagentRecord>> {
        let rt = self.upgrade()?;
        rt.store.get_subagent(agent_id)
    }

    async fn send_message(
        &self,
        from_session_id: &str,
        to_session_id: &str,
        message: &str,
        opts: zenko_core::AgentMessageOptions,
    ) -> Result<zenko_core::AgentMailMessage> {
        let rt = self.upgrade()?;
        rt.subagents
            .send_message(&rt, from_session_id, to_session_id, message, opts)
            .await
    }

    async fn wait_agents(
        &self,
        parent_session_id: &str,
        agent_ids: &[String],
        wait_all: bool,
        timeout: Duration,
    ) -> Result<Vec<SubagentRecord>> {
        let rt = self.upgrade()?;
        rt.subagents
            .wait_agents(&rt, parent_session_id, agent_ids, wait_all, timeout)
            .await
    }

    async fn kill_agent(
        &self,
        caller_session_id: &str,
        agent_id: &str,
        remove_worktree: bool,
    ) -> Result<Option<SubagentRecord>> {
        let rt = self.upgrade()?;
        rt.subagents
            .kill_agent(&rt, caller_session_id, agent_id, remove_worktree)
            .await
    }

    async fn inspect_worktree_diff(
        &self,
        caller_session_id: &str,
        agent_id: &str,
    ) -> Result<Option<WorktreeDiffReport>> {
        let rt = self.upgrade()?;
        rt.subagents
            .inspect_worktree_diff(&rt, caller_session_id, agent_id)
            .await
    }

    async fn merge_worktree(
        &self,
        caller_session_id: &str,
        agent_id: &str,
        cleanup: bool,
    ) -> Result<WorktreeDiffReport> {
        let rt = self.upgrade()?;
        rt.subagents
            .merge_worktree(&rt, caller_session_id, agent_id, cleanup)
            .await
    }

    async fn discard_worktree(
        &self,
        caller_session_id: &str,
        agent_id: &str,
    ) -> Result<WorktreeDiffReport> {
        let rt = self.upgrade()?;
        rt.subagents
            .discard_worktree(&rt, caller_session_id, agent_id)
            .await
    }

    async fn prune_orphan_worktrees(&self) -> Result<WorktreePruneReport> {
        let rt = self.upgrade()?;
        rt.subagents.prune_orphan_worktrees(&rt).await
    }
}

/// Leak-free `Weak<AgentRuntime>` bridge connecting Phase 8 `goal_loop` tool to Goal Loop CRUD & execution.
pub(super) struct RuntimeGoalLoopBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeGoalLoopBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime goal loop bridge unavailable".into()))
    }
}

#[async_trait]
impl GoalLoopBridge for RuntimeGoalLoopBridge {
    fn list_goals(&self, limit: usize) -> Result<Vec<GoalLoopRecord>> {
        let rt = self.upgrade()?;
        rt.store.list_goal_loops(limit)
    }

    fn get_goal(&self, id: &str) -> Result<Option<(GoalLoopRecord, Vec<GoalLoopRun>)>> {
        let rt = self.upgrade()?;
        match rt.store.get_goal_loop(id)? {
            Some(g) => {
                let runs = rt
                    .store
                    .list_goal_loop_runs(&g.id, GOAL_LOOP_RUNS_DEFAULT_LIMIT)
                    .unwrap_or_default();
                Ok(Some((g, runs)))
            }
            None => Ok(None),
        }
    }

    fn create_goal(&self, req: GoalLoopCreateRequest) -> Result<GoalLoopRecord> {
        let rt = self.upgrade()?;
        rt.create_goal_loop(req)
    }

    fn update_goal(&self, id: &str, patch: GoalLoopPatch) -> Result<Option<GoalLoopRecord>> {
        let rt = self.upgrade()?;
        rt.update_goal_loop(id, patch)
    }

    async fn trigger_goal_now(&self, id: &str) -> Result<GoalLoopRecord> {
        let rt = self.upgrade()?;
        crate::goals::execute_goal_iteration(&rt, id, CancellationToken::new()).await
    }

    fn delete_goal(&self, id: &str) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.delete_goal_loop(id)
    }
}

/// Leak-free `Weak<AgentRuntime>` bridge connecting the deferred `token_economy` tool in
/// `zenko-tools` to `AgentRuntime` without circular dependencies.
pub(super) struct RuntimeEconomyBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeEconomyBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime economy bridge unavailable".into()))
    }
}

impl EconomyBridge for RuntimeEconomyBridge {
    fn economy_report(&self, workspace_dir: &Path) -> Result<TokenEconomyReport> {
        let rt = self.upgrade()?;
        rt.economy_report(Some(workspace_dir))
    }

    fn add_micro_skill(
        &self,
        workspace_dir: &Path,
        fact: &str,
        failed_cmd: Option<&str>,
        fixed_cmd: Option<&str>,
    ) -> Result<RepoMicroSkill> {
        let rt = self.upgrade()?;
        rt.economy_add_micro_skill(Some(workspace_dir), fact, failed_cmd, fixed_cmd)
    }

    fn retire_micro_skill(&self, id: &str) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.economy_retire_micro_skill(id)
    }

    fn apply_tool_prune(&self, workspace_dir: &Path, tool_name: &str) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.economy_apply_tool_prune(Some(workspace_dir), tool_name)
    }

    fn restore_tool(&self, workspace_dir: &Path, tool_name: &str, pin: bool) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.economy_restore_tool(Some(workspace_dir), tool_name, pin)
    }

    fn reaudit_pruned_tools(&self, workspace_dir: &Path) -> Result<usize> {
        let rt = self.upgrade()?;
        rt.economy_reaudit_tools(Some(workspace_dir))
    }

    fn session_minimalism_mode(&self, session_id: &str) -> CodeMinimalismMode {
        let Ok(rt) = self.upgrade() else {
            return CodeMinimalismMode::default();
        };
        let cfg = rt.config();
        let branch = rt.store.get_active_branch(session_id).unwrap_or_default();
        rt.effective_minimalism_mode(session_id, &cfg, &branch)
    }

    fn update_repo_debt_count(&self, workspace_dir: &Path, debt_count: usize) -> Result<()> {
        let rt = self.upgrade()?;
        let scope = rt.resolve_repo_scope(Some(workspace_dir));
        rt.store.update_repo_debt_count(&scope, debt_count)
    }

    fn discover_missed_savings(
        &self,
        workspace_dir: &Path,
        limit: usize,
    ) -> Result<Vec<zenko_core::MissedSavingsOpportunity>> {
        let rt = self.upgrade()?;
        rt.economy_discover_missed_savings(Some(workspace_dir), limit)
    }

    fn verify_custom_filters(
        &self,
        workspace_dir: &Path,
    ) -> Result<zenko_core::CustomFilterVerifyReport> {
        let rt = self.upgrade()?;
        rt.economy_verify_custom_filters(Some(workspace_dir))
    }
}

/// Leak-free `Weak<AgentRuntime>` bridge connecting the deferred `zpowers` tool in
/// `zenko-tools` to `AgentRuntime`'s per-session `.zenko/sessions/<id>/zpowers/` workspace.
pub(super) struct RuntimeZPowersBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeZPowersBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime zpowers bridge unavailable".into()))
    }
}

#[async_trait]
impl zenko_core::ZPowersBridge for RuntimeZPowersBridge {
    async fn execute_zpowers(
        &self,
        ctx: &ToolContext,
        req: zenko_core::ZPowersActionRequest,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let rt = self.upgrade()?;
        rt.execute_zpowers_action(ctx, req, cancel).await
    }

    fn inspect_session_zpowers(
        &self,
        session_id: &str,
        include_content: bool,
    ) -> Result<zenko_core::ZPowersSessionView> {
        let rt = self.upgrade()?;
        rt.inspect_session_zpowers(session_id, include_content)
    }
}

/// Leak-free `Weak<AgentRuntime>` bridge connecting the deferred `workflow_tool` in
/// `zenko-tools` to `AgentRuntime`'s declarative `zenko://workflows/` DAG store & executor.
pub(super) struct RuntimeWorkflowBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeWorkflowBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime workflow bridge unavailable".into()))
    }
}

#[async_trait]
impl zenko_core::WorkflowBridge for RuntimeWorkflowBridge {
    fn list_workflows(
        &self,
        workspace_dir: &Path,
    ) -> Result<Vec<(zenko_core::WorkflowSpec, zenko_core::WorkflowTelemetry)>> {
        let rt = self.upgrade()?;
        rt.list_workflows(Some(workspace_dir))
    }

    fn get_workflow(
        &self,
        workspace_dir: &Path,
        slug: &str,
    ) -> Result<Option<(zenko_core::WorkflowSpec, zenko_core::WorkflowTelemetry)>> {
        let rt = self.upgrade()?;
        rt.get_workflow(Some(workspace_dir), slug)
    }

    fn save_workflow(
        &self,
        workspace_dir: &Path,
        spec: zenko_core::WorkflowSpec,
        workspace_scope: bool,
    ) -> Result<zenko_core::WorkflowSpec> {
        let rt = self.upgrade()?;
        rt.save_workflow(Some(workspace_dir), spec, workspace_scope)
    }

    fn patch_workflow(
        &self,
        workspace_dir: &Path,
        slug: &str,
        patch: zenko_core::WorkflowPatchSpec,
    ) -> Result<(
        zenko_core::WorkflowSpec,
        Option<zenko_core::WorkflowVersionSnapshot>,
    )> {
        let rt = self.upgrade()?;
        rt.patch_workflow(Some(workspace_dir), slug, patch)
    }

    fn set_workflow_status(
        &self,
        workspace_dir: &Path,
        slug: &str,
        status: zenko_core::WorkflowStatus,
    ) -> Result<zenko_core::WorkflowSpec> {
        let rt = self.upgrade()?;
        rt.set_workflow_status(Some(workspace_dir), slug, status)
    }

    fn approve_workflow(
        &self,
        workspace_dir: &Path,
        slug: &str,
    ) -> Result<zenko_core::WorkflowSpec> {
        let rt = self.upgrade()?;
        rt.approve_workflow(Some(workspace_dir), slug)
    }

    fn delete_workflow(&self, workspace_dir: &Path, slug: &str) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.delete_workflow(Some(workspace_dir), slug)
    }

    fn validate_workflow_policy(&self, spec: &zenko_core::WorkflowSpec) -> Result<()> {
        let rt = self.upgrade()?;
        rt.validate_workflow_policy(spec)
    }

    fn list_workflow_snapshots(
        &self,
        _workspace_dir: &Path,
        slug: Option<&str>,
    ) -> Result<Vec<zenko_core::WorkflowVersionSnapshot>> {
        let rt = self.upgrade()?;
        rt.list_workflow_snapshots(slug)
    }

    fn rollback_workflow(
        &self,
        workspace_dir: &Path,
        snapshot_id: &str,
    ) -> Result<zenko_core::WorkflowSpec> {
        let rt = self.upgrade()?;
        rt.rollback_workflow(Some(workspace_dir), snapshot_id)
    }

    fn list_workflow_runs(
        &self,
        slug: Option<&str>,
        limit: usize,
    ) -> Result<Vec<zenko_core::WorkflowRunRecord>> {
        let rt = self.upgrade()?;
        rt.list_workflow_runs(slug, limit)
    }

    async fn run_workflow(
        &self,
        slug: &str,
        goal_override: Option<&str>,
        session_id: Option<&str>,
        workspace_dir: &Path,
        resume_run_id: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<zenko_core::WorkflowRunRecord> {
        let rt = self.upgrade()?;
        rt.run_workflow(
            slug,
            goal_override,
            session_id,
            Some(workspace_dir),
            resume_run_id,
            cancel,
        )
        .await
    }
}

/// Runtime bridge connecting deferred `host_env` and `desktop_open` tools in `zenko-tools`
/// to `AgentRuntime`'s Host Environment Registry and detached GUI launcher.
pub(super) struct RuntimeHostEnvBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeHostEnvBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime host env bridge unavailable".into()))
    }
}

#[async_trait]
impl zenko_core::HostEnvBridge for RuntimeHostEnvBridge {
    fn host_snapshot(&self, ensure_fresh: bool) -> Result<zenko_core::HostSnapshot> {
        let rt = self.upgrade()?;
        rt.host_snapshot(ensure_fresh)
    }

    fn refresh_host(&self) -> Result<zenko_core::HostSnapshot> {
        let rt = self.upgrade()?;
        rt.refresh_host_environment()
    }

    fn find_apps(
        &self,
        query: Option<&str>,
        category: Option<&str>,
        limit: usize,
    ) -> Result<Vec<zenko_core::HostApp>> {
        let rt = self.upgrade()?;
        let _ = rt.host_snapshot(true)?;
        let cat = category.map(zenko_core::HostAppCategory::parse);
        rt.store.list_host_apps(query, cat, limit)
    }

    fn find_dirs(&self, query: Option<&str>, limit: usize) -> Result<Vec<zenko_core::HostDirBookmark>> {
        let rt = self.upgrade()?;
        let _ = rt.host_snapshot(true)?;
        rt.store.list_host_dirs(query, limit)
    }

    fn bookmark_dir(
        &self,
        alias: &str,
        path: &str,
        category: &str,
        tags: Vec<String>,
        trust_tier: zenko_core::HostDirTrustTier,
        source: zenko_core::HostDirSource,
        description: &str,
    ) -> Result<zenko_core::HostDirBookmark> {
        let rt = self.upgrade()?;
        rt.bookmark_host_dir(alias, path, category, tags, trust_tier, source, description)
    }

    fn remove_dir_bookmark(&self, alias: &str) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.store.delete_host_dir(alias)
    }

    fn pin_app(
        &self,
        app_id: &str,
        pinned: bool,
        category_override: Option<zenko_core::HostAppCategory>,
    ) -> Result<Option<zenko_core::HostApp>> {
        let rt = self.upgrade()?;
        rt.store.pin_host_app(app_id, pinned, category_override)
    }

    fn list_patterns(
        &self,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<zenko_core::HostAppPattern>> {
        let rt = self.upgrade()?;
        rt.store.list_host_app_patterns(query, limit)
    }

    fn record_pattern(
        &self,
        intent_key: &str,
        label: &str,
        target_kind: &str,
        app_id: &str,
        dir_alias: Option<&str>,
        command_template: Vec<String>,
        notes: &str,
        detach_gui: bool,
        succeeded: bool,
    ) -> Result<zenko_core::HostAppPattern> {
        let rt = self.upgrade()?;
        rt.store.record_host_app_pattern(
            intent_key,
            label,
            target_kind,
            app_id,
            dir_alias,
            &command_template,
            notes,
            detach_gui,
            succeeded,
        )
    }

    fn forget_pattern(&self, intent_key: &str) -> Result<bool> {
        let rt = self.upgrade()?;
        rt.store.delete_host_app_pattern(intent_key)
    }

    async fn desktop_open(
        &self,
        req: zenko_core::HostDesktopOpenRequest,
        cancel: CancellationToken,
    ) -> Result<zenko_core::HostDesktopOpenOutcome> {
        let rt = self.upgrade()?;
        rt.desktop_open(req, cancel).await
    }
}

/// Bridge connecting `skill_eval` in `zenko-tools` to `AgentRuntime`'s SkillOpt evaluation,
/// paired A/B `evalkit`, full health report, regression rollback, and Sleep cycle.
pub(super) struct RuntimeSkillOptBridge {
    runtime: OnceLock<Weak<AgentRuntime>>,
}

impl RuntimeSkillOptBridge {
    pub(super) fn new() -> Self {
        Self {
            runtime: OnceLock::new(),
        }
    }

    pub(super) fn bind(&self, weak: Weak<AgentRuntime>) {
        let _ = self.runtime.set(weak);
    }

    fn upgrade(&self) -> Result<Arc<AgentRuntime>> {
        self.runtime
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| ZenkoError::Config("runtime skill_opt bridge unavailable".into()))
    }
}

#[async_trait]
impl zenko_core::SkillOptBridge for RuntimeSkillOptBridge {
    fn full_skill_health(&self) -> Result<zenko_core::SkillHealthReport> {
        let rt = self.upgrade()?;
        rt.skill_health_report()
    }

    async fn run_skill_eval(
        &self,
        slug: Option<&str>,
        workspace_dir: &Path,
        run_verifiers: bool,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value> {
        let rt = self.upgrade()?;
        let cfg = rt.config();
        let snaps = zenko_memory::SnapshotManager::new(cfg.resolved_data_dir(), workspace_dir)
            .with_hub_dir(cfg.resolved_hub_dir());
        let catalog = snaps.list_skills_with_config(&cfg.skills)?;
        let known_tools: std::collections::BTreeSet<String> =
            rt.tools.specs().into_iter().map(|s| s.name).collect();
        let secrets = rt.vault.all_values();

        let targets: Vec<&zenko_memory::SkillDoc> = match slug {
            Some(want) => catalog
                .iter()
                .filter(|s| s.slug.eq_ignore_ascii_case(want))
                .collect(),
            None => catalog.iter().collect(),
        };
        if let Some(want) = slug
            && targets.is_empty()
        {
            return Err(ZenkoError::NotFound(format!("skill `{want}` not found")));
        }

        let mut results = Vec::new();
        for sk in targets {
            let trig = crate::skill_lift::load_skill_eval_contract(sk).map(|contract| {
                crate::skill_lift::evaluate_skill_trigger_contract(sk, &contract, &catalog)
            });
            let quality = zenko_memory::score_skill_quality(
                sk,
                &catalog,
                Some(&known_tools),
                None,
                cfg.skills.opt.quality_min_score,
            );
            let mut tasks: Vec<(zenko_core::SkillEvalSplit, zenko_core::SkillEvalTaskSpec)> = rt
                .store
                .list_skill_eval_tasks(Some(&sk.slug), None, 40)
                .unwrap_or_default()
                .into_iter()
                .map(|r| (r.split, r.spec))
                .collect();
            if tasks.is_empty()
                && let Some(c) = crate::skill_lift::load_skill_eval_contract(sk)
            {
                for t in c.tasks {
                    tasks.push((crate::skill_opt::assign_eval_split(&t.id), t));
                }
            }
            let verifier_eval = match !tasks.is_empty() && (run_verifiers || slug.is_some()) {
                true => Some(
                    crate::skill_opt::score_skill_candidate_ab(
                        sk,
                        sk,
                        &catalog,
                        Some(&known_tools),
                        &tasks,
                        &cfg.skills.opt,
                        &cfg.policy,
                        &secrets,
                        workspace_dir,
                        run_verifiers,
                        &cancel,
                    )
                    .await,
                ),
                false => None,
            };
            if slug.is_some() || trig.is_some() || verifier_eval.is_some() {
                results.push(serde_json::json!({
                    "slug": sk.slug,
                    "quality": quality,
                    "trigger_replay": trig,
                    "task_eval": verifier_eval,
                }));
            }
        }
        Ok(serde_json::json!({
            "evaluated": results.len(),
            "run_verifiers": run_verifiers,
            "results": results,
        }))
    }

    async fn compare_skill_candidate(
        &self,
        slug: &str,
        candidate_content: Option<&str>,
        proposal_id: Option<&str>,
        workspace_dir: &Path,
        cancel: CancellationToken,
    ) -> Result<zenko_core::EvalKitComparison> {
        let rt = self.upgrade()?;
        let cfg = rt.config();
        let snaps = zenko_memory::SnapshotManager::new(cfg.resolved_data_dir(), workspace_dir)
            .with_hub_dir(cfg.resolved_hub_dir());
        let catalog = snaps.list_skills_with_config(&cfg.skills)?;
        let baseline = catalog
            .iter()
            .find(|s| s.slug.eq_ignore_ascii_case(slug))
            .ok_or_else(|| ZenkoError::NotFound(format!("skill `{slug}` not found")))?;

        let mut candidate = baseline.clone();
        if let Some(pid) = proposal_id {
            let prop = rt
                .store
                .get_skill_patch_proposal(pid)?
                .ok_or_else(|| ZenkoError::NotFound(format!("proposal `{pid}` not found")))?;
            if !baseline.content.contains(&prop.old_text) {
                return Err(ZenkoError::Tool(format!(
                    "proposal `{pid}` `old_text` no longer matches `{slug}`"
                )));
            }
            candidate.content = baseline.content.replacen(&prop.old_text, &prop.new_text, 1);
            candidate.token_estimate = zenko_memory::estimate_tokens(&candidate.content);
        } else if let Some(body) = candidate_content {
            candidate.content = body.to_string();
            candidate.token_estimate = zenko_memory::estimate_tokens(&candidate.content);
        } else {
            return Err(ZenkoError::Tool(
                "`compare` requires either `proposal_id` or `candidate_content`".into(),
            ));
        }

        let known_tools: std::collections::BTreeSet<String> =
            rt.tools.specs().into_iter().map(|s| s.name).collect();
        let secrets = rt.vault.all_values();
        let mut tasks: Vec<(zenko_core::SkillEvalSplit, zenko_core::SkillEvalTaskSpec)> = rt
            .store
            .list_skill_eval_tasks(Some(slug), None, 40)
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.split, r.spec))
            .collect();
        if tasks.is_empty()
            && let Some(c) = crate::skill_lift::load_skill_eval_contract(baseline)
        {
            for t in c.tasks {
                tasks.push((crate::skill_opt::assign_eval_split(&t.id), t));
            }
        }

        Ok(crate::skill_opt::score_skill_candidate_ab(
            baseline,
            &candidate,
            &catalog,
            Some(&known_tools),
            &tasks,
            &cfg.skills.opt,
            &cfg.policy,
            &secrets,
            workspace_dir,
            false,
            &cancel,
        )
        .await)
    }

    async fn run_sleep_cycle(
        &self,
        workspace_dir: &Path,
        dry_run: bool,
        _cancel: CancellationToken,
    ) -> Result<zenko_core::SkillOptSleepSummary> {
        let rt = self.upgrade()?;
        let cfg = rt.config();
        let snaps = zenko_memory::SnapshotManager::new(cfg.resolved_data_dir(), workspace_dir)
            .with_hub_dir(cfg.resolved_hub_dir());
        let secrets = rt.vault.all_values();
        let summary = crate::skill_opt::run_skillopt_sleep_stage0(
            &rt.store,
            &snaps,
            &cfg.skills,
            workspace_dir,
            &secrets,
            dry_run,
        )?;
        for slug in &summary.regressed_rolled_back {
            rt.notify_skill_updated(slug, "auto_rollback", "active");
        }
        Ok(summary)
    }

    fn rollback_regressed_skills(&self) -> Result<Vec<String>> {
        let rt = self.upgrade()?;
        let cfg = rt.config();
        let secrets = rt.vault.all_values();
        let rolled = crate::skill_opt::check_and_rollback_regressed_skills(
            &rt.store,
            &rt.snapshots,
            &cfg.skills,
            &secrets,
        )?;
        for slug in &rolled {
            rt.notify_skill_updated(slug, "auto_rollback", "active");
        }
        Ok(rolled)
    }
}

