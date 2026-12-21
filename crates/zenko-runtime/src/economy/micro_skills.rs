//! Zero-LLM deterministic shell fail->fix micro-skill miner, hit tracker, and contradiction detector.
//! Pure byte/token state machine — zero regex, zero hardcoding, zero `.unwrap()`.

use std::collections::BTreeSet;
use zenko_core::{
    ECONOMY_CMD_PREVIEW_CHARS, ECONOMY_CONTRADICTION_MARKERS, ECONOMY_LEARNABLE_FAIL_MARKERS,
    ECONOMY_SHELL_MAX_ADDED_FLAGS, ECONOMY_SHELL_NON_SKILL_BINS, ECONOMY_SHELL_WRAPPERS,
    ECONOMY_TOOL_FAIL_MARKERS, ECONOMY_TOOL_TRACE_LOOKAHEAD, FNV1A_OFFSET_BASIS, FNV1A_PRIME,
    MicroSkillStatus, RepoMicroSkill,
};

#[derive(Debug, Clone)]
pub struct ShellTraceEntry {
    pub command: String,
    pub is_error: bool,
    pub output_preview: String,
}

#[derive(Debug, Clone)]
pub struct ToolTraceEntry {
    pub tool_name: String,
    pub action: Option<String>,
    pub is_error: bool,
    pub output_preview: String,
}

/// Non-recoverable meta/diagnostic tools excluded from tool->recovery micro-skill mining.
const META_TOOLS_SKIP_MINING: &[&str] = &[
    zenko_core::TOOL_SHELL_EXEC,
    zenko_core::TOOL_BATCH_TOOLS,
    zenko_core::TOOL_INVOKE_TOOL,
    zenko_core::TOOL_SKILL_VIEW,
    zenko_core::TOOL_SKILL_MANAGE,
    zenko_core::TOOL_TOOL_SEARCH,
    zenko_core::TOOL_CONTEXT_INSPECT,
    zenko_core::TOOL_SESSION_TASK,
    zenko_core::TOOL_PLAN_UPDATE,
    zenko_core::TOOL_ASK_USER,
    zenko_core::TOOL_TOKEN_ECONOMY,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinedMicroSkill {
    pub signature: String,
    pub fact: String,
    pub failed_cmd: String,
    pub fixed_cmd: String,
}

/// Deterministic 64-bit FNV-1a hex signature for a micro-skill key.
pub fn micro_skill_signature(key: &str) -> String {
    let mut h = FNV1A_OFFSET_BASIS;
    for b in key.bytes() {
        h ^= u64::from(b.to_ascii_lowercase());
        h = h.wrapping_mul(FNV1A_PRIME);
    }
    format!("ms_{h:016x}")
}

fn is_env_assignment_token(tok: &str) -> bool {
    let Some((lhs, _)) = tok.split_once('=') else {
        return false;
    };
    !lhs.is_empty()
        && lhs
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_valid_shell_bin_token(bin: &str) -> bool {
    let bytes = bin.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.len() <= 32
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+'))
        && !ECONOMY_SHELL_NON_SKILL_BINS
            .iter()
            .any(|&skip| bin.eq_ignore_ascii_case(skip))
}

fn is_valid_shell_subcommand_token(sub: &str) -> bool {
    let bytes = sub.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.len() <= 24
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// Splits the first shell command segment (stopping before `&&`, `||`, `;`, `|`, `\n`) and
/// extracts a canonical executable + subcommand head (e.g., `pytest`, `python -m pytest`,
/// `cargo test`, `just verify`, `npm run build`) with zero regex.
pub fn extract_command_head(raw_cmd: &str) -> Option<String> {
    let first_line = raw_cmd.lines().next()?.trim();
    if first_line.is_empty() {
        return None;
    }
    // Truncate at first shell chain operator outside quotes
    let mut cut = first_line.len();
    let bytes = first_line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut idx = 0usize;
    while idx < bytes.len() {
        match bytes[idx] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b';' | b'|' if !in_single && !in_double => {
                cut = idx;
                break;
            }
            b'&' if !in_single && !in_double && idx + 1 < bytes.len() && bytes[idx + 1] == b'&' => {
                cut = idx;
                break;
            }
            _ => {}
        }
        idx += 1;
    }

    let segment = first_line[..cut].trim();
    let mut tokens: Vec<&str> = segment.split_whitespace().collect();
    // Skip leading env assignments (`RUST_LOG=debug ...`) and wrapper binaries (`env`, `time`, ...)
    while let Some(&first) = tokens.first() {
        let base = first.rsplit('/').next().unwrap_or(first);
        if is_env_assignment_token(first) || ECONOMY_SHELL_WRAPPERS.contains(&base) {
            tokens.remove(0);
            // Skip numeric duration arg following `timeout`
            if base == "timeout"
                && tokens
                    .first()
                    .is_some_and(|t| t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b's' | b'm')))
            {
                tokens.remove(0);
            }
        } else {
            break;
        }
    }

    let bin_raw = *tokens.first()?;
    let bin = bin_raw
        .trim_matches(|c: char| matches!(c, '"' | '\''))
        .rsplit('/')
        .next()
        .unwrap_or(bin_raw);
    if !is_valid_shell_bin_token(bin) {
        return None;
    }

    // Preserve meaningful 2-3 token invocations (`python -m pytest`, `npm run build`, `cargo test`, `just verify`)
    let head = match (tokens.get(1).copied(), tokens.get(2).copied()) {
        (Some("-m"), Some(module)) if is_valid_shell_subcommand_token(module) => {
            format!("{bin} -m {module}")
        }
        (Some("run"), Some(script)) if is_valid_shell_subcommand_token(script) => {
            format!("{bin} run {script}")
        }
        (Some(sub), _) if is_valid_shell_subcommand_token(sub) => {
            format!("{bin} {sub}")
        }
        _ => bin.to_string(),
    };

    let clean: String = head.chars().take(ECONOMY_CMD_PREVIEW_CHARS).collect();
    match clean.is_empty() {
        true => None,
        false => Some(clean),
    }
}

fn contains_any_marker(text: &str, markers: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    markers.iter().any(|m| lower.contains(m))
}

fn extract_flag_tokens(raw_cmd: &str) -> Vec<String> {
    let first_line = raw_cmd.lines().next().unwrap_or("").trim();
    let seg = first_line
        .split("&&")
        .next()
        .unwrap_or(first_line)
        .split(';')
        .next()
        .unwrap_or(first_line);
    let mut flags = Vec::new();
    let mut seen = BTreeSet::new();
    for tok in seg.split_whitespace() {
        let is_valid_flag = tok.starts_with("--")
            && tok.len() >= 4
            && tok.len() <= 32
            && !tok.contains('=')
            && !tok.contains('/')
            && tok[2..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if is_valid_flag && seen.insert(tok.to_ascii_lowercase()) {
            flags.push(tok.to_string());
        }
    }
    flags
}

fn matches_shell_target(raw_cmd: &str, target: &str) -> bool {
    let target_trim = target.trim();
    if target_trim.starts_with("tool:") {
        return false;
    }
    let Some(head) = extract_command_head(raw_cmd) else {
        return false;
    };
    if head.eq_ignore_ascii_case(target_trim) {
        return true;
    }
    // Support flag-level micro-skills (`cargo test --workspace`)
    let Some(target_head) = extract_command_head(target_trim) else {
        return false;
    };
    if !head.eq_ignore_ascii_case(&target_head) {
        return false;
    }
    let req_flags = extract_flag_tokens(target_trim);
    if req_flags.is_empty() {
        return false;
    }
    let cmd_flags: BTreeSet<String> = extract_flag_tokens(raw_cmd)
        .into_iter()
        .map(|f| f.to_ascii_lowercase())
        .collect();
    req_flags
        .iter()
        .all(|rf| cmd_flags.contains(&rf.to_ascii_lowercase()))
}

pub fn format_tool_head(tool_name: &str, action: Option<&str>) -> String {
    let clean_tool = tool_name.trim().to_ascii_lowercase();
    match action.map(str::trim).filter(|s| !s.is_empty()) {
        Some(act) => format!("{clean_tool}({})", act.to_ascii_lowercase()),
        None => clean_tool,
    }
}

/// Deterministically mines 1-line verified fail->fix repository facts from a completed turn's
/// `shell_exec` history (both command-head swaps and flag-delta retries) with zero LLM calls.
pub fn mine_turn_shell_micro_skills(traces: &[ShellTraceEntry]) -> Vec<MinedMicroSkill> {
    if traces.len() < 2 {
        return Vec::new();
    }
    let mut mined = Vec::new();
    let mut seen_sigs: BTreeSet<String> = BTreeSet::new();

    for (i, fail) in traces.iter().enumerate() {
        if !fail.is_error || !contains_any_marker(&fail.output_preview, ECONOMY_LEARNABLE_FAIL_MARKERS)
        {
            continue;
        }
        let Some(failed_head) = extract_command_head(&fail.command) else {
            continue;
        };
        let fail_flags: BTreeSet<String> = extract_flag_tokens(&fail.command)
            .into_iter()
            .map(|f| f.to_ascii_lowercase())
            .collect();

        // Look ahead for the first succeeding command with a distinct head OR added recovery flags
        let lookahead_end = (i + 5).min(traces.len());
        let Some(fixed_target) = traces[i + 1..lookahead_end].iter().find_map(|succ| {
            if succ.is_error {
                return None;
            }
            let head = extract_command_head(&succ.command)?;
            match head.eq_ignore_ascii_case(&failed_head) {
                false => Some(head),
                true => {
                    let added: Vec<String> = extract_flag_tokens(&succ.command)
                        .into_iter()
                        .filter(|f| !fail_flags.contains(&f.to_ascii_lowercase()))
                        .take(ECONOMY_SHELL_MAX_ADDED_FLAGS)
                        .collect();
                    match added.is_empty() {
                        true => None,
                        false => Some(format!("{head} {}", added.join(" "))),
                    }
                }
            }
        }) else {
            continue;
        };

        let sig = micro_skill_signature(&format!("{failed_head}=>{fixed_target}"));
        if !seen_sigs.insert(sig.clone()) {
            continue;
        }
        let fact = format!(
            "In this workspace, `{failed_head}` failed; use `{fixed_target}` instead."
        );
        mined.push(MinedMicroSkill {
            signature: sig,
            fact,
            failed_cmd: failed_head,
            fixed_cmd: fixed_target,
        });
    }
    mined
}

/// Deterministically mines zero-LLM non-shell `tool -> error -> recovery_tool` patterns
/// (e.g. `web_fetch` 403/JS-wall -> `zbrowser(open)`, `hash_edit` mismatch -> `apply_patch`).
pub fn mine_turn_tool_micro_skills(traces: &[ToolTraceEntry]) -> Vec<MinedMicroSkill> {
    if traces.len() < 2 {
        return Vec::new();
    }
    let mut mined = Vec::new();
    let mut seen_sigs: BTreeSet<String> = BTreeSet::new();

    for (i, fail) in traces.iter().enumerate() {
        if !fail.is_error
            || META_TOOLS_SKIP_MINING.contains(&fail.tool_name.as_str())
            || !contains_any_marker(&fail.output_preview, ECONOMY_TOOL_FAIL_MARKERS)
        {
            continue;
        }
        let failed_head = format_tool_head(&fail.tool_name, fail.action.as_deref());
        let lookahead_end = (i + 1 + ECONOMY_TOOL_TRACE_LOOKAHEAD).min(traces.len());
        let Some(fixed_head) = traces[i + 1..lookahead_end].iter().find_map(|succ| {
            if succ.is_error || META_TOOLS_SKIP_MINING.contains(&succ.tool_name.as_str()) {
                return None;
            }
            let head = format_tool_head(&succ.tool_name, succ.action.as_deref());
            match head.eq_ignore_ascii_case(&failed_head) {
                true => None,
                false => Some(head),
            }
        }) else {
            continue;
        };

        let failed_cmd = format!("tool:{failed_head}");
        let fixed_cmd = format!("tool:{fixed_head}");
        let sig = micro_skill_signature(&format!("{failed_cmd}=>{fixed_cmd}"));
        if !seen_sigs.insert(sig.clone()) {
            continue;
        }
        let fact = format!(
            "When `{failed_head}` hits a learnable error in this workspace, recover with `{fixed_head}`."
        );
        mined.push(MinedMicroSkill {
            signature: sig,
            fact,
            failed_cmd,
            fixed_cmd,
        });
    }
    mined
}

/// Detects active micro-skills whose recommended `fixed_cmd` contradicted reality in this turn
/// (failed with command-not-found / bad-flag / missing-subcommand -> triggers 1-strike retirement).
pub fn detect_contradicted_micro_skills(
    active_skills: &[RepoMicroSkill],
    traces: &[ShellTraceEntry],
) -> Vec<String> {
    let mut contradicted = Vec::new();
    for skill in active_skills {
        if skill.status != MicroSkillStatus::Active || skill.fixed_cmd.trim().is_empty() {
            continue;
        }
        let failed_match = traces.iter().any(|t| {
            t.is_error
                && contains_any_marker(&t.output_preview, ECONOMY_CONTRADICTION_MARKERS)
                && matches_shell_target(&t.command, &skill.fixed_cmd)
        });
        if failed_match {
            contradicted.push(skill.id.clone());
        }
    }
    contradicted
}

/// Detects active non-shell `tool:*` micro-skills whose recommended recovery tool failed with a
/// learnable failure marker in this turn.
pub fn detect_contradicted_tool_micro_skills(
    active_skills: &[RepoMicroSkill],
    traces: &[ToolTraceEntry],
) -> Vec<String> {
    let mut contradicted = Vec::new();
    for skill in active_skills {
        let Some(target_head) = skill.fixed_cmd.trim().strip_prefix("tool:") else {
            continue;
        };
        if skill.status != MicroSkillStatus::Active || target_head.is_empty() {
            continue;
        }
        let failed_match = traces.iter().any(|t| {
            t.is_error
                && contains_any_marker(&t.output_preview, ECONOMY_TOOL_FAIL_MARKERS)
                && format_tool_head(&t.tool_name, t.action.as_deref())
                    .eq_ignore_ascii_case(target_head)
        });
        if failed_match {
            contradicted.push(skill.id.clone());
        }
    }
    contradicted
}

/// Detects which injected active micro-skills had their recommended command used successfully
/// during the turn so SQLite can maintain accurate need-rate statistics.
pub fn detect_hit_micro_skills(
    active_skills: &[RepoMicroSkill],
    traces: &[ShellTraceEntry],
) -> BTreeSet<String> {
    let mut hits = BTreeSet::new();
    for skill in active_skills {
        if skill.status != MicroSkillStatus::Active || skill.fixed_cmd.trim().is_empty() {
            continue;
        }
        let matched = traces
            .iter()
            .any(|t| !t.is_error && matches_shell_target(&t.command, &skill.fixed_cmd));
        if matched {
            hits.insert(skill.id.clone());
        }
    }
    hits
}

/// Detects injected active `tool:*` micro-skills whose recommended tool head succeeded in this turn.
pub fn detect_hit_tool_micro_skills(
    active_skills: &[RepoMicroSkill],
    traces: &[ToolTraceEntry],
) -> BTreeSet<String> {
    let mut hits = BTreeSet::new();
    for skill in active_skills {
        let Some(target_head) = skill.fixed_cmd.trim().strip_prefix("tool:") else {
            continue;
        };
        if skill.status != MicroSkillStatus::Active || target_head.is_empty() {
            continue;
        }
        let matched = traces.iter().any(|t| {
            !t.is_error
                && format_tool_head(&t.tool_name, t.action.as_deref())
                    .eq_ignore_ascii_case(target_head)
        });
        if matched {
            hits.insert(skill.id.clone());
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn extracts_command_heads_deterministically_skipping_wrappers_and_env() {
        assert_eq!(
            extract_command_head("RUST_LOG=info env cargo test --workspace && echo ok").as_deref(),
            Some("cargo test")
        );
        assert_eq!(
            extract_command_head("python3 -m pytest tests/test_api.py -q").as_deref(),
            Some("python3 -m pytest")
        );
        assert_eq!(
            extract_command_head("npm run build -- --watch").as_deref(),
            Some("npm run build")
        );
        assert_eq!(
            extract_command_head("timeout 30s /usr/bin/just verify").as_deref(),
            Some("just verify")
        );
        // Reject corrupted user-agent fragments, shell builtins, and punctuation garbage
        assert_eq!(extract_command_head("(X11; Linux x86_64)"), None);
        assert_eq!(extract_command_head("echo \"=== test ===\""), None);
        assert_eq!(extract_command_head("for f in *.rs; do echo $f; done"), None);
        assert_eq!(extract_command_head("cd /tmp && ls"), None);
    }

    #[test]
    fn mines_fail_to_fix_micro_skill_and_detects_contradiction_without_regex() {
        let traces = vec![
            ShellTraceEntry {
                command: "pytest tests/".into(),
                is_error: true,
                output_preview: "exit_code: 127\n/bin/sh: 1: pytest: command not found".into(),
            },
            ShellTraceEntry {
                command: "python3 -m pytest tests/".into(),
                is_error: false,
                output_preview: "exit_code: 0\n12 passed in 0.4s".into(),
            },
        ];
        let mined = mine_turn_shell_micro_skills(&traces);
        assert_eq!(mined.len(), 1);
        assert_eq!(mined[0].failed_cmd, "pytest");
        assert_eq!(mined[0].fixed_cmd, "python3 -m pytest");
        assert!(mined[0].fact.contains("python3 -m pytest"));

        let now = Utc::now();
        let active = vec![RepoMicroSkill {
            id: "ms_1".into(),
            repo_scope: "project:demo".into(),
            signature: mined[0].signature.clone(),
            fact: mined[0].fact.clone(),
            failed_cmd: mined[0].failed_cmd.clone(),
            fixed_cmd: mined[0].fixed_cmd.clone(),
            corroborations: 2,
            session_ids: vec!["s1".into(), "s2".into()],
            need_hits: 1,
            exposures: 2,
            contradictions: 0,
            status: MicroSkillStatus::Active,
            created_at: now,
            updated_at: now,
        }];
        let hits = detect_hit_micro_skills(&active, &traces);
        assert!(hits.contains("ms_1"));

        let broken_traces = vec![ShellTraceEntry {
            command: "python3 -m pytest tests/".into(),
            is_error: true,
            output_preview: "exit_code: 127\n/bin/sh: python3: command not found".into(),
        }];
        let contradicted = detect_contradicted_micro_skills(&active, &broken_traces);
        assert_eq!(contradicted, vec!["ms_1".to_string()]);
    }

    #[test]
    fn mines_shell_flag_delta_and_non_shell_tool_recovery_micro_skills() {
        let shell_traces = vec![
            ShellTraceEntry {
                command: "cargo test".into(),
                is_error: true,
                output_preview: "exit_code: 101\nerror: no such file or directory".into(),
            },
            ShellTraceEntry {
                command: "cargo test --workspace --offline".into(),
                is_error: false,
                output_preview: "exit_code: 0\nok".into(),
            },
        ];
        let mined_shell = mine_turn_shell_micro_skills(&shell_traces);
        assert_eq!(mined_shell.len(), 1);
        assert_eq!(mined_shell[0].failed_cmd, "cargo test");
        assert_eq!(mined_shell[0].fixed_cmd, "cargo test --workspace --offline");

        let tool_traces = vec![
            ToolTraceEntry {
                tool_name: "web_fetch".into(),
                action: None,
                is_error: true,
                output_preview: "HTTP 403 blocked by JS challenge".into(),
            },
            ToolTraceEntry {
                tool_name: "zbrowser".into(),
                action: Some("open".into()),
                is_error: false,
                output_preview: "Opened page cleanly".into(),
            },
        ];
        let mined_tool = mine_turn_tool_micro_skills(&tool_traces);
        assert_eq!(mined_tool.len(), 1);
        assert_eq!(mined_tool[0].failed_cmd, "tool:web_fetch");
        assert_eq!(mined_tool[0].fixed_cmd, "tool:zbrowser(open)");
    }
}
