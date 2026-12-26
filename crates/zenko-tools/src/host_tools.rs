//! Deferred `host_env` and `desktop_open` tools backed by `HostEnvBridge`.
//!
//! - `host_env`: inspect/refresh machine specs, search discovered/pinned GUI & CLI apps,
//!   manage verified semantic directory bookmarks (`music`, `screenshots`, `downloads`, etc.),
//!   and inspect/record learned app-task patterns (`zenko://host/`).
//! - `desktop_open`: ExecPolicy-audited, argv-only, detached GUI launcher that preserves
//!   Wayland/X11/D-Bus environment variables and records closed-loop launch patterns.

use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    HOST_DEFAULT_LIST_LIMIT, HostAppCategory, HostDesktopOpenRequest, HostDirSource,
    HostDirTrustTier, HostEnvBridge, Result, RiskLevel, TOOL_DESKTOP_OPEN, TOOL_HOST_ENV, Tool,
    ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet,
    ToolSpec, ZenkoError,
};

pub struct HostEnvTool {
    bridge: Arc<dyn HostEnvBridge>,
}

impl HostEnvTool {
    pub fn new(bridge: Arc<dyn HostEnvBridge>) -> Self {
        Self { bridge }
    }
}

fn parse_str_opt<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn parse_string_array(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

#[async_trait]
impl Tool for HostEnvTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Memory
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match zenko_core::is_host_env_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_HOST_ENV.into(),
            description: "Query and manage Zenko's machine-local Host Environment Registry (`zenko://host/`): system specs, installed GUI/CLI apps & MIME defaults, verified semantic directory bookmarks (e.g. `music`, `screenshots`, `downloads`), and learned app-task patterns. Actions: `inspect`, `refresh`, `find_app`, `find_dir`, `bookmark_dir`, `remove_dir`, `pin_app`, `patterns`, `record_pattern`, `forget_pattern`.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "inspect",
                            "refresh",
                            "find_app",
                            "find_dir",
                            "bookmark_dir",
                            "remove_dir",
                            "pin_app",
                            "patterns",
                            "record_pattern",
                            "forget_pattern"
                        ],
                        "description": "Host environment operation (default: `inspect`)"
                    },
                    "query": { "type": "string", "description": "Search filter for apps, dirs, or patterns" },
                    "category": { "type": "string", "enum": zenko_core::HOST_APP_CATEGORIES, "description": "App or directory category" },
                    "alias": { "type": "string", "description": "Directory bookmark alias (e.g. `music`, `screenshots`, `invoices`)" },
                    "path": { "type": "string", "description": "Absolute path for `bookmark_dir`" },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Semantic tags for `bookmark_dir`" },
                    "trust_tier": { "type": "string", "enum": ["read_only", "read_write", "ask_before_write"], "description": "Access trust tier for `bookmark_dir`" },
                    "description": { "type": "string", "description": "Human-readable description for `bookmark_dir`" },
                    "app_id": { "type": "string", "description": "Application ID from `find_app` (for `pin_app` or `record_pattern`)" },
                    "pinned": { "type": "boolean", "description": "Pin or unpin preferred app (for `pin_app`, default true)" },
                    "intent_key": { "type": "string", "description": "Intent slug (e.g. `play-music`, `view-image`) for `record_pattern`/`forget_pattern`" },
                    "label": { "type": "string", "description": "Short pattern label for `record_pattern`" },
                    "target_kind": { "type": "string", "enum": zenko_core::HOST_TARGET_KINDS, "description": "Target type" },
                    "dir_alias": { "type": "string", "description": "Associated directory alias for `record_pattern`" },
                    "command_template": { "type": "array", "items": { "type": "string" }, "description": "Argv template using `{target}` placeholder for `record_pattern`" },
                    "notes": { "type": "string", "description": "Reusable multi-step control notes (e.g. companion CLI flags, IPC socket payload, playlist alias mapping) saved on `record_pattern`" },
                    "detach_gui": { "type": "boolean", "description": "Whether the app launches as a detached GUI process (default true)" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 128, "description": "Maximum results to return" }
                }
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        _ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action = parse_str_opt(&args, "action")
            .unwrap_or("inspect")
            .to_ascii_lowercase();
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(HOST_DEFAULT_LIST_LIMIT);

        match action.as_str() {
            "inspect" | "status" => {
                let snap = self.bridge.host_snapshot(true)?;
                let mut out = String::new();
                if let Some(ref p) = snap.profile {
                    out.push_str(&format!(
                        "Host: {} ({}) | Distro: {} | Desktop: {} ({}) | Audio: {} | Pkg: {} | Hardware: {} cores, {} MB RAM{}\n",
                        p.os,
                        p.arch,
                        if p.distro.is_empty() { "n/a" } else { &p.distro },
                        if p.desktop_env.is_empty() { "n/a" } else { &p.desktop_env },
                        p.display_server,
                        if p.audio_stack.is_empty() { "n/a" } else { &p.audio_stack },
                        if p.package_manager.is_empty() { "n/a" } else { &p.package_manager },
                        p.cpu_cores,
                        p.total_ram_mb,
                        if p.gpu_summary.is_empty() {
                            String::new()
                        } else {
                            format!(", GPU: {}", p.gpu_summary)
                        }
                    ));
                    if !p.media_controller.is_empty() || !p.clipboard_tool.is_empty() {
                        out.push_str(&format!(
                            "Desktop utilities: media_controller=`{}` clipboard=`{}` | toolchains={}\n",
                            p.media_controller,
                            p.clipboard_tool,
                            p.toolchains.len()
                        ));
                    }
                }
                out.push_str(&format!(
                    "Registry totals: {} app(s), {} directory bookmark(s), {} learned pattern(s).\n",
                    snap.total_apps, snap.total_dirs, snap.total_patterns
                ));
                if !snap.dirs.is_empty() {
                    out.push_str("\nVerified Directory Bookmarks:\n");
                    for d in snap.dirs.iter().take(12) {
                        out.push_str(&format!(
                            "- `{}` -> `{}` [{} | {}]\n",
                            d.alias,
                            d.path,
                            d.source.as_str(),
                            if d.exists { "ok" } else { "missing" }
                        ));
                    }
                }
                if !snap.patterns.is_empty() {
                    out.push_str("\nLearned App-Task Patterns:\n");
                    for p in snap.patterns.iter().take(10) {
                        out.push_str(&format!(
                            "- `{}` -> app `{}`{} | `{}` ({} ok){}\n",
                            p.intent_key,
                            p.app_id,
                            p.dir_alias
                                .as_deref()
                                .map(|a| format!(" dir `{a}`"))
                                .unwrap_or_default(),
                            p.command_template.join(" "),
                            p.success_count,
                            if p.notes.is_empty() {
                                String::new()
                            } else {
                                format!(" — {}", p.notes)
                            }
                        ));
                    }
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    metadata: Some(serde_json::to_value(&snap)?),
            diff: None,
                })
            }
            "refresh" => {
                let snap = self.bridge.refresh_host()?;
                Ok(ToolOutput {
                    content: format!(
                        "Refreshed host environment registry: {} app(s), {} dir bookmark(s), {} pattern(s).",
                        snap.total_apps, snap.total_dirs, snap.total_patterns
                    ),
                    is_error: false,
                    metadata: Some(serde_json::to_value(&snap)?),
            diff: None,
                })
            }
            "find_app" => {
                let raw_query = parse_str_opt(&args, "query")
                    .or_else(|| parse_str_opt(&args, "app_id"))
                    .or_else(|| {
                        parse_str_opt(&args, "path")
                            .and_then(|p| p.trim_end_matches('/').rsplit('/').next())
                            .filter(|seg| !seg.is_empty())
                    });
                let category = parse_str_opt(&args, "category");
                let apps = self.bridge.find_apps(raw_query, category, limit)?;
                let mut out = format!("Found {} matching host app(s):\n", apps.len());
                for app in &apps {
                    let companions = match app.companion_clis.is_empty() {
                        true => String::new(),
                        false => format!(" | companion CLIs: `{}`", app.companion_clis.join("`, `")),
                    };
                    let desc = match app.description.is_empty() {
                        true => String::new(),
                        false => format!(" — {}", app.description),
                    };
                    out.push_str(&format!(
                        "- `{}` ({}) [{}]{}{} -> `{}`{}{}\n",
                        app.id,
                        app.name,
                        app.category.as_str(),
                        if app.pinned { " [pinned]" } else { "" },
                        if app.is_default { " [default]" } else { "" },
                        app.exec_argv.join(" "),
                        companions,
                        desc
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    metadata: Some(json!({ "apps": apps })),
                    diff: None,
                })
            }
            "find_dir" => {
                let query = parse_str_opt(&args, "query").or_else(|| parse_str_opt(&args, "alias"));
                let dirs = self.bridge.find_dirs(query, limit)?;
                let mut out = format!("Found {} matching directory bookmark(s):\n", dirs.len());
                for d in &dirs {
                    out.push_str(&format!(
                        "- `{}` -> `{}` [{} | {} | {}] {}\n",
                        d.alias,
                        d.path,
                        d.category,
                        d.source.as_str(),
                        if d.exists { "exists" } else { "missing" },
                        d.description
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    metadata: Some(json!({ "dirs": dirs })),
                    diff: None,
                })
            }
            "bookmark_dir" => {
                let alias = parse_str_opt(&args, "alias")
                    .ok_or_else(|| ZenkoError::Tool("`alias` is required for `bookmark_dir`".into()))?;
                let path = parse_str_opt(&args, "path")
                    .ok_or_else(|| ZenkoError::Tool("`path` is required for `bookmark_dir`".into()))?;
                let category = parse_str_opt(&args, "category").unwrap_or("custom");
                let tags = parse_string_array(&args, "tags");
                let trust_tier = parse_str_opt(&args, "trust_tier")
                    .map(HostDirTrustTier::parse)
                    .unwrap_or(HostDirTrustTier::ReadWrite);
                let description = parse_str_opt(&args, "description").unwrap_or("");
                let saved = self.bridge.bookmark_dir(
                    alias,
                    path,
                    category,
                    tags,
                    trust_tier,
                    HostDirSource::User,
                    description,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Saved directory bookmark `{}` -> `{}` (exists: {}, trust: `{}`).",
                        saved.alias,
                        saved.path,
                        saved.exists,
                        saved.trust_tier.as_str()
                    ),
                    is_error: false,
                    metadata: Some(serde_json::to_value(&saved)?),
                    diff: None,
                })
            }
            "remove_dir" => {
                let alias = parse_str_opt(&args, "alias")
                    .ok_or_else(|| ZenkoError::Tool("`alias` is required for `remove_dir`".into()))?;
                let removed = self.bridge.remove_dir_bookmark(alias)?;
                Ok(ToolOutput {
                    content: match removed {
                        true => format!("Removed directory bookmark `{alias}`."),
                        false => format!("No directory bookmark found for `{alias}`."),
                    },
                    is_error: !removed,
                    metadata: Some(json!({ "alias": alias, "removed": removed })),
                    diff: None,
                })
            }
            "pin_app" => {
                let app_id = parse_str_opt(&args, "app_id")
                    .ok_or_else(|| ZenkoError::Tool("`app_id` is required for `pin_app`".into()))?;
                let pinned = args.get("pinned").and_then(Value::as_bool).unwrap_or(true);
                let cat = parse_str_opt(&args, "category").map(HostAppCategory::parse);
                match self.bridge.pin_app(app_id, pinned, cat)? {
                    Some(app) => Ok(ToolOutput {
                        content: format!(
                            "{} host app `{}` ({}) in category `{}`.",
                            if app.pinned { "Pinned" } else { "Unpinned" },
                            app.id,
                            app.name,
                            app.category.as_str()
                        ),
                        is_error: false,
                        metadata: Some(serde_json::to_value(&app)?),
                        diff: None,
                    }),
                    None => Ok(ToolOutput {
                        content: format!("Host app `{app_id}` not found in registry."),
                        is_error: true,
                        metadata: None,
                        diff: None,
                    }),
                }
            }
            "patterns" => {
                let query = parse_str_opt(&args, "query");
                let pats = self.bridge.list_patterns(query, limit)?;
                let mut out = format!("Found {} learned app-task pattern(s):\n", pats.len());
                for p in &pats {
                    out.push_str(&format!(
                        "- `{}` ({}) -> app `{}`{} | `{}` ({} ok / {} fail){}\n",
                        p.intent_key,
                        p.label,
                        p.app_id,
                        p.dir_alias
                            .as_deref()
                            .map(|a| format!(" dir `{a}`"))
                            .unwrap_or_default(),
                        p.command_template.join(" "),
                        p.success_count,
                        p.fail_count,
                        if p.notes.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", p.notes)
                        }
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    metadata: Some(json!({ "patterns": pats })),
                    diff: None,
                })
            }
            "record_pattern" => {
                let intent_key = parse_str_opt(&args, "intent_key").ok_or_else(|| {
                    ZenkoError::Tool("`intent_key` is required for `record_pattern`".into())
                })?;
                let app_id = parse_str_opt(&args, "app_id").ok_or_else(|| {
                    ZenkoError::Tool("`app_id` is required for `record_pattern`".into())
                })?;
                let label = parse_str_opt(&args, "label").unwrap_or(intent_key);
                let target_kind = parse_str_opt(&args, "target_kind").unwrap_or("file");
                let dir_alias = parse_str_opt(&args, "dir_alias");
                let cmd = parse_string_array(&args, "command_template");
                let notes = parse_str_opt(&args, "notes").unwrap_or("");
                let detach_gui = args
                    .get("detach_gui")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let saved = self.bridge.record_pattern(
                    intent_key,
                    label,
                    target_kind,
                    app_id,
                    dir_alias,
                    cmd,
                    notes,
                    detach_gui,
                    true,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Recorded app-task pattern `{}` -> app `{}` ({} ok).",
                        saved.intent_key, saved.app_id, saved.success_count
                    ),
                    is_error: false,
                    metadata: Some(serde_json::to_value(&saved)?),
                    diff: None,
                })
            }
            "forget_pattern" => {
                let intent_key = parse_str_opt(&args, "intent_key").ok_or_else(|| {
                    ZenkoError::Tool("`intent_key` is required for `forget_pattern`".into())
                })?;
                let deleted = self.bridge.forget_pattern(intent_key)?;
                Ok(ToolOutput {
                    content: match deleted {
                        true => format!("Forgot app-task pattern `{intent_key}`."),
                        false => format!("No app-task pattern found for `{intent_key}`."),
                    },
                    is_error: !deleted,
                    metadata: Some(json!({ "intent_key": intent_key, "deleted": deleted })),
                    diff: None,
                })
            }
            other => Err(ZenkoError::Tool(format!(
                "unsupported `host_env` action `{other}`"
            ))),
        }
    }
}

pub struct DesktopOpenTool {
    bridge: Arc<dyn HostEnvBridge>,
}

impl DesktopOpenTool {
    pub fn new(bridge: Arc<dyn HostEnvBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for DesktopOpenTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Execution
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_DESKTOP_OPEN.into(),
            description: "Safely launch a verified local GUI app or open a file, directory, or URL on the user's desktop (e.g. open an image in the image viewer, play songs in the music player, open a folder). Uses argv-only execution audited by ExecPolicy, preserves Wayland/X11/D-Bus display env, spawns detached so GUI apps never hang Zenko, and automatically learns successful app-task patterns into `zenko://host/patterns/`.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "File path, directory path, relative path inside `dir_alias`, or http(s) URL to open" },
                    "app_id": { "type": "string", "description": "Optional app ID from `host_env(action=\"find_app\")` (e.g. `mpv`, `loupe`, `vlc`, `xdg-open`)" },
                    "category": { "type": "string", "enum": zenko_core::HOST_APP_CATEGORIES, "description": "Optional app category to auto-select the user's pinned/default app" },
                    "intent": { "type": "string", "description": "Optional recurring task intent slug (e.g. `play-music`, `view-image`, `open-screenshots`) used to recall & reinforce learned patterns" },
                    "dir_alias": { "type": "string", "description": "Optional semantic directory bookmark alias (e.g. `music`, `screenshots`, `downloads`) from `zenko://host/dirs/`" },
                    "extra_args": { "type": "array", "items": { "type": "string" }, "description": "Optional extra CLI flags passed directly as argv (e.g. `[\"--shuffle\"]`)" },
                    "detach": { "type": "boolean", "description": "Spawn detached with null stdio so GUI apps do not block Zenko (default true)" }
                }
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        _ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let req = HostDesktopOpenRequest {
            target: parse_str_opt(&args, "target").map(String::from),
            app_id: parse_str_opt(&args, "app_id").map(String::from),
            category: parse_str_opt(&args, "category").map(String::from),
            intent: parse_str_opt(&args, "intent").map(String::from),
            dir_alias: parse_str_opt(&args, "dir_alias").map(String::from),
            extra_args: parse_string_array(&args, "extra_args"),
            detach: args.get("detach").and_then(Value::as_bool).unwrap_or(true),
        };
        let outcome = self.bridge.desktop_open(req, cancel).await?;
        Ok(ToolOutput {
            content: outcome.message.clone(),
            is_error: !outcome.launched,
            metadata: Some(serde_json::to_value(&outcome)?),
            diff: None,
        })
    }
}
