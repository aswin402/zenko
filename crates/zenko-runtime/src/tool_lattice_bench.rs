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
        let total = 6usize;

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
            demoted_tools: BTreeSet::new(),
            availability: ToolAvailabilityContext::default(),
        };
        let disjoint = SessionToolScope::meet_child_request(
            &parent_scoped,
            find_subagent_role("coder"),
            Some(false),
            &[TOOL_SHELL_EXEC.to_string()],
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
                let content = std::fs::read_to_string(&sample_file).expect("read v1");
                cache.put_if_epoch_matches(
                    &sess.id,
                    k.clone(),
                    ep,
                    &zenko_core::ToolOutput::ok(content),
                );
            }
        }
        let cached_us = t_cached.elapsed().as_micros().max(1);
        let stats_before_write = cache.stats();
        assert_eq!(stats_before_write.hits, 99, "99/100 repeated reads should hit cache");
        assert_eq!(stats_before_write.misses, 1);

        // Interleaved mutation: capture in-flight epoch BEFORE write, mutate file + bump write_epoch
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

        println!("\n========== ZENKO BATCH-1 + BATCH-2 SECURITY & COHERENCE BENCHMARK ==========");
        println!("  1. TOCTOU Argument-Swap Block (SHA-256 Canonical):  PASS");
        println!("  2. Single-Use Approval Replay Block (Consumed):     PASS");
        println!("  3. Strict `Deny > Ask` Post-Approval Dominance:     PASS");
        println!("  4. Monotonic MiniScope Meet (P ⊓ R = none:none):    PASS");
        println!("  5. Beta-Bernoulli 3-Strike Circuit Breaker:         PASS");
        println!(
            "  6. Write-Epoch O(1) Read Cache + ABA Guard:         PASS (99% hit, {uncached_us}us -> {cached_us}us = {speedup:.1}x, 0 stale, 0 ABA)"
        );
        println!("  SCORE: {passed}/{total} (100.0%)");
        println!("============================================================================\n");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
