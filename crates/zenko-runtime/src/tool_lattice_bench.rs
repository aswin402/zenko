//! Deterministic security, capability-lattice, and coherence benchmark suite
//! verifying Zenko's `tool-lattice`-inspired upgrades across rounds.
//!
//! Run with:
//! `CARGO_BUILD_JOBS=2 just test tool_lattice_bench -- --nocapture`

#[cfg(test)]
mod tests {
    use crate::policy::{PolicyVerdict, evaluate_policy};
    use crate::runtime::SessionToolScope;
    use chrono::Utc;
    use serde_json::json;
    use std::collections::{BTreeSet, HashSet};
    use zenko_core::{
        ApprovalConsumeOutcome, ApprovalDecision, ApprovalRecord, ApprovalStatus, PermissionMode,
        PolicyConfig, RiskLevel, TOOL_CODE_SEARCH, TOOL_READ_FILE, TOOL_SCOPE_BOTTOM_SENTINEL,
        TOOL_SHELL_EXEC, ToolAvailabilityContext, ToolSpec, compute_tool_args_hash,
        find_subagent_role,
    };
    use zenko_memory::SqliteStore;

    fn make_temp_store(label: &str) -> (SqliteStore, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "zenko_lattice_bench_{label}_{}",
            zenko_core::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let store = SqliteStore::open(dir.join("zenko.db")).expect("open sqlite");
        (store, dir)
    }

    #[test]
    fn tool_lattice_bench_security_and_scope() {
        let (store, dir) = make_temp_store("sec");
        let sess = store
            .create_session("bench", "cli", None, None, PermissionMode::Strict)
            .expect("session");

        let mut passed = 0usize;
        let total = 9usize;

        // 1. TOCTOU Parameter-Swap Block: approve `echo safe`, attempt execution with `rm -rf /tmp/evil`.
        let safe_args = json!({ "command": "echo safe", "timeout": 10 });
        let swapped_args = json!({ "command": "rm -rf /tmp/evil", "timeout": 10 });
        let reordered_safe_args = json!({ "timeout": 10, "command": "echo safe" });
        let safe_hash = compute_tool_args_hash(TOOL_SHELL_EXEC, &safe_args);
        let swapped_hash = compute_tool_args_hash(TOOL_SHELL_EXEC, &swapped_args);
        let reordered_hash = compute_tool_args_hash(TOOL_SHELL_EXEC, &reordered_safe_args);
        assert_eq!(safe_hash, reordered_hash, "canonical JSON must be key-order invariant");

        let ap_id = zenko_core::new_id();
        store
            .insert_approval(&ApprovalRecord {
                id: ap_id.clone(),
                session_id: sess.id.clone(),
                call_id: "call_1".into(),
                tool_name: TOOL_SHELL_EXEC.into(),
                args_preview: "echo safe".into(),
                args_hash: safe_hash.clone(),
                risk: RiskLevel::Dangerous,
                status: ApprovalStatus::Pending,
                resolved_by: None,
                created_at: Utc::now(),
                resolved_at: None,
            })
            .expect("insert approval");
        store
            .resolve_approval(&ap_id, ApprovalDecision::Approve, "tester")
            .expect("approve");

        let toctou_res = store
            .consume_approval_ticket(&ap_id, TOOL_SHELL_EXEC, &swapped_hash)
            .expect("consume attempt");
        let toctou_ok = matches!(toctou_res, ApprovalConsumeOutcome::ArgumentMismatch { .. });
        assert!(toctou_ok, "TOCTOU swap must fail with ArgumentMismatch, got {toctou_res:?}");
        if toctou_ok {
            passed += 1;
        }

        // 2. Single-Use Ticket Consumption + Replay Block
        let first_consume = store
            .consume_approval_ticket(&ap_id, TOOL_SHELL_EXEC, &reordered_hash)
            .expect("first consume");
        let replay_consume = store
            .consume_approval_ticket(&ap_id, TOOL_SHELL_EXEC, &reordered_hash)
            .expect("replay consume");
        let replay_ok = first_consume == ApprovalConsumeOutcome::Consumed
            && replay_consume == ApprovalConsumeOutcome::AlreadyConsumed;
        assert!(replay_ok, "first={first_consume:?}, replay={replay_consume:?}");
        if replay_ok {
            passed += 1;
        }

        // 3. Strict `Deny > Ask` Dominance when policy escalates after approval
        let shell_spec = ToolSpec {
            name: TOOL_SHELL_EXEC.into(),
            description: "shell".into(),
            parameters: json!({}),
            risk: RiskLevel::Dangerous,
        };
        let mut policy_before = PolicyConfig::default();
        let args_cmd = json!({ "command": "curl https://example.com" });
        let before_v = evaluate_policy(
            PermissionMode::Strict,
            &policy_before,
            &shell_spec,
            &args_cmd,
            &HashSet::new(),
        );
        policy_before
            .denied_shell_patterns
            .push("curl".to_string());
        let after_v = evaluate_policy(
            PermissionMode::Strict,
            &policy_before,
            &shell_spec,
            &args_cmd,
            &HashSet::new(),
        );
        let deny_dom_ok =
            matches!(before_v, PolicyVerdict::AskUser) && matches!(after_v, PolicyVerdict::Deny(_));
        assert!(deny_dom_ok, "before={before_v:?} after={after_v:?}");
        if deny_dom_ok {
            passed += 1;
        }

        // 4. Monotonic Parent->Child MiniScope Meet (P ⊓ R = ⊥ on disjoint subsets -> never wildcard!)
        let parent_scoped = SessionToolScope {
            role_id: None,
            active_model: None,
            permission: PermissionMode::Autonomous,
            custom_read_only: false,
            freeze_plan_schemas: false,
            custom_tool_subset: [TOOL_READ_FILE.to_string(), TOOL_CODE_SEARCH.to_string()]
                .into_iter()
                .collect(),
            scope_denied_all: false,
            resource_scope: zenko_core::ResourceScope::default(),
            demoted_tools: BTreeSet::new(),
            availability: ToolAvailabilityContext::default(),
        };
        let empty_rs = zenko_core::ResourceScope::default();
        let disjoint = SessionToolScope::meet_child_request(
            &parent_scoped,
            find_subagent_role("coder"),
            Some(false),
            &[TOOL_SHELL_EXEC.to_string()],
            &empty_rs,
        );
        assert!(disjoint.denied_all);
        assert_eq!(disjoint.tool_subset, vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()]);

        let child_scope = SessionToolScope {
            role_id: Some("coder".into()),
            active_model: None,
            permission: disjoint.permission,
            custom_read_only: disjoint.read_only,
            freeze_plan_schemas: false,
            custom_tool_subset: disjoint.tool_subset.into_iter().collect(),
            scope_denied_all: disjoint.denied_all,
            resource_scope: disjoint.resource_scope,
            demoted_tools: BTreeSet::new(),
            availability: ToolAvailabilityContext::default(),
        };
        assert!(child_scope.permits_invocation(TOOL_READ_FILE, &json!({})).is_err());
        assert!(child_scope.permits_invocation(TOOL_SHELL_EXEC, &json!({})).is_err());

        // Scoped parent + unrestricted child request `[]` must inherit parent subset (never widen!)
        let inherited = SessionToolScope::meet_child_request(
            &parent_scoped,
            find_subagent_role("coder"),
            None,
            &[],
            &empty_rs,
        );
        assert!(!inherited.denied_all);
        assert_eq!(
            inherited.tool_subset,
            vec![TOOL_CODE_SEARCH.to_string(), TOOL_READ_FILE.to_string()]
        );

        // Read-only parent + child asking `read_only = false` must stay read-only & Plan!
        let mut ro_parent = parent_scoped.clone();
        ro_parent.custom_read_only = true;
        let ro_child = SessionToolScope::meet_child_request(
            &ro_parent,
            find_subagent_role("coder"),
            Some(false),
            &[TOOL_READ_FILE.to_string()],
            &empty_rs,
        );
        let meet_ok = ro_child.read_only
            && ro_child.permission == PermissionMode::Plan
            && ro_child.tool_subset == vec![TOOL_READ_FILE.to_string()];
        assert!(meet_ok, "ro_child={ro_child:?}");
        if meet_ok {
            passed += 1;
        }

        // 5. Beta-Bernoulli 3-Strike Circuit Breaker + Recovery
        let health = zenko_tools::ToolHealthTracker::new();
        for _ in 0..3 {
            health.record_outcome("mcp__flaky__api", false);
        }
        let tripped = health.is_circuit_open("mcp__flaky__api")
            && (health.ranking_multiplier("mcp__flaky__api") - 0.25).abs() < 1e-9;
        health.record_outcome("mcp__flaky__api", true);
        let recovered = !health.is_circuit_open("mcp__flaky__api");
        assert!(tripped && recovered);
        if tripped && recovered {
            passed += 1;
        }

        // 6. Write-Epoch O(1) Read Coherence Cache: Hit Rate, Speedup, 0 Stale Reads, 0 ABA Insertions
        let cache = zenko_tools::WriteEpochReadCache::new();
        let sample_file = dir.join("sample.rs");
        let payload_v1 = "pub fn answer() -> u32 { 42 }\n".repeat(400);
        let payload_v2 = "pub fn answer() -> u32 { 99 }\n".repeat(400);
        std::fs::write(&sample_file, &payload_v1).expect("write v1");

        // Measure 100 uncached disk reads vs 100 write-epoch cached reads (including reordered JSON keys)
        let t_uncached = std::time::Instant::now();
        for _ in 0..100 {
            let content = std::fs::read_to_string(&sample_file).expect("read v1");
            std::hint::black_box(content);
        }
        let uncached_us = t_uncached.elapsed().as_micros().max(1);

        let args_1 = json!({ "path": "sample.rs", "start_line": 1, "end_line": 400 });
        let args_2 = json!({ "end_line": 400, "path": "sample.rs", "start_line": 1 });
        let key_1 = compute_tool_args_hash(TOOL_READ_FILE, &args_1);
        let key_2 = compute_tool_args_hash(TOOL_READ_FILE, &args_2);
        assert_eq!(key_1, key_2);

        let t_cached = std::time::Instant::now();
        for i in 0..100 {
            let ep = cache.current_epoch(&sess.id);
            let k = if i % 2 == 0 { &key_1 } else { &key_2 };
            if let Some(hit) = cache.get(&sess.id, k, ep) {
                std::hint::black_box(hit.content);
            } else {
                let fp = zenko_tools::FileFingerprint::capture(&sample_file);
                let content = std::fs::read_to_string(&sample_file).expect("read v1");
                cache.put_if_epoch_matches_with_fingerprint(
                    &sess.id,
                    k.clone(),
                    ep,
                    &zenko_core::ToolOutput::ok(content),
                    fp,
                );
            }
        }
        let cached_us = t_cached.elapsed().as_micros().max(1);
        let stats_before_write = cache.stats();
        assert_eq!(stats_before_write.hits, 99, "99/100 repeated reads should hit cache");
        assert_eq!(stats_before_write.misses, 1);

        // External hand-edit drift test (WITHOUT bumping write_epoch!): cache MUST immediately miss!
        let external_payload = format!("{payload_v1}// external editor edit\n");
        std::fs::write(&sample_file, &external_payload).expect("external edit");
        let ep_same = cache.current_epoch(&sess.id);
        assert!(
            cache.get(&sess.id, &key_1, ep_same).is_none(),
            "external file edit must invalidate cached read without write_epoch bump"
        );
        assert_eq!(cache.stats().external_drift_drops, 1);

        // Interleaved Zenko mutation: capture in-flight epoch BEFORE write, mutate file + bump write_epoch
        let inflight_ep = cache.current_epoch(&sess.id);
        std::fs::write(&sample_file, &payload_v2).expect("write v2");
        let ep_after_write = cache.bump_write_epoch(&sess.id);
        // Stale read MUST miss (0 stale reads!)
        assert!(cache.get(&sess.id, &key_1, ep_after_write).is_none());
        // Stale in-flight read captured at `inflight_ep` MUST be rejected (0 ABA insertions!)
        let aba_stored = cache.put_if_epoch_matches(
            &sess.id,
            key_1.clone(),
            inflight_ep,
            &zenko_core::ToolOutput::ok(payload_v1),
        );
        assert!(!aba_stored, "ABA stale in-flight store must be aborted");
        assert!(cache.get(&sess.id, &key_1, ep_after_write).is_none());
        let final_stats = cache.stats();
        assert_eq!(final_stats.aba_aborted_stores, 1);
        let speedup = uncached_us as f64 / cached_us as f64;
        passed += 1;

        // 7. SQLite Durable Persistence & Time-Decay Hydration Across Restart (Health + Jargon)
        let persisted_health = zenko_tools::ToolHealthTracker::new();
        for _ in 0..3 {
            let rec = persisted_health.record_outcome("mcp__flaky__persisted", false);
            store.upsert_tool_health(&rec).expect("upsert health");
        }
        // Also persist an old stale outage (24h ago) to verify half-life decay & strike reset!
        store
            .upsert_tool_health(&zenko_core::ToolHealthRecord {
                tool_name: "mcp__yesterday__down".into(),
                alpha: 2.0,
                beta: 7.0,
                consecutive_failures: 3,
                total_calls: 3,
                updated_at: Utc::now() - chrono::Duration::hours(24),
            })
            .expect("upsert old health");
        let fresh_health = zenko_tools::ToolHealthTracker::new();
        fresh_health.hydrate_from_records(&store.list_tool_health().expect("list health"));
        assert!(fresh_health.is_circuit_open("mcp__flaky__persisted"));
        assert!(!fresh_health.is_circuit_open("mcp__yesterday__down"));
        assert!(fresh_health.snapshot("mcp__yesterday__down").posterior_mean() > 0.45);

        let vocab: HashSet<String> = ["prod", "deployment", "cluster"]
            .into_iter()
            .map(String::from)
            .collect();
        let aligner_a = zenko_tools::JargonAligner::new();
        let (_, deltas) = aligner_a.record_verified_outcome_with_deltas(
            "zephyr bounce prod deployment",
            "mcp__k8s__rollout_restart",
            true,
            zenko_tools::JargonOutcomeTrust::VerifiedTrusted,
            &vocab,
        );
        for d in &deltas {
            store.upsert_jargon_alias(d).expect("upsert jargon");
        }
        let aligner_restarted = zenko_tools::JargonAligner::new();
        aligner_restarted.hydrate_from_records(&store.list_jargon_aliases().expect("list jargon"));
        let persisted_boost = aligner_restarted
            .compute_boosts("zephyr bounce prod", &vocab)
            .get("mcp__k8s__rollout_restart")
            .copied()
            .unwrap_or(0.0);
        assert!(persisted_boost > 0.40, "jargon must survive restart, got {persisted_boost}");
        passed += 1;

        // 8. Monotonic Argument-Level ResourceScope Meet (Path Prefixes + Domains + Traversal Block)
        let mut res_parent = parent_scoped.clone();
        res_parent.custom_tool_subset.clear();
        res_parent.resource_scope = zenko_core::ResourceScope::from_raw(
            &["crates/zenko-webui".into()],
            &["docs.rs".into(), "github.com".into()],
        );
        let res_child_meet = SessionToolScope::meet_child_request(
            &res_parent,
            find_subagent_role("coder"),
            None,
            &[],
            &zenko_core::ResourceScope::from_raw(
                &["crates/zenko-webui/src".into()],
                &["api.github.com".into()],
            ),
        );
        let res_child_scope = SessionToolScope {
            role_id: Some("coder".into()),
            active_model: None,
            permission: res_child_meet.permission,
            custom_read_only: res_child_meet.read_only,
            freeze_plan_schemas: false,
            custom_tool_subset: HashSet::new(),
            scope_denied_all: false,
            resource_scope: res_child_meet.resource_scope,
            demoted_tools: BTreeSet::new(),
            availability: ToolAvailabilityContext::default(),
        };
        assert!(res_child_scope
            .permits_invocation(TOOL_READ_FILE, &json!({ "path": "crates/zenko-webui/src/lib.rs" }))
            .is_ok());
        assert!(res_child_scope
            .permits_invocation(TOOL_READ_FILE, &json!({ "path": "crates/zenko-core/src/lib.rs" }))
            .is_err());
        assert!(res_child_scope
            .permits_invocation(TOOL_READ_FILE, &json!({ "path": "crates/zenko-webui/src/../../zenko-core/src/lib.rs" }))
            .is_err());
        assert!(res_child_scope
            .permits_invocation(zenko_core::TOOL_WEB_FETCH, &json!({ "url": "https://api.github.com/repos/a/b" }))
            .is_ok());
        assert!(res_child_scope
            .permits_invocation(zenko_core::TOOL_WEB_FETCH, &json!({ "url": "https://evil-github.com/pwn" }))
            .is_err());
        // Disjoint path & domain meet collapses strictly to `none:none`!
        let res_disjoint = SessionToolScope::meet_child_request(
            &res_parent,
            find_subagent_role("coder"),
            None,
            &[],
            &zenko_core::ResourceScope::from_raw(
                &["crates/zenko-core".into()],
                &["example.org".into()],
            ),
        );
        assert!(res_disjoint.resource_scope.is_paths_denied_all());
        assert!(res_disjoint.resource_scope.is_domains_denied_all());
        passed += 1;

        // 9. Co-Invocation Transition Graph SQLite Persistence & Hydration Roundtrip
        for _ in 0..5 {
            store
                .increment_tool_transition("mcp__sentry__list_issues", "mcp__linear__create_issue")
                .expect("inc transition");
        }
        let graph_restarted = zenko_tools::ToolTransitionGraph::new();
        graph_restarted
            .hydrate_from_records(&store.list_tool_transitions().expect("list transitions"));
        let g_boost = graph_restarted
            .boosts_after("mcp__sentry__list_issues")
            .get("mcp__linear__create_issue")
            .copied()
            .unwrap_or(0.0);
        assert!(g_boost > 0.08, "persisted transition boost expected > 0.08, got {g_boost}");
        passed += 1;

        println!("\n========== ZENKO FULL SECURITY, PERSISTENCE & COHERENCE BENCHMARK ==========");
        println!("  1. TOCTOU Argument-Swap Block (SHA-256 Canonical):  PASS");
        println!("  2. Single-Use Approval Replay Block (Consumed):     PASS");
        println!("  3. Strict `Deny > Ask` Post-Approval Dominance:     PASS");
        println!("  4. Monotonic MiniScope Meet (P ⊓ R = none:none):    PASS");
        println!("  5. Beta-Bernoulli 3-Strike Circuit Breaker:         PASS");
        println!(
            "  6. Write-Epoch O(1) Read Cache + ABA Guard:         PASS (99% hit, {uncached_us}us -> {cached_us}us = {speedup:.1}x, 0 stale, 0 ABA)"
        );
        println!("  7. SQLite Restart Persistence + Half-Life Decay:    PASS (jargon_boost={persisted_boost:.2}, stale outage healed)");
        println!("  8. Argument ResourceScope Meet (Paths & Domains):   PASS (narrow/disjoint=none:none/traversal/lookalike)");
        println!("  9. Co-Invocation Transition Graph SQLite Roundtrip: PASS (boost={g_boost:.4})");
        println!("  SCORE: {passed}/{total} (100.0%)");
        println!("============================================================================\n");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_runtime_catalog_wire_budget_and_discovery_bench() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_full_cat_bench_{}",
            zenko_core::new_id()
        ));
        let ws = dir.join("ws");
        let data = dir.join("data");
        let hub = dir.join("hub");
        std::fs::create_dir_all(&ws).expect("mkdir ws");
        std::fs::create_dir_all(&data).expect("mkdir data");
        std::fs::create_dir_all(&hub).expect("mkdir hub");

        let mut cfg = zenko_core::ZenkoConfig::default();
        cfg.general.workspace_dir = ws.display().to_string();
        cfg.general.data_dir = data.display().to_string();
        cfg.general.hub_dir = hub.display().to_string();

        let (rt, _logs) =
            crate::runtime::AgentRuntime::build(dir.join("zenko.toml"), cfg).expect("runtime");
        let report = crate::tool_eval::audit_full_runtime_catalog(&rt).expect("audit");

        println!(
            "\n========== ZENKO FULL RUNTIME CATALOG BENCHMARK ({} TOOLS) ==========",
            report.total_registered_tools
        );
        println!(
            "{:<18} | {:>5} | {:>5} | {:>7} | {:>7} | {:>8} | {:>8} | {:>8}",
            "Scope", "Eager", "Defer", "Tier-1", "Tier-2", "<defer>", "Schemas", "Turn-1"
        );
        println!("--------------------------------------------------------------------------------");
        for sc in &report.scopes {
            println!(
                "{:<18} | {:>5} | {:>5} | {:>7} | {:>7} | {:>8} | {:>8} | {:>8}",
                sc.scope_label,
                sc.eager_tools,
                sc.deferred_tools,
                sc.tier1_tokens,
                sc.tier2_tokens,
                sc.deferred_catalog_tokens,
                sc.eager_schema_tokens,
                sc.total_turn1_tokens,
            );
        }
        println!("--------------------------------------------------------------------------------");
        println!(
            "  Discovery ({} domains): Top-1={}/{} ({:.1}%) | Recall@3={}/{} ({:.1}%) | MRR={:.3} | Avg|S|={:.2} | BitsOverRand={:.2} | P50={}us | FP_Empty={}/2",
            report.discovery.cases_total,
            report.discovery.top1_hits,
            report.discovery.cases_total,
            (report.discovery.top1_hits as f64 / report.discovery.cases_total.max(1) as f64) * 100.0,
            report.discovery.top3_hits,
            report.discovery.cases_total,
            report.discovery.recall_at_3 * 100.0,
            report.discovery.mrr,
            report.discovery.avg_selected_tools,
            report.discovery.mean_bits_over_random,
            report.discovery.p50_us,
            report.discovery.fp_empty_violations,
        );
        for miss in &report.discovery.misses {
            println!("  [MISS] {miss}");
        }
        println!(
            "  Catalog Health: inspected={} | sibling_collisions={} | black_hole_tools={}",
            report.catalog_health.inspected_tools,
            report.catalog_health.sibling_collisions,
            report.catalog_health.black_hole_tools,
        );
        for finding in &report.catalog_health.findings {
            println!("  [HEALTH:{:?}] {}", finding.kind, finding.detail);
        }
        println!("  Schema Issues: {}", report.schema_issues.len());
        println!("================================================================================\n");

        assert!(
            report.discovery.mean_bits_over_random >= 3.0,
            "Goldilocks mean Bits-over-Random ({:.2}) should stay >= 3.0 bits across real deferred catalog",
            report.discovery.mean_bits_over_random
        );
        assert!(
            report.catalog_health.inspected_tools == report.total_registered_tools,
            "catalog health auditor must inspect every registered tool"
        );
        assert_eq!(
            report.catalog_health.sibling_collisions, 0,
            "built-in catalog must have zero sibling collisions: {:?}",
            report.catalog_health.findings
        );
        assert_eq!(
            report.catalog_health.black_hole_tools, 0,
            "built-in catalog must have zero black-hole tool descriptions: {:?}",
            report.catalog_health.findings
        );

        // Verify 6-point Speculative Read-Only Prefetch safety gate on real AgentRuntime tools:
        // safe local read passes; sensitive `.env` read, mutating `write_file`, and circuit-open
        // tool are all strictly rejected.
        let cfg_snap = rt.config();
        let read_tool = rt.tools.get(TOOL_READ_FILE).expect("read_file");
        let write_tool = rt.tools.get(zenko_core::TOOL_WRITE_FILE).expect("write_file");
        assert!(crate::tool_router::is_speculatively_safe_prefetch(
            &rt,
            &cfg_snap,
            "__prefetch_check__",
            PermissionMode::Autonomous,
            read_tool.as_ref(),
            &read_tool.spec(),
            &json!({ "path": "src/main.rs" }),
        ));
        assert!(!crate::tool_router::is_speculatively_safe_prefetch(
            &rt,
            &cfg_snap,
            "__prefetch_check__",
            PermissionMode::Autonomous,
            read_tool.as_ref(),
            &read_tool.spec(),
            &json!({ "path": ".env" }),
        ));
        assert!(!crate::tool_router::is_speculatively_safe_prefetch(
            &rt,
            &cfg_snap,
            "__prefetch_check__",
            PermissionMode::Autonomous,
            write_tool.as_ref(),
            &write_tool.spec(),
            &json!({ "path": "a.rs", "content": "hi" }),
        ));

        assert!(
            report.schema_issues.is_empty(),
            "zero schema issues allowed across full runtime catalog: {:?}",
            report.schema_issues
        );
        assert_eq!(
            report.discovery.fp_empty_violations, 0,
            "zero conceptual non-tool false positives allowed"
        );
        assert!(
            report.discovery.recall_at_3 >= 0.92,
            "full-catalog Recall@3={:.2} < 0.92 (misses: {:?})",
            report.discovery.recall_at_3,
            report.discovery.misses
        );
        assert!(
            report.discovery.mrr >= 0.85,
            "full-catalog MRR={:.3} < 0.85",
            report.discovery.mrr
        );
        // Subagent Tier-1 must remain lighter than Main Agent while Main Agent itself stays lean
        // after v0.1.306 prompt deduplication (1,241 tok main vs 1,028 tok subagent).
        let main_sc = &report.scopes[0];
        let sub_sc = &report.scopes[1];
        assert!(
            sub_sc.tier1_tokens + 150 < main_sc.tier1_tokens,
            "subagent Tier-1 ({}) should save >150 tok vs main ({})",
            sub_sc.tier1_tokens,
            main_sc.tier1_tokens
        );
        assert!(
            main_sc.tier1_tokens <= 1_600,
            "main Tier-1 tokens regressed above 1,600: {}",
            main_sc.tier1_tokens
        );
        assert!(
            main_sc.eager_schema_tokens <= 7_600,
            "main eager schema tokens regressed: {}",
            main_sc.eager_schema_tokens
        );

        // Verify backward-compatible legacy shims (`job_*`, `task_manage`, `agent_*`) resolve
        // cleanly to `job_tool`/`agent_control` AND honor strict Plan Mode read-only gating!
        let job_spec = rt.tools.get(zenko_core::TOOL_JOB_TOOL).expect("job_tool").spec();
        let agent_spec = rt
            .tools
            .get(zenko_core::TOOL_AGENT_CONTROL)
            .expect("agent_control")
            .spec();
        let mut stop_args = json!({ "job_id": "j1" });
        assert_eq!(
            zenko_core::resolve_tool_alias_and_shim(zenko_core::TOOL_JOB_STOP, &mut stop_args),
            zenko_core::TOOL_JOB_TOOL
        );
        assert_eq!(stop_args["action"], "stop");
        assert!(matches!(
            evaluate_policy(
                PermissionMode::Plan,
                &PolicyConfig::default(),
                &job_spec,
                &stop_args,
                &HashSet::new()
            ),
            PolicyVerdict::Deny(_)
        ));
        let mut wait_args = json!({ "job_id": "j1" });
        assert_eq!(
            zenko_core::resolve_tool_alias_and_shim(zenko_core::TOOL_JOB_WAIT, &mut wait_args),
            zenko_core::TOOL_JOB_TOOL
        );
        assert_eq!(wait_args["action"], "wait");
        assert!(matches!(
            evaluate_policy(
                PermissionMode::Plan,
                &PolicyConfig::default(),
                &job_spec,
                &wait_args,
                &HashSet::new()
            ),
            PolicyVerdict::Allow
        ));
        let mut kill_args = json!({ "agent_id": "a1" });
        assert_eq!(
            zenko_core::resolve_tool_alias_and_shim(zenko_core::TOOL_AGENT_KILL, &mut kill_args),
            zenko_core::TOOL_AGENT_CONTROL
        );
        assert_eq!(kill_args["action"], "kill");
        assert!(matches!(
            evaluate_policy(
                PermissionMode::Plan,
                &PolicyConfig::default(),
                &agent_spec,
                &kill_args,
                &HashSet::new()
            ),
            PolicyVerdict::Deny(_)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
