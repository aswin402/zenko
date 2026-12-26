//! Language-Agnostic Structural Turn Profiler (zero hardcoded keyword dictionaries,
//! zero turn-number rules, zero regex, zero `if/else` ladders, zero `/commands`).
//!
//! Instead of guessing user intent from English word lists or running hidden turn-based recon
//! that busts provider KV caches, Zenko profiles strictly stateless structural signals
//! (`PermissionMode::Plan`, mentioned workspace paths, prior turn errors, multiline input) and
//! hands full strategic & reconnaissance sovereignty to the orchestrator itself via
//! `orchestrate_control(refresh_recon=true)`, `record_brainstorm`, `ask_user`, `plan_update`,
//! `session_task`, and `spawn_agent`.

use zenko_core::{
    DeliberationDepth, ExecutionTier, IntentKind, ModelRoutingRole, PermissionMode,
    ReasoningEffort, SHORT_TASK_MAX_NONEMPTY_LINES, SHORT_TASK_MAX_PROMPT_CHARS, TriageReport,
};

#[derive(Debug, Clone)]
pub struct TriageInput<'a> {
    pub prompt: &'a str,
    pub prior_turn_errors: usize,
    pub permission_mode: PermissionMode,
    pub has_fast_model: bool,
    pub has_plan_model: bool,
}

const FILE_EXT_SUFFIXES: &[&str] = &[
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".toml", ".json", ".yaml", ".yml", ".sql",
    ".md", ".sh", ".c", ".h", ".cpp", ".hpp", ".java", ".kt", ".swift", ".rb", ".php", ".css",
    ".html",
];

/// Zero-regex deterministic ASCII lowercase word tokenizer (splits on non-alphanumeric bytes).
pub fn tokenize_words(prompt: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in prompt.chars() {
        match ch.is_ascii_alphanumeric() {
            true => cur.push(ch.to_ascii_lowercase()),
            false => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

/// Extracts syntax-level path-like tokens mentioned in the prompt (reused by zero-token recon).
pub fn extract_path_like_tokens(prompt: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in prompt.split_whitespace() {
        let clean = raw.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | ',' | '.' | '(' | ')' | '[' | ']' | ':' | ';' | '?' | '!'
            )
        });
        if clean.is_empty()
            || clean.starts_with("http://")
            || clean.starts_with("https://")
            || clean.starts_with("--")
        {
            continue;
        }
        let has_slash = clean.contains('/') && !clean.starts_with('/');
        let has_ext = FILE_EXT_SUFFIXES.iter().any(|ext| clean.ends_with(ext));
        if (has_slash || has_ext) && !out.iter().any(|x| x == clean) {
            out.push(clean.to_string());
        }
    }
    out
}

/// Profiles a turn using strictly objective, language-agnostic structural metadata.
/// Never guesses read-only lockouts from keywords; the LLM owns strategy & depth completely.
pub fn classify_turn(input: &TriageInput<'_>) -> TriageReport {
    let trimmed = input.prompt.trim();
    let line_count = trimmed.lines().filter(|l| !l.trim().is_empty()).count();
    let path_count = extract_path_like_tokens(trimmed).len();
    let is_explicit_plan_mode = input.permission_mode == PermissionMode::Plan;

    let mut matched_signals: Vec<String> = Vec::with_capacity(4);
    if is_explicit_plan_mode {
        matched_signals.push("explicit_plan_mode".into());
    }
    if path_count > 0 {
        matched_signals.push(format!("paths({path_count})"));
    }
    if input.prior_turn_errors > 0 {
        matched_signals.push(format!("prior_errors({})", input.prior_turn_errors));
    }
    if line_count >= 4 {
        matched_signals.push(format!("multiline({line_count})"));
    }

    // Reconnaissance is strictly orchestrator-driven on demand (`orchestrate_control(refresh_recon=true)`
    // or standard read-only tools), matching Hermes / Prime / Oh My Hermes zero-drift KV-cache discipline.
    let needs_recon = false;

    let tier = match is_explicit_plan_mode
        || path_count > 0
        || input.prior_turn_errors > 0
        || line_count >= 4
    {
        true => ExecutionTier::Orchestrated,
        false => ExecutionTier::Standard,
    };

    // Only explicit user-chosen `PermissionMode::Plan` restricts mutations.
    // All other modes grant full LLM freedom to read, brainstorm, plan, delegate, or edit.
    let intent = match is_explicit_plan_mode {
        true => IntentKind::Advisory,
        false => IntentKind::Implement,
    };

    let deliberation = match is_explicit_plan_mode || input.prior_turn_errors > 0 {
        true => DeliberationDepth::Deliberate,
        false => DeliberationDepth::Standard,
    };

    let recommended_model_role = match (is_explicit_plan_mode, input.has_plan_model) {
        (true, true) => ModelRoutingRole::Plan,
        _ => ModelRoutingRole::Lead,
    };

    let recommended_effort = match (is_explicit_plan_mode, input.prior_turn_errors > 0) {
        (true, _) | (_, true) => ReasoningEffort::High,
        (false, false) => ReasoningEffort::Medium,
    };

    let complexity_score = (path_count.min(4) as i32)
        + (input.prior_turn_errors.min(3) as i32)
        + match line_count {
            0..=3 => 0,
            4..=12 => 1,
            _ => 2,
        };

    let reason = match is_explicit_plan_mode {
        true => {
            "Explicit read-only Plan Mode -> Plan role (LLM controls on-demand recon, brainstorm & DAG).".into()
        }
        false => {
            "LLM-sovereign turn -> direct ReAct membrane (frozen session snapshot + on-demand `orchestrate_control`, `record_brainstorm`, `ask_user`, or `spawn_agent`).".into()
        }
    };

    TriageReport {
        tier,
        intent,
        deliberation,
        complexity_score,
        ambiguity_score: 0,
        risk_score: 0,
        matched_signals,
        recommended_model_role,
        recommended_effort,
        needs_recon,
        needs_brainstorm: false,
        reason,
    }
}

/// Net-positive Short-Task Overhead Guard (inspired by Chisle's published failure benchmarks):
/// returns `true` strictly when stateless structural signals indicate a tiny, non-Plan prompt
/// with zero mentioned paths and zero prior errors — allowing the orchestrator to skip heavy
/// volatile turn scaffolding unless the model escalates into tool iterations.
/// Never alters Tier-1/Tier-2 system prompts, preserving 100% KV-cache stability.
pub fn is_short_trivial_turn(
    prompt: &str,
    triage: &TriageReport,
    permission_mode: PermissionMode,
) -> bool {
    let trimmed = prompt.trim();
    let nonempty_lines = trimmed.lines().filter(|l| !l.trim().is_empty()).count();
    triage.tier == ExecutionTier::Standard
        && permission_mode != PermissionMode::Plan
        && triage.complexity_score == 0
        && trimmed.chars().count() <= SHORT_TASK_MAX_PROMPT_CHARS
        && nonempty_lines <= SHORT_TASK_MAX_NONEMPTY_LINES
}

/// Returns `true` strictly on Turn 1 of a fresh session when the prompt is an unmistakable
/// tiny pure-phatic greeting or pleasantry (zero attachments, zero open tasks, zero URLs/code/
/// digits/non-ASCII, `<= CHAT_FAST_PATH_MAX_WORDS` words, and EVERY word belongs to the closed
/// `CHAT_FAST_PATH_PHATIC_WORDS` positive allowlist).
///
/// Using a strict positive allowlist instead of a keyword denylist guarantees that NO imperative
/// prompt, new built-in tool (`zstudio`, `zcraft`, `zbrowser`), MCP server tool, media verb, or
/// non-English request can ever be falsely stripped of tools on Turn 1.
pub fn is_fresh_conversational_turn(
    prompt: &str,
    triage: &TriageReport,
    permission_mode: PermissionMode,
    is_fresh_session: bool,
    has_attachments: bool,
    has_open_tasks: bool,
) -> bool {
    if !is_fresh_session
        || has_attachments
        || has_open_tasks
        || !is_short_trivial_turn(prompt, triage, permission_mode)
    {
        return false;
    }
    let trimmed = prompt.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > zenko_core::CHAT_FAST_PATH_MAX_CHARS
        || trimmed
            .chars()
            .any(|ch| !ch.is_ascii() || ch.is_ascii_digit())
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if zenko_core::CHAT_FAST_PATH_STRUCTURAL_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return false;
    }
    let words = tokenize_words(trimmed);
    !words.is_empty()
        && words.len() <= zenko_core::CHAT_FAST_PATH_MAX_WORDS
        && words
            .iter()
            .all(|w| zenko_core::CHAT_FAST_PATH_PHATIC_WORDS.contains(&w.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiler_is_language_agnostic_stateless_and_never_runs_turn_based_recon() {
        // Non-English, casual, or "explain + fix" prompts MUST stay sovereign (never keyword-locked
        // read-only, never triggering turn-based automatic recon).
        for prompt in [
            "hi!",
            "hii",
            "explain why auth fails and fix it",
            "compare Redis vs SQLite and build whichever is cleaner",
            "இதை சரி செய் crates/zenko-runtime/src/lib.rs",
            "don't hesitate, refactor everything",
        ] {
            let report = classify_turn(&TriageInput {
                prompt,
                prior_turn_errors: 0,
                permission_mode: PermissionMode::Autonomous,
                has_fast_model: true,
                has_plan_model: true,
            });
            assert_eq!(
                report.intent,
                IntentKind::Implement,
                "prompt `{prompt}` must never be keyword-locked read-only"
            );
            assert!(!report.intent.is_read_only());
            assert_eq!(report.recommended_model_role, ModelRoutingRole::Lead);
            assert!(!report.needs_recon, "recon must remain strictly orchestrator-driven");
            assert!(!report.needs_brainstorm);
        }

        // Explicit user PermissionMode::Plan honors read-only Advisory + Plan slot (recon stays on-demand)
        let plan_mode = classify_turn(&TriageInput {
            prompt: "design the caching layer",
            prior_turn_errors: 0,
            permission_mode: PermissionMode::Plan,
            has_fast_model: true,
            has_plan_model: true,
        });
        assert_eq!(plan_mode.intent, IntentKind::Advisory);
        assert!(plan_mode.intent.is_read_only());
        assert_eq!(plan_mode.recommended_model_role, ModelRoutingRole::Plan);
        assert_eq!(plan_mode.recommended_effort, ReasoningEffort::High);
        assert!(!plan_mode.needs_recon);

        // Mentioned paths elevate structural tier without forcing hidden pre-turn recon
        let with_path = classify_turn(&TriageInput {
            prompt: "check crates/zenko-core/src/types.rs",
            prior_turn_errors: 0,
            permission_mode: PermissionMode::Autonomous,
            has_fast_model: true,
            has_plan_model: false,
        });
        assert_eq!(with_path.tier, ExecutionTier::Orchestrated);
        assert!(!with_path.needs_recon);
        assert!(with_path.matched_signals.iter().any(|s| s == "paths(1)"));

        // Short-Task Overhead Guard: stateless check on tiny pathless non-Plan prompts
        let trivial_prompt = "what does that flag default to?";
        let trivial = classify_turn(&TriageInput {
            prompt: trivial_prompt,
            prior_turn_errors: 0,
            permission_mode: PermissionMode::Autonomous,
            has_fast_model: true,
            has_plan_model: true,
        });
        assert!(is_short_trivial_turn(
            trivial_prompt,
            &trivial,
            PermissionMode::Autonomous
        ));
        assert!(!is_short_trivial_turn(
            "check crates/zenko-core/src/types.rs",
            &with_path,
            PermissionMode::Autonomous
        ));
        assert!(!is_short_trivial_turn(
            "design the caching layer",
            &plan_mode,
            PermissionMode::Plan
        ));

        // Fresh Turn-1 pure-chat fast path: triggers only on Turn 1 pure greetings/Q&A,
        // never after Turn 1 (preserves KV tool prefix) and never on action/domain prompts.
        for chat_prompt in ["hi", "hello!", "who r u?", "Do you know my name", "thanks a lot"] {
            let rep = classify_turn(&TriageInput {
                prompt: chat_prompt,
                prior_turn_errors: 0,
                permission_mode: PermissionMode::Autonomous,
                has_fast_model: true,
                has_plan_model: true,
            });
            assert!(
                is_fresh_conversational_turn(
                    chat_prompt,
                    &rep,
                    PermissionMode::Autonomous,
                    true,
                    false,
                    false
                ),
                "expected fresh chat fast path for `{chat_prompt}`"
            );
            assert!(
                !is_fresh_conversational_turn(
                    chat_prompt,
                    &rep,
                    PermissionMode::Autonomous,
                    false,
                    false,
                    false
                ),
                "must NOT trigger after Turn 1 (would bust warm tool prefix)"
            );
            assert!(
                !is_fresh_conversational_turn(
                    chat_prompt,
                    &rep,
                    PermissionMode::Autonomous,
                    true,
                    true,
                    false
                ),
                "must NOT trigger when attachments are present"
            );
        }
        for tool_prompt in [
            "use zstudio and make a example images,svgs and 10s videos and more",
            "make a pitch deck",
            "generate a 10s video",
            "draw an architecture svg",
            "render html tailwind card to png",
            "use zcraft to make a pdf invoice",
            "check our tools",
            "read Cargo.toml",
            "remember my email",
            "what is the weather today",
            "run `cargo test`",
            "open https://example.com",
            "இதை சரி செய்",
        ] {
            let rep = classify_turn(&TriageInput {
                prompt: tool_prompt,
                prior_turn_errors: 0,
                permission_mode: PermissionMode::Autonomous,
                has_fast_model: true,
                has_plan_model: true,
            });
            assert!(
                !is_fresh_conversational_turn(
                    tool_prompt,
                    &rep,
                    PermissionMode::Autonomous,
                    true,
                    false,
                    false
                ),
                "prompt `{tool_prompt}` must keep tools enabled on Turn 1"
            );
        }
    }
}
