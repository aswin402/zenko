//! Unified deferred background-job & ZenkoTasks supervisor tool (`job_tool`).
//!
//! Consolidates `list`, `read`, `wait`, `input`, `stop`, `update`, `restart`, `delete`,
//! and `prune` into a single action-dispatched deferred tool. Legacy tool names (`job_list`,
//! `job_read`, `job_wait`, `job_input`, `job_stop`, `task_manage`) resolve transparently via
//! `TOOL_ACTION_SHIMS` before policy/concurrency dispatch (zero breaking changes).

use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    JOB_DEFAULT_LIST_LIMIT, JOB_DEFAULT_READ_BYTES, JOB_DEFAULT_WAIT_SECS, JOB_MAX_HISTORY,
    JOB_MAX_READ_BYTES, JOB_MAX_WAIT_SECS, JOB_MIN_READ_BYTES, JOB_TOOL_ACTIONS, JobSupervisor,
    ResourceLockKey, Result, RiskLevel, TOOL_JOB_TOOL, TaskKind, Tool, ToolConcurrency,
    ToolContext, ToolExposure, ToolOutput, ToolSpec, ZenkoError,
};

fn job_lock_key(args: &Value) -> ToolConcurrency {
    match args.get("job_id").and_then(Value::as_str).map(str::trim) {
        Some(id) if !id.is_empty() => ToolConcurrency::Keyed(ResourceLockKey::Job(id.to_string())),
        _ => ToolConcurrency::Global,
    }
}

pub struct JobTool {
    jobs: Arc<dyn JobSupervisor>,
}

impl JobTool {
    pub fn new(jobs: Arc<dyn JobSupervisor>) -> Self {
        Self { jobs }
    }
}

#[async_trait]
impl Tool for JobTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Execution
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args
            .get("action")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("list" | "read" | "wait") | None => ToolConcurrency::Shared,
            Some("input" | "stop" | "update" | "restart" | "delete") => job_lock_key(args),
            Some(_) => ToolConcurrency::Global,
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_JOB_TOOL.into(),
            description: "Inspect and control asynchronous background shell/build/dev jobs (`list`, `read`, `wait`, `input`, `stop`, `update`, `restart`, `delete`, `prune`). Event-driven `wait` never polls with `sleep` (use `session_task` for session todo checklists).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": JOB_TOOL_ACTIONS,
                        "description": "Background job operation (default `list`)."
                    },
                    "job_id": { "type": "string", "description": "Target background job ID (required for `read`/`wait`/`input`/`stop`/`update`/`restart`/`delete`)." },
                    "kind": {
                        "type": "string",
                        "enum": ["all", "shell", "build", "dev", "debug", "script", "cron", "browser", "subagent"],
                        "description": "Optional job category filter (`list`/`prune`) or category update (`update`)."
                    },
                    "all_sessions": { "type": "boolean", "description": "List jobs across all sessions (`list`)." },
                    "limit": { "type": "integer", "description": "Max jobs returned (`list`, default 25)." },
                    "offset": { "type": "integer", "description": "Byte offset to resume reading (`read`; omit for tail)." },
                    "max_bytes": { "type": "integer", "description": "Max bytes to read (`read`, default 8192)." },
                    "timeout_secs": { "type": "integer", "description": "Max wait window (`wait`, default 30, max 120)." },
                    "tail_bytes": { "type": "integer", "description": "Tail output bytes returned (`wait`, default 8192)." },
                    "input": { "type": "string", "description": "Text written to stdin (`input`, include `\\n` for Enter)." },
                    "label": { "type": "string", "description": "Updated human label (`update`)." }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "list".to_string());

        match action.as_str() {
            "list" => {
                let all_sessions = args
                    .get("all_sessions")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let kind_filter = args
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(TaskKind::parse_filter);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(JOB_DEFAULT_LIST_LIMIT as u64)
                    .clamp(1, JOB_MAX_HISTORY as u64) as usize;
                let filter_sid = match all_sessions {
                    true => None,
                    false => Some(ctx.session_id.as_str()),
                };
                let list = self.jobs.list_jobs(filter_sid, kind_filter, limit)?;
                if list.is_empty() {
                    return Ok(ToolOutput::ok("No background tasks found."));
                }
                let lines = list
                    .iter()
                    .map(|j| {
                        let code = j
                            .exit_code
                            .map(|c| format!(" exit={c}"))
                            .unwrap_or_default();
                        let pid = j.pid.map(|p| format!(" pid={p}")).unwrap_or_default();
                        let lbl = j
                            .label
                            .as_deref()
                            .map(|l| format!(" ({l})"))
                            .unwrap_or_default();
                        format!(
                            "- {} [{}][{}]{}{}{} ({} B)  `{}`",
                            j.id,
                            j.kind.as_str(),
                            j.status.as_str(),
                            lbl,
                            pid,
                            code,
                            j.bytes_written,
                            j.command
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: lines,
                    is_error: false,
                    diff: None,
                    metadata: Some(serde_json::to_value(&list).unwrap_or(Value::Null)),
                })
            }
            "read" => {
                let job_id = req_job_id(&args)?;
                let offset = args.get("offset").and_then(Value::as_u64);
                let max_bytes = args
                    .get("max_bytes")
                    .and_then(Value::as_u64)
                    .unwrap_or(JOB_DEFAULT_READ_BYTES as u64)
                    .clamp(JOB_MIN_READ_BYTES as u64, JOB_MAX_READ_BYTES as u64)
                    as usize;
                let chunk = self
                    .jobs
                    .read_job_output(job_id, offset, max_bytes)
                    .await?;
                let exit_str = chunk
                    .job
                    .exit_code
                    .map(|c| format!(" exit={c}"))
                    .unwrap_or_default();
                let header = format!(
                    "Job `{}` [{}]{exit_str} · bytes {}..{} of {}\n",
                    chunk.job.id,
                    chunk.job.status.as_str(),
                    chunk.offset,
                    chunk.next_offset,
                    chunk.total_bytes
                );
                Ok(ToolOutput {
                    content: format!("{header}{}", chunk.content),
                    is_error: false,
                    diff: None,
                    metadata: Some(serde_json::to_value(&chunk).unwrap_or(Value::Null)),
                })
            }
            "wait" => {
                let job_id = req_job_id(&args)?;
                let timeout_secs = args
                    .get("timeout_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(JOB_DEFAULT_WAIT_SECS)
                    .clamp(1, JOB_MAX_WAIT_SECS);
                let tail_bytes = args
                    .get("tail_bytes")
                    .and_then(Value::as_u64)
                    .unwrap_or(JOB_DEFAULT_READ_BYTES as u64)
                    .clamp(JOB_MIN_READ_BYTES as u64, JOB_MAX_READ_BYTES as u64)
                    as usize;
                let waited = tokio::select! {
                    _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                    res = self.jobs.wait_job(job_id, Duration::from_secs(timeout_secs)) => res?,
                };
                let Some(rec) = waited else {
                    return Ok(ToolOutput::err(format!("Job `{job_id}` not found.")));
                };
                let chunk = self
                    .jobs
                    .read_job_output(&rec.id, None, tail_bytes)
                    .await?;
                let exit_str = rec
                    .exit_code
                    .map(|c| format!(" exit={c}"))
                    .unwrap_or_default();
                let state_note = match rec.status.is_terminal() {
                    true => "finished",
                    false => "still running after wait window",
                };
                let header = format!(
                    "Job `{}` [{}]{exit_str} ({state_note}) · tail bytes {}..{} of {}\n",
                    rec.id,
                    rec.status.as_str(),
                    chunk.offset,
                    chunk.next_offset,
                    chunk.total_bytes
                );
                Ok(ToolOutput {
                    content: format!("{header}{}", chunk.content),
                    is_error: false,
                    diff: None,
                    metadata: Some(serde_json::to_value(&chunk).unwrap_or(Value::Null)),
                })
            }
            "input" => {
                let job_id = req_job_id(&args)?;
                let input = args
                    .get("input")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `input`".into()))?;
                self.jobs.send_input(job_id, input).await?;
                Ok(ToolOutput::ok(format!(
                    "Delivered {} bytes to stdin of job `{job_id}`.",
                    input.len()
                )))
            }
            "stop" => {
                let job_id = req_job_id(&args)?;
                match self.jobs.stop_job(job_id).await? {
                    Some(rec) => Ok(ToolOutput {
                        content: format!(
                            "Stopped job `{}` (status={}, bytes={}).",
                            rec.id,
                            rec.status.as_str(),
                            rec.bytes_written
                        ),
                        is_error: false,
                        diff: None,
                        metadata: Some(serde_json::to_value(&rec).unwrap_or(Value::Null)),
                    }),
                    None => Ok(ToolOutput::err(format!("Job `{job_id}` not found."))),
                }
            }
            "update" => {
                let job_id = req_job_id(&args)?;
                let label = args.get("label").and_then(Value::as_str).map(String::from);
                let kind = args
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(TaskKind::parse_filter);
                match self.jobs.update_job_meta(job_id, label, kind)? {
                    Some(rec) => Ok(ToolOutput {
                        content: format!(
                            "Updated task `{}` (kind={}, label={:?}).",
                            rec.id,
                            rec.kind.as_str(),
                            rec.label
                        ),
                        is_error: false,
                        diff: None,
                        metadata: Some(serde_json::to_value(&rec).unwrap_or(Value::Null)),
                    }),
                    None => Ok(ToolOutput::err(format!("Task `{job_id}` not found."))),
                }
            }
            "restart" => {
                let job_id = req_job_id(&args)?;
                let spawned = self.jobs.restart_job(job_id).await?;
                Ok(ToolOutput {
                    content: format!(
                        "Restarted task `{job_id}` as `{}` [{}] (pid={:?}). Log: {}",
                        spawned.id,
                        spawned.kind.as_str(),
                        spawned.pid,
                        spawned.log_path
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(serde_json::to_value(&spawned).unwrap_or(Value::Null)),
                })
            }
            "delete" => {
                let job_id = req_job_id(&args)?;
                let deleted = self.jobs.delete_job(job_id).await?;
                Ok(match deleted {
                    true => ToolOutput::ok(format!("Deleted task `{job_id}` and its log file.")),
                    false => ToolOutput::err(format!("Task `{job_id}` not found.")),
                })
            }
            "prune" => {
                let kind = args
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(TaskKind::parse_filter);
                let count = self.jobs.prune_jobs(kind).await?;
                Ok(ToolOutput::ok(format!(
                    "Pruned {count} finished task(s) and cleaned up their logs."
                )))
            }
            other => Err(ZenkoError::Tool(format!(
                "Unknown `job_tool` action `{other}`. Expected one of: {}",
                JOB_TOOL_ACTIONS.join(", ")
            ))),
        }
    }
}

fn req_job_id(args: &Value) -> Result<&str> {
    args.get("job_id")
        .or_else(|| args.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ZenkoError::Tool("missing `job_id`".into()))
}
