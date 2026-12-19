//! Pure-Rust Reusable Script Blocks (`script_block`) — zero JS/QuickJS engine overhead.
//! Stores reusable automation scripts atomically (`0700`) inside `<hub_dir>/blocks/<slug>.sh`
//! so agents can save recurring verification/audit/transform scripts once and re-run them
//! cleanly across turns inside Zenko's jailed workspace + Linux Landlock write sandbox,
//! honoring custom `#!` shebangs (e.g., `#!/usr/bin/env python3`, `#!/usr/bin/env bash`).

use crate::jail::resolve_workspace_or_hub_path;
use crate::sandbox::{ShellSandboxPolicy, install_sandbox_on_command};
use crate::shell::sanitize_binary_shell_output;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    FILE_MODE_OWNER_EXEC, Result, RiskLevel, SAFE_SHELL_ENV_KEYS, SCRIPT_BLOCK_ACTIONS,
    SCRIPT_BLOCK_DEFAULT_DESC, SCRIPT_BLOCK_DESC_PREFIX, SCRIPT_BLOCK_EXT,
    SCRIPT_BLOCK_HEADER_SCAN_LINES, SCRIPT_BLOCK_MAX_ARGS, SCRIPT_BLOCK_MAX_BYTES,
    SCRIPT_BLOCK_MAX_LIST, SCRIPT_BLOCK_SLUG_MAX_CHARS, SCRIPT_BLOCKS_DIR_NAME, SHELL_BIN_UNIX,
    SHELL_MAX_TIMEOUT_SECS, SHELL_MIN_OUTPUT_BYTES, ScriptBlockAction, TOOL_SCRIPT_BLOCK, Tool, ToolConcurrency,
    ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZenkoError, write_owner_only_atomic,
};

pub struct ScriptBlockTool {
    os_sandbox: Arc<AtomicBool>,
}

impl ScriptBlockTool {
    pub fn new(os_sandbox: Arc<AtomicBool>) -> Self {
        Self { os_sandbox }
    }
}

fn normalize_block_slug(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ZenkoError::Tool("`name` slug cannot be empty".into()));
    }
    let mut slug = String::with_capacity(trimmed.len().min(SCRIPT_BLOCK_SLUG_MAX_CHARS));
    for ch in trimmed.chars() {
        if slug.len() >= SCRIPT_BLOCK_SLUG_MAX_CHARS {
            break;
        }
        match ch {
            'a'..='z' | '0'..='9' | '-' | '_' => slug.push(ch),
            'A'..='Z' => slug.push(ch.to_ascii_lowercase()),
            ' ' | '.' | '/' => {
                if !slug.ends_with('-') && !slug.is_empty() {
                    slug.push('-');
                }
            }
            _ => {}
        }
    }
    let clean = slug.trim_matches('-').to_string();
    match clean.is_empty() {
        true => Err(ZenkoError::Tool(format!(
            "invalid script block slug `{raw}` (use ASCII letters, digits, `-`, or `_`)"
        ))),
        false => Ok(clean),
    }
}

fn blocks_dir(hub_dir: &Path) -> PathBuf {
    hub_dir.join(SCRIPT_BLOCKS_DIR_NAME)
}

fn block_path(hub_dir: &Path, slug: &str) -> PathBuf {
    blocks_dir(hub_dir).join(format!("{slug}.{SCRIPT_BLOCK_EXT}"))
}

/// Loads a saved script block's on-disk contents from `<hub_dir>/blocks/<slug>.sh`
/// so runtime `ExecPolicy` and HITL approval can inspect the exact payload before execution.
pub fn read_saved_script_body(hub_dir: &Path, raw_name: &str) -> Option<String> {
    let slug = normalize_block_slug(raw_name).ok()?;
    std::fs::read_to_string(block_path(hub_dir, &slug)).ok()
}

fn extract_block_description(content: &str) -> String {
    content
        .lines()
        .take(SCRIPT_BLOCK_HEADER_SCAN_LINES)
        .find_map(|line| {
            line.trim()
                .strip_prefix(SCRIPT_BLOCK_DESC_PREFIX)
                .map(|rest| rest.trim().to_string())
        })
        .unwrap_or_else(|| SCRIPT_BLOCK_DEFAULT_DESC.to_string())
}

/// Deterministic Unix `#!` shebang parser (zero regex).
/// Supports `#!/usr/bin/env python3`, `#!/bin/bash -e`, and defaults cleanly to `SHELL_BIN_UNIX`.
fn parse_shebang_command(script_content: &str) -> (String, Option<String>) {
    let Some(first_line) = script_content.lines().next() else {
        return (SHELL_BIN_UNIX.to_string(), None);
    };
    let Some(rest) = first_line.strip_prefix("#!") else {
        return (SHELL_BIN_UNIX.to_string(), None);
    };
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return (SHELL_BIN_UNIX.to_string(), None);
    }
    match trimmed.split_once(char::is_whitespace) {
        Some((prog, arg)) => {
            let opt_arg = arg.trim();
            match opt_arg.is_empty() {
                true => (prog.to_string(), None),
                false => (prog.to_string(), Some(opt_arg.to_string())),
            }
        }
        None => (trimmed.to_string(), None),
    }
}

fn render_block_script(description: Option<&str>, script: &str) -> String {
    let body = script.trim_start_matches('\u{feff}');
    let has_shebang = body.starts_with("#!");
    let default_shebang = format!("#!{SHELL_BIN_UNIX}\n");
    let desc_line = description
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|d| format!("{SCRIPT_BLOCK_DESC_PREFIX} {}\n", d.replace('\n', " ")));
    let mut out = String::with_capacity(body.len() + 96);
    match (has_shebang, desc_line) {
        (true, Some(dl)) => match body.find('\n') {
            Some(pos) => {
                out.push_str(&body[..pos + 1]);
                out.push_str(&dl);
                out.push_str(&body[pos + 1..]);
            }
            None => {
                out.push_str(body);
                out.push('\n');
                out.push_str(&dl);
            }
        },
        (true, None) => out.push_str(body),
        (false, Some(dl)) => {
            out.push_str(&default_shebang);
            out.push_str(&dl);
            out.push_str(body);
        }
        (false, None) => {
            out.push_str(&default_shebang);
            out.push_str(body);
        }
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[async_trait]
impl Tool for ScriptBlockTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Execution
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args
            .get("action")
            .and_then(Value::as_str)
            .and_then(ScriptBlockAction::parse)
        {
            Some(ScriptBlockAction::List | ScriptBlockAction::Read) => ToolConcurrency::Shared,
            _ => ToolConcurrency::Global,
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_SCRIPT_BLOCK.into(),
            description: "Save, list, inspect, delete, and re-run reusable script blocks (honoring custom `#!` shebangs) stored under `hub:blocks/` inside the jailed workspace and Linux Landlock write sandbox — saves tokens by avoiding repeated boilerplate script generation across turns.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": SCRIPT_BLOCK_ACTIONS,
                        "description": "Block operation: `list`, `save`, `read`, `run`, or `delete`."
                    },
                    "name": {
                        "type": "string",
                        "description": "Reusable block slug (e.g. `verify-workspace`, `lint-rust`). Required for `save`, `read`, `run`, `delete`."
                    },
                    "description": {
                        "type": "string",
                        "description": "Concise 1-line description stored in header metadata on `save`."
                    },
                    "script": {
                        "type": "string",
                        "description": "Script body to persist on `save` (defaults to POSIX sh; custom `#!` shebangs like `#!/usr/bin/env python3` are honored)."
                    },
                    "args": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional positional arguments passed to the script on `run`."
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Optional jailed working directory relative to workspace (or `hub:...`) for `run`."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "description": "Optional execution timeout override in seconds for `run`."
                    }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action`".into()))?;
        let action = ScriptBlockAction::parse(raw_action).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "Unknown `script_block` action `{raw_action}`. Valid actions: {}.",
                SCRIPT_BLOCK_ACTIONS.join(", ")
            ))
        })?;

        match action {
            ScriptBlockAction::List => {
                let dir = blocks_dir(&ctx.hub_dir);
                let Ok(mut rd) = tokio::fs::read_dir(&dir).await else {
                    return Ok(ToolOutput::ok("No reusable script blocks saved yet."));
                };
                let mut rows: Vec<(String, String, u64)> = Vec::new();
                while let Ok(Some(ent)) = rd.next_entry().await {
                    let path = ent.path();
                    if path.extension().and_then(|e| e.to_str()) != Some(SCRIPT_BLOCK_EXT) {
                        continue;
                    }
                    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    let bytes = ent.metadata().await.map(|m| m.len()).unwrap_or(0);
                    let desc = tokio::fs::read_to_string(&path)
                        .await
                        .map(|s| extract_block_description(&s))
                        .unwrap_or_else(|_| SCRIPT_BLOCK_DEFAULT_DESC.to_string());
                    rows.push((stem.to_string(), desc, bytes));
                    if rows.len() >= SCRIPT_BLOCK_MAX_LIST {
                        break;
                    }
                }
                rows.sort_by(|a, b| a.0.cmp(&b.0));
                if rows.is_empty() {
                    return Ok(ToolOutput::ok("No reusable script blocks saved yet."));
                }
                let text = rows
                    .iter()
                    .map(|(slug, desc, bytes)| format!("- `{slug}` ({bytes} B): {desc}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput::ok(format!(
                    "Saved script blocks ({}):\n{text}",
                    rows.len()
                )))
            }
            ScriptBlockAction::Save => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`name` is required for `save`".into()))?;
                let slug = normalize_block_slug(name)?;
                let script = args
                    .get("script")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`script` is required for `save`".into()))?;
                if script.len() > SCRIPT_BLOCK_MAX_BYTES {
                    return Ok(ToolOutput::err(format!(
                        "Script block exceeds max size ({SCRIPT_BLOCK_MAX_BYTES} bytes)."
                    )));
                }
                let desc = args.get("description").and_then(Value::as_str);
                let rendered = render_block_script(desc, script);
                let path = block_path(&ctx.hub_dir, &slug);
                let path_clone = path.clone();
                let bytes_len = rendered.len();
                tokio::task::spawn_blocking(move || -> Result<()> {
                    if let Some(parent) = path_clone.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    write_owner_only_atomic(&path_clone, rendered.as_bytes())?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(
                            &path_clone,
                            std::fs::Permissions::from_mode(FILE_MODE_OWNER_EXEC),
                        );
                    }
                    Ok(())
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("save block worker failed: {e}")))??;
                Ok(ToolOutput::ok(format!(
                    "Saved script block `{slug}` ({bytes_len} bytes) -> `hub:{SCRIPT_BLOCKS_DIR_NAME}/{slug}.{SCRIPT_BLOCK_EXT}`. Re-run via `script_block(action=\"run\", name=\"{slug}\")`."
                )))
            }
            ScriptBlockAction::Read => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`name` is required for `read`".into()))?;
                let slug = normalize_block_slug(name)?;
                let path = block_path(&ctx.hub_dir, &slug);
                match tokio::fs::read_to_string(&path).await {
                    Ok(body) => Ok(ToolOutput::ok(format!("# Script Block `{slug}`\n\n{body}"))),
                    Err(_) => Ok(ToolOutput::err(format!("Script block `{slug}` not found."))),
                }
            }
            ScriptBlockAction::Delete => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`name` is required for `delete`".into()))?;
                let slug = normalize_block_slug(name)?;
                let path = block_path(&ctx.hub_dir, &slug);
                match tokio::fs::remove_file(&path).await {
                    Ok(()) => Ok(ToolOutput::ok(format!("Deleted script block `{slug}`."))),
                    Err(_) => Ok(ToolOutput::err(format!("Script block `{slug}` not found."))),
                }
            }
            ScriptBlockAction::Run => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`name` is required for `run`".into()))?;
                let slug = normalize_block_slug(name)?;
                let path = block_path(&ctx.hub_dir, &slug);
                let Ok(script_content) = tokio::fs::read_to_string(&path).await else {
                    return Ok(ToolOutput::err(format!(
                        "Script block `{slug}` not found. Use `script_block(action=\"list\")` or `save` first."
                    )));
                };

                let exec_dir = match args
                    .get("cwd")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(rel_cwd) => {
                        let resolved = resolve_workspace_or_hub_path(
                            &ctx.workspace_dir,
                            &ctx.hub_dir,
                            rel_cwd,
                            true,
                        )?;
                        match tokio::fs::metadata(&resolved).await {
                            Ok(meta) if meta.is_dir() => resolved,
                            _ => {
                                return Ok(ToolOutput::err(format!(
                                    "Invalid `cwd` `{rel_cwd}` (must be an existing workspace/hub directory)."
                                )));
                            }
                        }
                    }
                    None => ctx.workspace_dir.clone(),
                };

                let script_args: Vec<String> = args
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .take(SCRIPT_BLOCK_MAX_ARGS)
                            .collect()
                    })
                    .unwrap_or_default();

                let timeout_secs = args
                    .get("timeout_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(ctx.shell_timeout_secs)
                    .clamp(1, SHELL_MAX_TIMEOUT_SECS);

                let (interpreter, interp_arg) = parse_shebang_command(&script_content);
                let mut cmd = Command::new(&interpreter);
                if let Some(arg) = interp_arg {
                    cmd.arg(arg);
                }
                cmd.arg(&path);
                for a in &script_args {
                    cmd.arg(a);
                }
                cmd.current_dir(&exec_dir)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .env_clear();
                #[cfg(unix)]
                {
                    cmd.process_group(0);
                }
                for key in SAFE_SHELL_ENV_KEYS {
                    if let Ok(val) = std::env::var(key) {
                        cmd.env(key, val);
                    }
                }
                let policy = ShellSandboxPolicy::for_workspace(
                    self.os_sandbox.load(Ordering::Relaxed),
                    &ctx.workspace_dir,
                    Some(&ctx.hub_dir),
                    &[],
                );
                install_sandbox_on_command(&mut cmd, &policy);

                let child = cmd.spawn().map_err(|e| {
                    ZenkoError::Tool(format!(
                        "failed to execute block `{slug}` via `{interpreter}`: {e}"
                    ))
                })?;

                let output = tokio::select! {
                    _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                    res = tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output()) => {
                        match res {
                            Ok(Ok(o)) => o,
                            Ok(Err(e)) => return Err(ZenkoError::Tool(format!("block `{slug}` failed: {e}"))),
                            Err(_) => return Ok(ToolOutput::err(format!("Script block `{slug}` timed out after {timeout_secs}s"))),
                        }
                    }
                };

                let code = output.status.code().unwrap_or(-1);
                let stdout_raw = String::from_utf8_lossy(&output.stdout);
                let stderr_raw = String::from_utf8_lossy(&output.stderr);
                let stdout = sanitize_binary_shell_output(&stdout_raw);
                let stderr = sanitize_binary_shell_output(&stderr_raw);
                let mut combined = stdout.into_owned();
                if !stderr.is_empty() {
                    if !combined.is_empty() && !combined.ends_with('\n') {
                        combined.push('\n');
                    }
                    combined.push_str(&stderr);
                }
                let mut text = format!("exit_code: {code}\n{combined}");
                let limit = ctx.max_output_bytes.max(SHELL_MIN_OUTPUT_BYTES);
                if text.len() > limit {
                    let truncated = &text[..text.floor_char_boundary(limit)];
                    text = format!(
                        "{truncated}\n\n[output truncated at {limit} bytes; full length {} bytes]",
                        text.len()
                    );
                }
                Ok(match code == 0 {
                    true => ToolOutput::ok(text),
                    false => ToolOutput::err(text),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Notify;

    #[test]
    fn parses_custom_shebangs_deterministically() {
        assert_eq!(
            parse_shebang_command("#!/usr/bin/env python3\nprint('ok')\n"),
            ("/usr/bin/env".into(), Some("python3".into()))
        );
        assert_eq!(
            parse_shebang_command("#!/bin/bash -e\necho ok\n"),
            ("/bin/bash".into(), Some("-e".into()))
        );
        assert_eq!(
            parse_shebang_command("echo plain\n"),
            (SHELL_BIN_UNIX.into(), None)
        );
    }

    #[tokio::test]
    async fn script_block_save_list_read_run_custom_shebang_and_delete_roundtrip() {
        let dir = std::env::temp_dir().join(format!("zenko_blocks_{}", zenko_core::new_id()));
        let ws = dir.join("ws");
        let hub = dir.join("hub");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&hub).expect("hub");

        let tool = ScriptBlockTool::new(Arc::new(AtomicBool::new(true)));
        let ctx = ToolContext {
            session_id: "s1".into(),
            workspace_dir: ws.clone(),
            data_dir: dir.clone(),
            hub_dir: hub.clone(),
            shell_timeout_secs: 15,
            auto_background_after_secs: 0,
            max_output_bytes: 32 * 1024,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        };

        let saved = tool
            .execute(
                &ctx,
                json!({
                    "action": "save",
                    "name": "Echo Greeting",
                    "description": "Echo workspace arg",
                    "script": "echo \"hello:$1:$(basename $(pwd))\""
                }),
                CancellationToken::new(),
            )
            .await
            .expect("save");
        assert!(!saved.is_error, "{}", saved.content);

        let listed = tool
            .execute(&ctx, json!({ "action": "list" }), CancellationToken::new())
            .await
            .expect("list");
        assert!(listed.content.contains("echo-greeting"));
        assert!(listed.content.contains("Echo workspace arg"));

        let ran = tool
            .execute(
                &ctx,
                json!({ "action": "run", "name": "echo-greeting", "args": ["zenko"] }),
                CancellationToken::new(),
            )
            .await
            .expect("run");
        assert!(!ran.is_error, "{}", ran.content);
        assert!(ran.content.contains("hello:zenko:ws"), "out={}", ran.content);

        // Verify custom `#!/usr/bin/env python3` shebang actually executes via Python!
        let py_saved = tool
            .execute(
                &ctx,
                json!({
                    "action": "save",
                    "name": "py-sum",
                    "description": "Sum args via Python shebang",
                    "script": "#!/usr/bin/env python3\nimport sys\nprint('py-sum:' + str(sum(int(x) for x in sys.argv[1:])))"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("py save");
        assert!(!py_saved.is_error, "{}", py_saved.content);
        let py_ran = tool
            .execute(
                &ctx,
                json!({ "action": "run", "name": "py-sum", "args": ["19", "23"] }),
                CancellationToken::new(),
            )
            .await
            .expect("py run");
        assert!(!py_ran.is_error, "{}", py_ran.content);
        assert!(py_ran.content.contains("py-sum:42"), "out={}", py_ran.content);

        let deleted = tool
            .execute(
                &ctx,
                json!({ "action": "delete", "name": "echo-greeting" }),
                CancellationToken::new(),
            )
            .await
            .expect("delete");
        assert!(!deleted.is_error);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
