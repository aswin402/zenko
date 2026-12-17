//! Official local CLI coding/reasoning agent delegation tools (`delegate_codex`, `delegate_gemini`).
//!
//! Invokes OpenAI's official `codex` CLI (`codex exec --json`) and Google's official `gemini` CLI
//! (`gemini -p ... -o stream-json`) directly as bounded, cancellable subprocesses using the user's
//! existing official CLI authentication — zero OAuth spoofing, zero credential harvesting, and zero
//! Cloud Billing / Vertex AI dependency.

use crate::jail::resolve_workspace_or_hub_path;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    CLI_AGENT_AUTH_ERROR_TOKENS, CLI_AGENT_DEFAULT_TIMEOUT_SECS, CLI_AGENT_EXTRA_ENV_KEYS,
    CLI_AGENT_MAX_EVENTS_SUMMARY, CLI_AGENT_MAX_STDERR_BYTES, CLI_AGENT_MAX_STDOUT_BYTES,
    CLI_AGENT_MAX_TIMEOUT_SECS, CLI_AGENT_MIN_TIMEOUT_SECS, CliAgentDescriptor, CliAgentKind,
    Result, RiskLevel, SAFE_SHELL_ENV_KEYS, SHELL_MIN_OUTPUT_BYTES, Tool, ToolAvailabilityContext,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZenkoError,
    resolve_cli_binary,
};

const GEMINI_STDIN_PROMPT_DIRECTIVE: &str = "Follow the delegated task provided on stdin.";

/// Reusable declarative tool bridging Zenko to an official locally authenticated CLI agent.
pub struct CliAgentTool {
    descriptor: &'static CliAgentDescriptor,
}

impl CliAgentTool {
    pub const fn new(descriptor: &'static CliAgentDescriptor) -> Self {
        Self { descriptor }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CliAgentUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Default)]
pub(crate) struct CliAgentParseResult {
    pub messages: Vec<String>,
    pub actions: Vec<String>,
    pub errors: Vec<String>,
    pub fallback_lines: Vec<String>,
    pub session_id: Option<String>,
    pub model: Option<String>,
    pub usage: Option<CliAgentUsage>,
}

impl CliAgentParseResult {
    fn final_text(&self) -> String {
        if !self.messages.is_empty() {
            return self.messages.join("\n\n").trim().to_string();
        }
        self.fallback_lines.join("\n").trim().to_string()
    }

    fn push_action(&mut self, entry: String) {
        if self.actions.len() < CLI_AGENT_MAX_EVENTS_SUMMARY && !entry.trim().is_empty() {
            self.actions.push(entry);
        }
    }
}

pub(crate) fn compose_stdin_prompt(prompt: &str, context: Option<&str>) -> String {
    match context.map(str::trim).filter(|c| !c.is_empty()) {
        Some(ctx_text) => format!("<context>\n{ctx_text}\n</context>\n\n<task>\n{}\n</task>\n", prompt.trim()),
        None => format!("{}\n", prompt.trim()),
    }
}

pub(crate) fn build_cli_args(
    kind: CliAgentKind,
    exec_dir: &Path,
    model: Option<&str>,
    read_only: bool,
) -> Vec<String> {
    let mut args = Vec::new();
    match kind {
        CliAgentKind::Codex => {
            args.push("exec".into());
            args.push("--json".into());
            args.push("--ephemeral".into());
            args.push("--skip-git-repo-check".into());
            args.push("-C".into());
            args.push(exec_dir.display().to_string());
            args.push("-s".into());
            match read_only {
                true => args.push("read-only".into()),
                false => {
                    args.push("workspace-write".into());
                    args.push("--approve-for-me".into());
                }
            }
            if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
                args.push("-m".into());
                args.push(m.into());
            }
            // Read task instructions safely from stdin (avoids ARG_MAX and flag injection).
            args.push("-".into());
        }
        CliAgentKind::Gemini => {
            args.push("-p".into());
            args.push(GEMINI_STDIN_PROMPT_DIRECTIVE.into());
            args.push("-o".into());
            args.push("stream-json".into());
            args.push("--approval-mode".into());
            args.push(match read_only {
                true => "plan".into(),
                false => "auto_edit".into(),
            });
            if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
                args.push("-m".into());
                args.push(m.into());
            }
        }
    }
    args
}

fn apply_sanitized_cli_env(cmd: &mut Command) {
    cmd.env_clear();
    for key in SAFE_SHELL_ENV_KEYS
        .iter()
        .chain(CLI_AGENT_EXTRA_ENV_KEYS.iter())
    {
        if let Some(val) = std::env::var_os(key) {
            cmd.env(key, val);
        }
    }
    cmd.env("NO_COLOR", "1");
}

async fn read_bounded<R: AsyncRead + Unpin>(reader: R, max_bytes: usize) -> (Vec<u8>, bool) {
    let cap = max_bytes.saturating_add(1);
    let mut limited = reader.take(cap as u64);
    let mut buf = Vec::with_capacity(max_bytes.min(16 * 1024));
    let _ = limited.read_to_end(&mut buf).await;
    let truncated = buf.len() > max_bytes;
    if truncated {
        buf.truncate(max_bytes);
    }
    (buf, truncated)
}

pub(crate) fn parse_codex_jsonl(raw: &str) -> CliAgentParseResult {
    let mut out = CliAgentParseResult::default();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            out.fallback_lines.push(trimmed.to_string());
            continue;
        };
        let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        match ev_type {
            "thread.started" => {
                if let Some(tid) = val.get("thread_id").and_then(Value::as_str) {
                    out.session_id = Some(tid.to_string());
                }
            }
            "item.completed" => {
                if let Some(item) = val.get("item") {
                    let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
                    match item_type {
                        "agent_message" => {
                            if let Some(text) = item.get("text").and_then(Value::as_str) {
                                let clean = text.trim();
                                if !clean.is_empty() {
                                    out.messages.push(clean.to_string());
                                }
                            }
                        }
                        "command_execution" => {
                            let cmd = item
                                .get("command")
                                .and_then(Value::as_str)
                                .unwrap_or("command");
                            let code = item.get("exit_code").and_then(Value::as_i64);
                            let summary = match code {
                                Some(c) => format!("cmd `{cmd}` (exit {c})"),
                                None => format!("cmd `{cmd}`"),
                            };
                            out.push_action(summary);
                        }
                        "file_change" => {
                            if let Some(changes) = item.get("changes").and_then(Value::as_array) {
                                for ch in changes {
                                    let path = ch
                                        .get("path")
                                        .and_then(Value::as_str)
                                        .unwrap_or("file");
                                    let kind = ch
                                        .get("kind")
                                        .and_then(Value::as_str)
                                        .unwrap_or("update");
                                    out.push_action(format!("{kind} `{path}`"));
                                }
                            } else {
                                out.push_action("file_change".into());
                            }
                        }
                        "mcp_tool_call" | "tool_call" => {
                            let tool = item
                                .get("tool")
                                .or_else(|| item.get("name"))
                                .and_then(Value::as_str)
                                .unwrap_or(item_type);
                            out.push_action(format!("tool `{tool}`"));
                        }
                        _ => {}
                    }
                }
            }
            "turn.completed" => {
                if let Some(u) = val.get("usage") {
                    out.usage = Some(CliAgentUsage {
                        input_tokens: u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0),
                        cached_input_tokens: u
                            .get("cached_input_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                        output_tokens: u.get("output_tokens").and_then(Value::as_u64).unwrap_or(0),
                    });
                }
            }
            "turn.failed" | "error" => {
                let msg = val
                    .get("error")
                    .and_then(|e| e.get("message").and_then(Value::as_str).or_else(|| e.as_str()))
                    .or_else(|| val.get("message").and_then(Value::as_str))
                    .unwrap_or(trimmed);
                if !msg.trim().is_empty() {
                    out.errors.push(msg.trim().to_string());
                }
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn parse_gemini_jsonl(raw: &str) -> CliAgentParseResult {
    let mut out = CliAgentParseResult::default();
    let mut streamed_buf = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            out.fallback_lines.push(trimmed.to_string());
            continue;
        };
        let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        match ev_type {
            "init" => {
                if let Some(sid) = val.get("session_id").and_then(Value::as_str) {
                    out.session_id = Some(sid.to_string());
                }
                if let Some(m) = val.get("model").and_then(Value::as_str) {
                    out.model = Some(m.to_string());
                }
            }
            "message" => {
                let role = val.get("role").and_then(Value::as_str).unwrap_or("");
                if matches!(role, "assistant" | "model") {
                    let is_delta = val
                        .get("delta")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if let Some(content) = val.get("content").and_then(Value::as_str) {
                        match is_delta {
                            true => streamed_buf.push_str(content),
                            false => {
                                if !streamed_buf.is_empty() {
                                    let flushed = std::mem::take(&mut streamed_buf);
                                    if !flushed.trim().is_empty() {
                                        out.messages.push(flushed.trim().to_string());
                                    }
                                }
                                let clean = content.trim();
                                if !clean.is_empty() {
                                    out.messages.push(clean.to_string());
                                }
                            }
                        }
                    }
                }
            }
            "tool_use" => {
                let tool = val
                    .get("tool_name")
                    .or_else(|| val.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                out.push_action(format!("tool `{tool}`"));
            }
            "error" => {
                let msg = val
                    .get("message")
                    .or_else(|| val.get("error").and_then(|e| e.get("message")))
                    .and_then(Value::as_str)
                    .unwrap_or(trimmed);
                if !msg.trim().is_empty() {
                    out.errors.push(msg.trim().to_string());
                }
            }
            "result" => {
                if let Some(stats) = val.get("stats") {
                    out.usage = Some(CliAgentUsage {
                        input_tokens: stats
                            .get("input_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                        cached_input_tokens: stats
                            .get("cached_tokens")
                            .or_else(|| stats.get("cached"))
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                        output_tokens: stats
                            .get("output_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                    });
                }
                if val.get("status").and_then(Value::as_str) == Some("error")
                    && let Some(err) = val
                        .get("error")
                        .and_then(|e| e.get("message").and_then(Value::as_str).or_else(|| e.as_str()))
                {
                    out.errors.push(err.trim().to_string());
                }
            }
            _ => {}
        }
    }
    if !streamed_buf.trim().is_empty() {
        out.messages.push(streamed_buf.trim().to_string());
    }
    out
}

pub(crate) fn looks_like_auth_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    CLI_AGENT_AUTH_ERROR_TOKENS
        .iter()
        .any(|tok| lower.contains(tok))
}

fn truncate_to_limit(mut text: String, limit: usize) -> String {
    if text.len() <= limit {
        return text;
    }
    let total = text.len();
    let cut = text.floor_char_boundary(limit);
    text.truncate(cut);
    text.push_str(&format!(
        "\n\n[cli output truncated at {limit} bytes; full length {total} bytes]"
    ));
    text
}

#[async_trait]
impl Tool for CliAgentTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Subagents
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        if ctx.is_subagent {
            return false;
        }
        resolve_cli_binary(self.descriptor.binary).is_some()
    }

    fn spec(&self) -> ToolSpec {
        let d = self.descriptor;
        ToolSpec {
            name: d.tool_name.into(),
            description: format!(
                "{} Uses your local `{}` authentication ({}). Pass `read_only: true` for analysis, review, or plan-mode turns; set `read_only: false` (default) to let the CLI edit workspace files safely.",
                d.description, d.login_command, d.plan_label
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "prompt": {
                        "type": "string",
                        "description": "Self-contained coding, debugging, refactoring, or analysis task for the CLI agent."
                    },
                    "context": {
                        "type": "string",
                        "description": "Optional focused context (relevant file paths, error logs, constraints)."
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Optional working directory relative to workspace (or `hub:...`). Defaults to workspace root."
                    },
                    "model": {
                        "type": "string",
                        "description": "Optional model ID override forwarded via `-m`. Omit to use the CLI's default configured model."
                    },
                    "read_only": {
                        "type": "boolean",
                        "description": "When true, runs in strict read-only/plan sandbox mode (required in Plan Mode). Defaults to false."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "description": format!(
                            "Optional wall-clock timeout in seconds ({}..={}, default {}).",
                            CLI_AGENT_MIN_TIMEOUT_SECS,
                            CLI_AGENT_MAX_TIMEOUT_SECS,
                            CLI_AGENT_DEFAULT_TIMEOUT_SECS
                        )
                    }
                },
                "required": ["prompt"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args.get("read_only").and_then(Value::as_bool) {
            Some(true) => ToolConcurrency::Shared,
            _ => ToolConcurrency::Global,
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let d = self.descriptor;
        let prompt = args
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ZenkoError::Tool("missing non-empty `prompt`".into()))?;
        let context = args.get("context").and_then(Value::as_str);
        let model = args
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let read_only = args
            .get("read_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let timeout_secs = args
            .get("timeout_secs")
            .and_then(Value::as_u64)
            .unwrap_or(CLI_AGENT_DEFAULT_TIMEOUT_SECS)
            .clamp(CLI_AGENT_MIN_TIMEOUT_SECS, CLI_AGENT_MAX_TIMEOUT_SECS);

        let exec_dir = match args
            .get("cwd")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, raw, true)?,
            None => ctx.workspace_dir.clone(),
        };

        let Some(binary_path) = resolve_cli_binary(d.binary) else {
            return Ok(ToolOutput::err(format!(
                "{} binary `{}` was not found on PATH. Install it with `{}` and sign in with `{}`.",
                d.label, d.binary, d.install_hint, d.login_command
            )));
        };

        let cli_args = build_cli_args(d.kind, &exec_dir, model, read_only);
        let stdin_payload = compose_stdin_prompt(prompt, context);
        let started = Instant::now();

        let mut cmd = Command::new(&binary_path);
        cmd.args(&cli_args)
            .current_dir(&exec_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_sanitized_cli_env(&mut cmd);

        let mut child = cmd.spawn().map_err(|e| {
            ZenkoError::Tool(format!(
                "failed to launch {} (`{}`): {e}",
                d.label,
                binary_path.display()
            ))
        })?;

        if let Some(mut stdin) = child.stdin.take() {
            let write_res = stdin.write_all(stdin_payload.as_bytes()).await;
            let _ = stdin.shutdown().await;
            drop(stdin);
            if let Err(e) = write_res {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Ok(ToolOutput::err(format!(
                    "failed to write prompt to {} stdin: {e}",
                    d.label
                )));
            }
        }

        let stdout_task = child
            .stdout
            .take()
            .map(|r| tokio::spawn(read_bounded(r, CLI_AGENT_MAX_STDOUT_BYTES)));
        let stderr_task = child
            .stderr
            .take()
            .map(|r| tokio::spawn(read_bounded(r, CLI_AGENT_MAX_STDERR_BYTES)));

        let status = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(ZenkoError::Cancelled);
            }
            _ = tokio::time::sleep(Duration::from_secs(timeout_secs)) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Ok(ToolOutput::err(format!(
                    "{} timed out after {timeout_secs}s.",
                    d.label
                )));
            }
            res = child.wait() => {
                res.map_err(|e| ZenkoError::Tool(format!("failed waiting on {}: {e}", d.label)))?
            }
        };

        let (stdout_bytes, stdout_truncated) = match stdout_task {
            Some(h) => h.await.unwrap_or_default(),
            None => (Vec::new(), false),
        };
        let (stderr_bytes, _stderr_truncated) = match stderr_task {
            Some(h) => h.await.unwrap_or_default(),
            None => (Vec::new(), false),
        };

        let stdout_str = String::from_utf8_lossy(&stdout_bytes);
        let stderr_str = String::from_utf8_lossy(&stderr_bytes);
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let exit_code = status.code().unwrap_or(-1);

        let parsed = match d.kind {
            CliAgentKind::Codex => parse_codex_jsonl(&stdout_str),
            CliAgentKind::Gemini => parse_gemini_jsonl(&stdout_str),
        };

        let final_text = parsed.final_text();
        let failed = !status.success() || (final_text.is_empty() && !parsed.errors.is_empty());

        let mut sections: Vec<String> = Vec::new();
        let mode_tag = if read_only { "read-only" } else { "workspace-write" };
        let header_model = parsed
            .model
            .as_deref()
            .or(model)
            .map(|m| format!(" · model={m}"))
            .unwrap_or_default();
        sections.push(format!(
            "[{} · {}{} · exit={} · {}ms]",
            d.label, mode_tag, header_model, exit_code, elapsed_ms
        ));

        if !final_text.is_empty() {
            sections.push(final_text);
        }
        if !parsed.actions.is_empty() {
            sections.push(format!("Actions ({}):\n- {}", parsed.actions.len(), parsed.actions.join("\n- ")));
        }
        if !parsed.errors.is_empty() {
            sections.push(format!("Errors:\n{}", parsed.errors.join("\n")));
        }
        if failed && !stderr_str.trim().is_empty() {
            sections.push(format!("Stderr:\n{}", stderr_str.trim()));
        }
        if stdout_truncated {
            sections.push(format!(
                "[note: raw CLI JSONL stream capped at {CLI_AGENT_MAX_STDOUT_BYTES} bytes]"
            ));
        }

        let auth_check_corpus = format!(
            "{}\n{}\n{}",
            parsed.errors.join("\n"),
            stderr_str,
            stdout_str
        );
        if failed && looks_like_auth_error(&auth_check_corpus) {
            sections.push(format!(
                "Auth hint: Run `{}` in your terminal to sign in with your {}.",
                d.login_command, d.plan_label
            ));
        }

        let limit = ctx.max_output_bytes.max(SHELL_MIN_OUTPUT_BYTES);
        let body = truncate_to_limit(sections.join("\n\n"), limit);
        let metadata = json!({
            "cli_agent": d.id,
            "tool": d.tool_name,
            "binary": d.binary,
            "read_only": read_only,
            "exit_code": exit_code,
            "elapsed_ms": elapsed_ms,
            "session_id": parsed.session_id,
            "model": parsed.model.or_else(|| model.map(String::from)),
            "actions_count": parsed.actions.len(),
            "usage": parsed.usage.map(|u| json!({
                "input_tokens": u.input_tokens,
                "cached_input_tokens": u.cached_input_tokens,
                "output_tokens": u.output_tokens,
            })),
        });

        Ok(ToolOutput {
            content: body,
            is_error: failed,
            diff: None,
            metadata: Some(metadata),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use zenko_core::{CLI_AGENT_ID_CODEX, CLI_AGENT_ID_GEMINI, find_cli_agent};

    #[test]
    fn builds_codex_args_read_only_and_workspace_write() {
        let dir = PathBuf::from("/tmp/repo");
        let ro = build_cli_args(CliAgentKind::Codex, &dir, Some("o3"), true);
        assert_eq!(
            ro,
            vec![
                "exec",
                "--json",
                "--ephemeral",
                "--skip-git-repo-check",
                "-C",
                "/tmp/repo",
                "-s",
                "read-only",
                "-m",
                "o3",
                "-"
            ]
        );

        let rw = build_cli_args(CliAgentKind::Codex, &dir, None, false);
        assert!(rw.contains(&"workspace-write".to_string()));
        assert!(rw.contains(&"--approve-for-me".to_string()));
        assert_eq!(rw.last().map(String::as_str), Some("-"));
    }

    #[test]
    fn builds_gemini_args_plan_and_auto_edit() {
        let dir = PathBuf::from("/tmp/repo");
        let ro = build_cli_args(CliAgentKind::Gemini, &dir, Some("gemini-2.5-pro"), true);
        assert!(ro.contains(&"-o".to_string()));
        assert!(ro.contains(&"stream-json".to_string()));
        assert!(ro.contains(&"--approval-mode".to_string()));
        assert!(ro.contains(&"plan".to_string()));
        assert!(ro.contains(&"-m".to_string()));
        assert!(ro.contains(&"gemini-2.5-pro".to_string()));

        let rw = build_cli_args(CliAgentKind::Gemini, &dir, None, false);
        assert!(rw.contains(&"auto_edit".to_string()));
        assert!(!rw.contains(&"-m".to_string()));
    }

    #[test]
    fn parses_codex_jsonl_stream() {
        let sample = r#"
{"type":"thread.started","thread_id":"thr_123"}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"cargo test","exit_code":0}}
{"type":"item.completed","item":{"id":"i2","type":"file_change","changes":[{"path":"src/lib.rs","kind":"update"}]}}
{"type":"item.completed","item":{"id":"i3","type":"agent_message","text":"All tests pass."}}
{"type":"turn.completed","usage":{"input_tokens":1200,"cached_input_tokens":800,"output_tokens":45}}
"#;
        let parsed = parse_codex_jsonl(sample);
        assert_eq!(parsed.session_id.as_deref(), Some("thr_123"));
        assert_eq!(parsed.final_text(), "All tests pass.");
        assert_eq!(parsed.actions.len(), 2);
        assert_eq!(
            parsed.usage,
            Some(CliAgentUsage {
                input_tokens: 1200,
                cached_input_tokens: 800,
                output_tokens: 45,
            })
        );
        assert!(parsed.errors.is_empty());
    }

    #[test]
    fn parses_gemini_jsonl_delta_stream() {
        let sample = r#"
{"type":"init","session_id":"gem_42","model":"gemini-3-pro"}
{"type":"tool_use","tool_name":"read_file","tool_id":"t1"}
{"type":"message","role":"assistant","content":"Hello ","delta":true}
{"type":"message","role":"assistant","content":"world!","delta":true}
{"type":"result","status":"success","stats":{"input_tokens":500,"output_tokens":12}}
"#;
        let parsed = parse_gemini_jsonl(sample);
        assert_eq!(parsed.session_id.as_deref(), Some("gem_42"));
        assert_eq!(parsed.model.as_deref(), Some("gemini-3-pro"));
        assert_eq!(parsed.final_text(), "Hello world!");
        assert_eq!(parsed.actions, vec!["tool `read_file`"]);
        assert_eq!(
            parsed.usage,
            Some(CliAgentUsage {
                input_tokens: 500,
                cached_input_tokens: 0,
                output_tokens: 12,
            })
        );
    }

    #[test]
    fn preserves_plain_text_fallback_and_detects_auth_errors() {
        let plain = parse_codex_jsonl("Plain stdout line without JSON");
        assert_eq!(plain.final_text(), "Plain stdout line without JSON");
        assert!(looks_like_auth_error("HTTP 401 Unauthorized: run codex login"));
        assert!(looks_like_auth_error(
            "Please set an Auth method in your ~/.gemini/settings.json"
        ));
        assert!(!looks_like_auth_error("compiler error[E0308]: mismatched types"));
    }

    #[test]
    fn hides_cli_tools_inside_subagents() {
        let codex = CliAgentTool::new(find_cli_agent(CLI_AGENT_ID_CODEX).unwrap());
        let gemini = CliAgentTool::new(find_cli_agent(CLI_AGENT_ID_GEMINI).unwrap());
        let sub_ctx = ToolAvailabilityContext {
            is_subagent: true,
            ..Default::default()
        };
        assert!(!codex.is_available(&sub_ctx));
        assert!(!gemini.is_available(&sub_ctx));
        assert_eq!(
            codex.concurrency_for_args(&json!({"read_only": true})),
            ToolConcurrency::Shared
        );
        assert_eq!(
            codex.concurrency_for_args(&json!({"read_only": false})),
            ToolConcurrency::Global
        );
    }
}
