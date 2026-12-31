use clap::{Parser, Subcommand};
use std::path::PathBuf;
use zenko_core::ATTACH_DEFAULT_REPLAY_EVENTS;

#[derive(Parser)]
#[command(
    name = "zenko",
    version,
    about = "Zenko — 100% Native Rust 24/7 Autonomous AI Agent for Humans & AI Agents (Terminal CLI, MCP, WebUI, Telegram)"
)]
pub(crate) struct Cli {
    /// Path to zenko.toml config file
    #[arg(long, global = true)]
    pub(crate) config: Option<PathBuf>,

    /// Emit machine-readable JSON output (ideal for AI agents & scripts)
    #[arg(long, global = true)]
    pub(crate) json: bool,

    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Interactive first-run setup TUI (Providers, Streaming, Gateway)
    Setup,

    /// Start Zenko WebUI & 24/7 autonomous daemon (WebUI + OpenAI API + Telegram + Cron + Unix IPC)
    Web {
        /// Override WebUI port
        #[arg(short, long)]
        port: Option<u16>,
        /// Override WebUI bind address
        #[arg(short, long)]
        bind: Option<String>,
        /// Print WebUI URL and admin token without starting the server
        #[arg(long)]
        info: bool,
    },

    /// Check running daemon status, RAM RSS, gateways, and daily spend
    Status,

    /// Run a prompt/task (reads piped stdin or args; uses running daemon or standalone)
    Ask {
        /// Prompt text (pass `-` or pipe stdin for multi-line prompts)
        prompt: Vec<String>,
        /// Resume an existing session ID
        #[arg(short, long)]
        session: Option<String>,
        /// Override target workspace directory for this run
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Override model ID for this run
        #[arg(short, long)]
        model: Option<String>,
        /// Override tool policy mode (plan | strict | balanced | autonomous)
        #[arg(long)]
        mode: Option<String>,
        /// Maximum seconds before cancelling this run
        #[arg(long)]
        timeout: Option<u64>,
        /// Force standalone inline run (bypass running daemon IPC)
        #[arg(long)]
        standalone: bool,
        /// Wait for HITL approvals instead of failing fast in headless runs
        #[arg(long)]
        wait_approval: bool,
        /// Stream live NDJSON events (thinking, text, tool_start, tool_done, result)
        #[arg(long)]
        stream_json: bool,
    },

    /// Interactive terminal chat REPL (auto-attaches to running `zenko web` daemon)
    Chat {
        /// Resume an existing session ID
        #[arg(short, long)]
        session: Option<String>,
        /// Override workspace directory
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Override model ID
        #[arg(short, long)]
        model: Option<String>,
        /// Tool execution policy (strict | balanced | autonomous)
        #[arg(long)]
        mode: Option<String>,
        /// Force standalone inline runtime (do not attach to running `zenko web` daemon)
        #[arg(long)]
        standalone: bool,
    },

    /// Attach a terminal to a live session on the running `zenko web` daemon (Ctrl+C detaches safely)
    Attach {
        /// Session ID to observe (or `*` for all sessions)
        session_id: String,
        /// Recent messages to replay on attach
        #[arg(long, default_value_t = ATTACH_DEFAULT_REPLAY_EVENTS)]
        replay: usize,
    },

    /// Demote an active foreground shell command in a session to an async background job
    #[command(alias = "bg")]
    Background {
        /// Active session ID
        session_id: String,
    },

    /// Manage conversation sessions (list, show, clear, delete)
    Sessions {
        #[command(subcommand)]
        action: SessionsCmd,
    },

    /// Inspect and resolve pending tool approvals from terminal
    Approvals {
        #[command(subcommand)]
        action: ApprovalsCmd,
    },

    /// Search or add entries in persistent SQLite FTS5 long-term memory
    Memory {
        #[command(subcommand)]
        action: MemoryCmd,
    },

    /// Manage 24/7 recurring cron jobs, heartbeats, and zero-token hub scripts
    Cron {
        #[command(subcommand)]
        action: CronCmd,
    },

    /// Unified ZenkoTasks manager (CRUD, stream, input, restart, delete, prune across shell/build/dev/debug/script/cron/browser/subagent)
    #[command(alias = "jobs")]
    Tasks {
        #[command(subcommand)]
        action: JobsCmd,
    },

    /// Manage Phase 5 async subagents, git worktrees, and inter-agent mailbox
    Agents {
        #[command(subcommand)]
        action: AgentsCmd,
    },

    /// Inspect ~/zenko_hub/ categorized creations (projects, scripts, media, artifacts)
    Hub {
        #[command(subcommand)]
        action: HubCmd,
    },

    /// Inspect or cancel durable SQLite follow-up queue prompts for a session
    Queue {
        #[command(subcommand)]
        action: QueueCmd,
    },

    /// Inspect or answer pending interactive orchestrator clarifications
    Clarify {
        #[command(subcommand)]
        action: ClarifyCmd,
    },

    /// Inject non-destructive mid-flight steering guidance into a running session turn
    Steer {
        /// Active session ID
        session_id: String,
        /// Steering guidance text
        message: Vec<String>,
    },

    /// Query or live-follow categorized logs (session, gateway, webui, tui, cron, system)
    Logs {
        /// Number of recent log lines
        #[arg(short = 'n', long, default_value_t = 50)]
        limit: usize,
        /// Filter category (session | gateway | webui | tui | cron | system)
        #[arg(short = 'c', long)]
        category: Option<String>,
        /// Filter specific channel (agent | tool | input | approve | http | gateway | tui | cron | system)
        #[arg(long)]
        channel: Option<String>,
        /// Filter log level (INFO | WARN | ERROR)
        #[arg(short = 'l', long)]
        level: Option<String>,
        /// Filter to a specific session ID
        #[arg(short = 's', long)]
        session: Option<String>,
        /// Substring search across message, target, and structured JSON payload
        #[arg(short = 'g', long = "grep")]
        search: Option<String>,
        /// Stream live matching logs from the running daemon (Ctrl+C to stop)
        #[arg(short = 'f', long)]
        follow: bool,
    },

    /// Inspect turn-by-turn execution waterfall (LLM tokens, cache, tools, diffs, logs) for a session
    Trace {
        /// Session ID to trace
        session_id: String,
    },

    /// Inspect live per-tier context token budget, KV-cache hits, deferred tools, artifacts & checkpoints
    Context {
        /// Session ID to inspect
        session_id: String,
    },

    /// One-step safe rewind to a workspace checkpoint (preserves manual hand-edits by default)
    Undo {
        /// Session ID to rewind
        session_id: String,
        /// Optional explicit checkpoint ID (defaults to latest non-safety checkpoint)
        #[arg(long)]
        checkpoint: Option<String>,
        /// Rewind mode (`code_and_conversation` | `code_only` | `conversation_only`)
        #[arg(long, default_value = "code_and_conversation")]
        mode: String,
        /// Optional specific relative file path(s) to restore
        #[arg(long = "file")]
        files: Vec<String>,
        /// Overwrite manual hand-edits made after the last agent turn
        #[arg(long)]
        force: bool,
        /// Skip writing an abandoned-branch lesson summary note
        #[arg(long)]
        no_summary: bool,
    },

    /// Manage shadow-git workspace checkpoints (list, diff preview, rewind, prune)
    Checkpoints {
        #[command(subcommand)]
        action: CheckpointsCmd,
    },

    /// Manage durable SQLite Session Task DAGs (list, ready, create, update, claim, delete, clear)
    Dag {
        #[command(subcommand)]
        action: DagCmd,
    },

    /// Plan Mode operations (approve a session's read-only plan to unlock mutations)
    Plan {
        #[command(subcommand)]
        action: PlanCmd,
    },

    /// Developer diagnostics: dry-run tools, inspect ExecPolicy lexer, prompt snapshot, logs dir, or export a scrubbed bundle
    Debug {
        #[command(subcommand)]
        action: DebugCmd,
    },

    /// Manage Linux systemd --user 24/7 background service unit
    Service {
        #[command(subcommand)]
        action: ServiceCmd,
    },

    /// Gateway management (pairing codes, allowlists)
    Gateway {
        #[command(subcommand)]
        action: GatewayCmd,
    },

    /// Run health, vault, provider, and Telegram diagnostics
    Doctor,

    /// Start Model Context Protocol (MCP) stdio server for AI-agent integration
    Mcp {
        /// Tool-surface profile (`core` = 12 lean tools + dispatch/pipe, `dev` = 24, `full` = all)
        #[arg(long, default_value = "core")]
        profile: String,
    },

    /// Manage external MCP client servers (`stdio` & Streamable HTTP) and live tool discovery
    McpClient {
        #[command(subcommand)]
        action: McpClientCmd,
    },

    /// Inspect or stop pooled Language Server Protocol (LSP) servers powering `lsp_tool`
    Lsp {
        #[command(subcommand)]
        action: LspCmd,
    },

    /// Manage procedural skills (`~/.zenko/skills/`), draft approval, and `.history/` rollback
    Skills {
        #[command(subcommand)]
        action: SkillsCmd,
    },

    /// Manage 24/7 bounded autonomous verify-until-green Goal Loops
    Goals {
        #[command(subcommand)]
        action: GoalsCmd,
    },

    /// Inspect declarative webhook routing rules and workspace file-change watchers
    Triggers {
        #[command(subcommand)]
        action: TriggersCmd,
    },

    /// Export scrubbed multi-turn trajectories (`jsonl`, `sharegpt`, or `markdown`)
    Export {
        /// Optional single session ID to export (omit with `--all` for filtered batch export)
        session_id: Option<String>,
        /// Export all matching sessions in batch mode
        #[arg(long)]
        all: bool,
        /// Output format: `jsonl` | `sharegpt` | `markdown`
        #[arg(short, long, default_value = "jsonl")]
        format: String,
        /// Optional time window (`24h`, `7d`, `2w`, or ISO date) for batch export
        #[arg(long)]
        since: Option<String>,
        /// Optional channel filter (`web`, `cli`, `telegram`, `goal`, `webhook`)
        #[arg(long)]
        channel: Option<String>,
        /// Export only sessions linked to a passing Goal Loop verification (`exit_code == 0`)
        #[arg(long)]
        verified_only: bool,
        /// Minimum user turns required per session
        #[arg(long, default_value_t = 0)]
        min_turns: usize,
        /// Include assistant reasoning/thinking blocks (`<think>` in ShareGPT)
        #[arg(long)]
        include_thinking: bool,
        /// Replace home & workspace paths with `<HOME>` / `<WORKSPACE>`
        #[arg(long)]
        anonymize_paths: bool,
        /// Export every event in the session tree instead of only the active branch
        #[arg(long)]
        all_branches: bool,
        /// Optional output file path (defaults to stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Inspect Token Economy ROI, discover missed savings, and trust/verify `.zenko/filters.toml`
    Economy {
        #[command(subcommand)]
        action: EconomyCmd,
    },
    /// Run deterministic offline Self-Improvement Benchmark & Regression Eval Harness (zero LLM)
    Eval {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Maximum recorded Case/Feedback entries to replay against live retrieval
        #[arg(short = 'n', long, default_value_t = zenko_core::EVAL_DEFAULT_CASE_LIMIT)]
        limit: usize,
    },
    /// Run Zenko Shield zero-LLM Harness Security & Hygiene Audit (config, Vault, MCP, hooks, skills, prompts, workspace)
    Audit {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Exit non-zero if any finding meets or exceeds this severity (critical | high | medium | low)
        #[arg(long)]
        fail_on: Option<String>,
        /// Output format (`text` | `json` | `sarif`)
        #[arg(short = 'f', long, default_value = zenko_core::AUDIT_FORMAT_TEXT)]
        format: String,
        /// Optional file path to write the rendered audit output (e.g. `zenko-shield-audit.sarif.json`)
        #[arg(short = 'o', long)]
        output: Option<PathBuf>,
    },
    /// Inspect or switch runtime Hook Profile (`minimal` | `standard` | `strict`) and toggle built-in quality-gate hooks
    Hooks {
        #[command(subcommand)]
        action: Option<HooksCmd>,
    },
    /// Export or safely import versioned Cross-Workspace Portable Capability Packs (`.zenko-pack.json`)
    Pack {
        #[command(subcommand)]
        action: PackCmd,
    },
    /// Inspect, run, approve, delete, or view history of declarative DAG workflows (`zenko://workflows/`)
    #[command(alias = "workflow")]
    Workflows {
        #[command(subcommand)]
        action: Option<WorkflowsCmd>,
    },
    /// Inspect and manage Zenko's machine-local Host Environment Registry (`zenko://host/`: specs, apps, directory bookmarks, learned patterns)
    Host {
        #[command(subcommand)]
        action: Option<HostCmd>,
    },
    /// Launch, install, or inspect standalone desktop ZBrowser (`zenko-browser`)
    Browser {
        #[command(subcommand)]
        action: Option<BrowserCmd>,
    },
    /// Native pure-Rust Office & PDF productivity suite (Zenko ZCraft)
    Zcraft {
        #[command(subcommand)]
        action: ZCraftCmd,
    },
}

#[derive(Subcommand)]
pub(crate) enum PackCmd {
    /// Export secret-scrubbed workflows, skills, OKF concepts, research topics, and relations
    Export {
        /// Pack name (defaults to `<workspace>-pack`)
        #[arg(long)]
        name: Option<String>,
        /// Pack description
        #[arg(long)]
        description: Option<String>,
        /// Filter specific workflow slugs (comma-separated or repeatable)
        #[arg(long, value_delimiter = ',')]
        workflows: Vec<String>,
        /// Filter specific skill slugs (comma-separated or repeatable)
        #[arg(long, value_delimiter = ',')]
        skills: Vec<String>,
        /// Filter specific OKF concept IDs (comma-separated or repeatable)
        #[arg(long, value_delimiter = ',')]
        okf: Vec<String>,
        /// Filter specific Research Vault topic slugs (comma-separated or repeatable)
        #[arg(long, value_delimiter = ',')]
        research: Vec<String>,
        /// Include built-in workflows & skills in unfiltered exports
        #[arg(long)]
        include_builtins: bool,
        /// Optional workspace path override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Destination file path (defaults to `<name>.zenko-pack.json`)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Import a `.zenko-pack.json` bundle with ExecPolicy, Kahn DAG, and skill lint auditing
    Import {
        /// Path to the `.zenko-pack.json` file
        file: PathBuf,
        /// Save imported workflows into repo `.zenko/workflows/` instead of global `~/.zenko/workflows/`
        #[arg(long)]
        workspace_scope: bool,
        /// Immediately activate imported workflows & skills (default stages safely as Draft)
        #[arg(long)]
        activate: bool,
        /// Optional workspace path override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Auto-detect repository stack manifests and recommend curated lean Starter Packs
    Recommend {
        /// Optional workspace path override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Selectively install a curated Starter Pack (`rust-core`, `typescript-web`, `python-backend`, `go-service`, `security-review`)
    Install {
        /// Starter pack ID (run `zenko pack recommend` to see all options)
        pack_id: String,
        /// Install only the pack's procedural skill(s) (skip workflows)
        #[arg(long)]
        skills_only: bool,
        /// Install only the pack's declarative DAG workflow(s) (skip skills)
        #[arg(long)]
        workflows_only: bool,
        /// Save workflows into repo `.zenko/workflows/` instead of global `~/.zenko/workflows/`
        #[arg(long)]
        workspace_scope: bool,
        /// Immediately activate installed skills & workflows (default stages safely as Draft)
        #[arg(long)]
        activate: bool,
        /// Optional workspace path override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(crate) enum HostCmd {
    /// Show machine specs, verified directory bookmarks, and learned app-task patterns
    Status,
    /// Force re-probe OS specs, `.desktop` / `mimeapps.list` apps, and XDG directories
    Refresh,
    /// List or search discovered GUI & CLI applications
    Apps {
        /// Optional substring search query
        #[arg(short, long)]
        query: Option<String>,
        /// Optional category filter (`music`, `image_viewer`, `video`, `browser`, `editor`, `document`, `file_manager`)
        #[arg(short, long)]
        category: Option<String>,
        #[arg(short = 'n', long, default_value_t = zenko_core::HOST_DEFAULT_LIST_LIMIT)]
        limit: usize,
    },
    /// Bookmark a semantic directory alias (e.g. `zenko host bookmark music ~/Music`)
    Bookmark {
        alias: String,
        path: PathBuf,
        #[arg(long)]
        category: Option<String>,
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        /// Access trust tier (`read_only` | `read_write` | `ask_before_write`)
        #[arg(long)]
        trust: Option<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Remove a saved directory bookmark by alias
    Unbookmark { alias: String },
    /// Pin (or `--unpin`) a preferred desktop app for its category
    Pin {
        app_id: String,
        #[arg(long)]
        unpin: bool,
        #[arg(long)]
        category: Option<String>,
    },
    /// Forget a learned app-task pattern by intent key
    ForgetPattern { intent_key: String },
}

#[derive(Subcommand)]
pub(crate) enum EconomyCmd {
    /// Display net token savings, per-command-family breakdown, and custom filter trust status
    Gain {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Scan recent session history for uncompressed noisy shell/git commands (`rtk discover`-style)
    Discover {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Maximum missed-savings opportunities to list
        #[arg(short = 'n', long, default_value_t = 10)]
        limit: usize,
    },
    /// Validate and pin SHA-256 trust for `<workspace>/.zenko/filters.toml`
    Trust {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Revoke trust for `<workspace>/.zenko/filters.toml`
    Untrust {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Validate `<workspace>/.zenko/filters.toml` schema and run all inline `[[tests]]`
    VerifyFilters {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Score repository micro-skills with confidence decay and evolve corroborated clusters (>=3) into Draft skills
    Evolve {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Preview clusters & decayed instincts without retiring or creating draft skills
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum SessionsCmd {
    /// List recent sessions
    List {
        #[arg(short = 'n', long, default_value_t = 25)]
        limit: usize,
    },
    /// Full-text search across past session transcripts (FTS5)
    Search {
        /// Search query keywords
        query: String,
        /// Optional time window (`24h`, `7d`, `2w`, or ISO date)
        #[arg(long)]
        since: Option<String>,
        /// Filter by channel (`web`, `cli`, `telegram`, `cron`, `api`)
        #[arg(long)]
        channel: Option<String>,
        /// Workspace filter (`all` | `current` | explicit path)
        #[arg(long, default_value = "all")]
        workspace: String,
        /// Filter by speaker role (`user` | `assistant` | `tool`)
        #[arg(long)]
        role: Option<String>,
        #[arg(short = 'n', long, default_value_t = 12)]
        limit: usize,
    },
    /// Show active branch transcript for a session
    Show { id: String },
    /// Clear events in a session
    Clear { id: String },
    /// Delete a session
    Delete { id: String },
}

#[derive(Subcommand)]
pub(crate) enum ApprovalsCmd {
    /// List pending tool approvals
    List,
    /// Approve a pending tool execution once
    Approve { id: String },
    /// Approve and always allow this tool for the daemon lifetime
    Always { id: String },
    /// Deny a pending tool execution
    Deny { id: String },
}

#[derive(Subcommand)]
pub(crate) enum MemoryCmd {
    /// Search hybrid scoped memory (empty query lists recent entries)
    Search {
        #[arg(default_value = "")]
        query: String,
        /// Scope filter (`all` | `current` | `project` | `global`)
        #[arg(long, default_value = "all")]
        scope: String,
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
    },
    /// Add (or near-duplicate merge) a persistent memory entry
    Add {
        title: String,
        content: String,
        #[arg(long, default_value = "fact")]
        kind: String,
        /// Scope (`global` | `project`)
        #[arg(long, default_value = "global")]
        scope: String,
    },
    /// Update an existing memory entry by ID
    Update {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        content: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        scope: Option<String>,
    },
    /// Delete a memory entry by ID
    Delete { id: String },
    /// Run background 2-stage memory consolidation ("Dream") now
    Dream {
        /// Ignore session count and cooldown gates
        #[arg(long)]
        force: bool,
    },
    /// List reversible `.history/` snapshots of memory Markdown docs
    History {
        /// Optional doc filter (`USER.md`, `MEMORY.md`, `SOUL.md`, `ZENKO.md`)
        #[arg(long)]
        doc: Option<String>,
    },
    /// Restore a memory doc from a `.history/` snapshot ID
    Rollback { snapshot_id: String },
}

#[derive(Subcommand)]
pub(crate) enum CronCmd {
    /// List scheduled 24/7 jobs
    List,
    /// Schedule a new recurring cron job, heartbeat, or zero-token script job
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        expr: String,
        #[arg(long)]
        prompt: Option<String>,
        /// Script filename/subpath inside ~/zenko_hub/scripts/ (for --kind script)
        #[arg(long)]
        script: Option<String>,
        #[arg(long, default_value = "cron")]
        kind: String,
    },
    /// Edit an existing cron job
    Edit {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        expr: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        script: Option<String>,
    },
    /// Pause a scheduled cron job
    Pause { id: String },
    /// Resume a paused cron job
    Resume { id: String },
    /// Trigger a cron job immediately (LLM or zero-token script)
    Run { id: String },
    /// Delete a scheduled job by ID
    Delete { id: String },
}

#[derive(Subcommand)]
pub(crate) enum JobsCmd {
    /// List running and recent ZenkoTasks (filterable by --kind or --session)
    List {
        /// Optional filter by session ID
        #[arg(short, long)]
        session: Option<String>,
        /// Optional category filter (shell|build|dev|debug|script|cron|browser|subagent)
        #[arg(short, long)]
        kind: Option<String>,
        #[arg(short = 'n', long, default_value_t = 25)]
        limit: usize,
    },
    /// Start a categorized background task directly
    Start {
        /// Category (auto-inferred from command if omitted)
        #[arg(short, long)]
        kind: Option<String>,
        /// Optional human-readable label
        #[arg(short, long)]
        label: Option<String>,
        /// Optional workspace directory override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Command to run
        command: Vec<String>,
    },
    /// Read streamed output from a task log
    Read {
        id: String,
        /// Byte offset (omit for latest tail)
        #[arg(long)]
        offset: Option<u64>,
        #[arg(long)]
        max_bytes: Option<usize>,
    },
    /// Send stdin text to a running task
    Input {
        id: String,
        text: String,
    },
    /// Update a task's label or category kind
    Update {
        id: String,
        #[arg(short, long)]
        label: Option<String>,
        #[arg(short, long)]
        kind: Option<String>,
    },
    /// Restart an existing task with the same command, kind, and label
    Restart { id: String },
    /// Wait (event-driven, zero-CPU) for a task to finish and show its tail output
    Wait {
        id: String,
        /// Max seconds to wait (default 30, max 120)
        #[arg(long)]
        timeout: Option<u64>,
    },
    /// Live-follow output from a running task (zero-polling, Ctrl+C detaches safely)
    Follow { id: String },
    /// Stop a running task and its process group
    Stop { id: String },
    /// Delete a task record and its categorized log file
    Delete { id: String },
    /// Prune finished tasks and delete their logs (optionally filtered by --kind)
    Prune {
        #[arg(short, long)]
        kind: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum AgentsCmd {
    /// List subagents across sessions (optionally filtered by --parent)
    List {
        #[arg(short, long)]
        parent: Option<String>,
        #[arg(short = 'n', long, default_value_t = zenko_core::SUBAGENT_LIST_DEFAULT_LIMIT)]
        limit: usize,
    },
    /// Show detailed subagent summary, structured JSON output, and mailbox messages
    Show { id: String },
    /// Spawn a scoped subagent (`explorer` | `architect` | `coder` | `verifier`)
    Spawn {
        /// Declarative role ID (`explorer` | `architect` | `coder` | `verifier`)
        role: String,
        /// Self-contained goal prompt
        goal: Vec<String>,
        /// Optional parent session ID
        #[arg(short, long)]
        parent: Option<String>,
        /// Workspace isolation mode (`inherit` | `worktree`)
        #[arg(short, long)]
        workspace: Option<String>,
        /// Optional model override
        #[arg(short, long)]
        model: Option<String>,
        /// Run in background and return agent ID immediately
        #[arg(long)]
        bg: bool,
        /// Fork a bounded digest of the parent session's active branch
        #[arg(long)]
        fork_context: bool,
        /// Snapshot uncommitted parent edits into the isolated git worktree
        #[arg(long)]
        include_uncommitted: bool,
        /// Optional wall-clock timeout ceiling in seconds
        #[arg(long)]
        max_duration: Option<u64>,
        /// Optional USD spend ceiling
        #[arg(long)]
        max_cost: Option<f64>,
    },
    /// Event-driven zero-CPU wait for a subagent to complete
    Wait {
        id: String,
        #[arg(long)]
        timeout: Option<u64>,
    },
    /// Send a targeted mailbox / steering / resume message to a subagent
    Message {
        id: String,
        message: Vec<String>,
        /// Do not auto-resume an idle/completed subagent (queue in mailbox only)
        #[arg(long)]
        no_resume: bool,
        /// Interrupt a currently running subagent and restart it with this guidance
        #[arg(long)]
        interrupt: bool,
    },
    /// Inspect git diff and changed files inside a worktree-isolated subagent
    Diff { id: String },
    /// Cleanly merge a completed worktree subagent's branch into the parent repo
    Merge {
        id: String,
        /// Keep the temporary worktree and branch after merging
        #[arg(long)]
        keep: bool,
    },
    /// Discard a completed/stopped subagent's git worktree and branch without merging
    Discard { id: String },
    /// Prune orphaned crash-leftover worktree directories under ~/.zenko/worktrees/
    Prune,
    /// Cascade-kill a subagent, its descendants, and child shell jobs
    Kill {
        id: String,
        /// Preserve the git worktree instead of removing it
        #[arg(long)]
        keep_worktree: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum HubCmd {
    /// List categorized files & projects inside ~/zenko_hub/
    List {
        #[arg(short, long)]
        category: Option<String>,
        #[arg(short = 'n', long, default_value_t = 100)]
        limit: usize,
    },
    /// Print resolved ~/zenko_hub/ root path (ensuring subfolders exist)
    Path,
}

#[derive(Subcommand)]
pub(crate) enum QueueCmd {
    /// List durable queued follow-up prompts for a session
    List { session_id: String },
    /// Cancel a queued follow-up prompt by ID
    Cancel { session_id: String, queue_id: String },
}

#[derive(Subcommand)]
pub(crate) enum ClarifyCmd {
    /// List pending interactive clarification cards
    List {
        #[arg(short, long)]
        session: Option<String>,
    },
    /// Answer a pending clarification card by ID and option ID
    Answer {
        id: String,
        option_id: String,
        #[arg(long)]
        custom: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum CheckpointsCmd {
    /// List saved workspace checkpoints (optionally filtered by session ID)
    List {
        /// Optional positional session ID (alternative to `--session`)
        session_id: Option<String>,
        #[arg(short, long)]
        session: Option<String>,
        #[arg(short = 'n', long, default_value_t = zenko_core::CHECKPOINT_LIST_DEFAULT_LIMIT)]
        limit: usize,
    },
    /// Preview unified diff and manual hand-edit conflicts for a checkpoint
    Diff { checkpoint_id: String },
    /// Rewind code and/or conversation to a specific checkpoint ID
    Rewind {
        checkpoint_id: String,
        #[arg(long, default_value = "code_and_conversation")]
        mode: String,
        #[arg(long = "file")]
        files: Vec<String>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        no_summary: bool,
    },
    /// Prune expired workspace checkpoints and run shadow-git garbage collection
    Prune,
}

#[derive(Subcommand)]
pub(crate) enum DagCmd {
    /// List all durable SQLite Task DAG nodes for a session
    List { session_id: String },
    /// List topologically ready (unblocked pending) Task DAG nodes for a session
    Ready { session_id: String },
    /// Create a new Task DAG node in SQLite
    Create {
        session_id: String,
        title: String,
        #[arg(long)]
        id: Option<String>,
        #[arg(long = "dep")]
        depends_on: Vec<String>,
        #[arg(long)]
        verify: Option<String>,
        #[arg(long, default_value_t = 0)]
        priority: i32,
    },
    /// Update a Task DAG node's status, notes, or verification evidence
    Update {
        session_id: String,
        task_id: String,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        owner: Option<String>,
        #[arg(long)]
        evidence: Option<String>,
        #[arg(long)]
        notes: Option<String>,
    },
    /// Atomically claim a ready Task DAG node for an owner/worker ID
    Claim {
        session_id: String,
        task_id: String,
        #[arg(long, default_value = "cli")]
        owner: String,
    },
    /// Delete a Task DAG node (and clean dangling downstream dependencies)
    Delete { session_id: String, task_id: String },
    /// Clear all Task DAG nodes for a session
    Clear { session_id: String },
}

#[derive(Subcommand)]
pub(crate) enum PlanCmd {
    /// Approve a session's read-only plan and promote its permission mode (`autonomous` | `balanced` | `strict`)
    Approve {
        session_id: String,
        #[arg(long, default_value = "autonomous")]
        mode: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum GatewayCmd {
    /// Generate a 6-character one-time pairing code for Telegram
    Pair {
        #[arg(long, default_value = "owner")]
        role: String,
    },
    /// List paired Telegram peers
    Peers,
}

#[derive(Subcommand)]
pub(crate) enum DebugCmd {
    /// Invoke a Zenko tool directly without calling an LLM (pass `list` to see all tools)
    Tool {
        /// Tool name (or `list`)
        name: String,
        /// Optional JSON object of tool arguments (e.g. '{"path":"Cargo.toml"}')
        args: Option<String>,
        /// Optional workspace directory override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Test a shell command against the deterministic POSIX lexer & ExecPolicy evaluator
    Policy {
        /// Shell command string to inspect
        command: String,
        /// Override permission mode (strict | balanced | autonomous)
        #[arg(long)]
        mode: Option<String>,
    },
    /// Test a prompt against the deterministic Phase 2 Orchestrator Triage & Model Router
    Triage {
        /// Prompt text to classify
        prompt: String,
        /// Override permission mode (strict | balanced | autonomous)
        #[arg(long)]
        mode: Option<String>,
    },
    /// Inspect the frozen KV-cache system prompt snapshot, hash, and token estimate
    Prompt {
        /// Optional workspace directory override
        #[arg(short, long)]
        workspace: Option<PathBuf>,
        /// Print the full assembled system prompt text
        #[arg(long)]
        full: bool,
    },
    /// Inspect categorized JSONL log directory sizes, SQLite row counts, and wire-capture status
    LogsDir,
    /// Generate a secret-scrubbed diagnostic JSON bundle safe for sharing in bug reports
    Bundle {
        /// Output file path (defaults to ./zenko-debug-bundle-<timestamp>.json)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Max recent log entries per category to include
        #[arg(short = 'n', long, default_value_t = 100)]
        limit: usize,
    },
    /// Run Zenko's full-catalog wire-budget audit & live multi-turn model tool-calling eval
    EvalTools {
        /// Optional model override (e.g. `openai_codex::gpt-5.4` or `groq::...`)
        #[arg(short, long)]
        model: Option<String>,
        /// Eval suite slice: all | discovery | read_edit | batch | safety | zcraft | local_slm
        #[arg(short, long, default_value = "all")]
        suite: String,
        /// Optional local tool profile override: auto | native | compact_native | compact_tscg_gbnf
        #[arg(long)]
        profile: Option<String>,
        /// Per-case USD spend ceiling (optional)
        #[arg(long)]
        max_cost: Option<f64>,
        /// Run deterministic catalog audit + workspace fixture checks without calling an LLM
        #[arg(long)]
        dry_run: bool,
    },
    /// Run Zenko's 8-workload Context, KV-Cache & Security Benchmark Arena vs KeepAll baseline
    BenchContext,
    /// Run Zenko's Browser Benchmark Arena (AXTree, Lazy 1-RTT IPC, Watchdog, Flow Discovery, optional --live SPA E2E)
    BenchBrowser {
        /// Launch a real browser engine against an in-process local SPA fixture (Shadow DOM, iframes, Change Observation, WebMCP)
        #[arg(long)]
        live: bool,
        /// Optional browser backend override for `--live` (e.g. `webkit`, `cdp`, `firefox`)
        #[arg(long)]
        backend: Option<String>,
    },
    /// Inspect ZBrowser health (WebKit2GTK, GStreamer H.264/VP9/AAC codecs, cookies DB, search engines, vault logins)
    BrowserDoctor,
}

#[derive(Subcommand)]
pub(crate) enum ServiceCmd {
    /// Print the generated systemd --user unit file (`zenko.service`)
    Unit,
    /// Install `~/.config/systemd/user/zenko.service` and reload systemd
    Install {
        /// Also run `systemctl --user enable --now zenko.service`
        #[arg(long)]
        enable: bool,
    },
    /// Show `systemctl --user status zenko.service`
    Status,
}

#[derive(Subcommand)]
pub(crate) enum McpClientCmd {
    /// List configured external MCP client servers and their discovered deferred tools
    List,
    /// Add or update an external MCP server (`stdio` or Streamable HTTP `2025-03-26`)
    Add(Box<McpClientAddArgs>),
    /// Remove an external MCP server and unregister its `mcp__<name>__*` tools
    Remove { name: String },
    /// Enable or disable a configured external MCP server
    Toggle {
        name: String,
        /// Explicitly set enabled (`true` | `false`); omit to invert current state
        #[arg(long)]
        enabled: Option<bool>,
    },
    /// Connect to a configured external MCP server and refresh its cached deferred tool catalog
    Sync { name: String },
}

#[derive(Subcommand)]
pub(crate) enum LspCmd {
    /// Show configured LSP languages and currently pooled active language server processes
    Status,
    /// Cleanly stop all currently pooled LSP language server processes
    Stop,
}

#[derive(Subcommand)]
pub(crate) enum SkillsCmd {
    /// List installed global and workspace skills (including pending drafts)
    List,
    /// Show a skill's SKILL.md content (or a specific reference subfile)
    Show {
        slug: String,
        #[arg(long)]
        file: Option<String>,
    },
    /// Create or update a procedural skill under `~/.zenko/skills/`
    Create {
        slug: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long)]
        content: String,
    },
    /// Enable or disable a skill
    Toggle {
        slug: String,
        #[arg(long)]
        enabled: bool,
    },
    /// Approve a pending draft skill so it activates in `<available_skills>`
    Approve { slug: String },
    /// List `.history/` version backups for skills
    History {
        #[arg(long)]
        slug: Option<String>,
    },
    /// Roll back a skill to a previous `.history/` snapshot ID
    Rollback { snapshot_id: String },
    /// Delete a skill (automatically snapshots pre-delete backup into `.history/`)
    Delete { slug: String },
}

#[derive(Subcommand)]
pub(crate) enum GoalsCmd {
    /// List persistent 24/7 autonomous Goal Loops
    List {
        #[arg(short = 'n', long, default_value_t = zenko_core::GOAL_LOOP_LIST_DEFAULT_LIMIT)]
        limit: usize,
    },
    /// Show detailed status and recent verification runs for a Goal Loop
    Show { id: String },
    /// Create a new bounded autonomous verify-until-green Goal Loop
    Create {
        #[arg(long)]
        name: String,
        #[arg(long)]
        goal: String,
        /// Verification command argv (`--verify cargo --verify test --verify --workspace`)
        #[arg(long = "verify", required = true)]
        verify_cmd: Vec<String>,
        #[arg(long)]
        workspace: Option<PathBuf>,
        #[arg(long)]
        interval: Option<u64>,
        #[arg(long)]
        max_iterations: Option<usize>,
        #[arg(long)]
        max_budget: Option<f64>,
        #[arg(long)]
        stalls: Option<usize>,
        #[arg(long)]
        auto_rewind: bool,
        #[arg(long)]
        model: Option<String>,
    },
    /// Pause an active Goal Loop
    Pause { id: String },
    /// Resume a paused/stalled Goal Loop
    Resume { id: String },
    /// Run a single Goal Loop iteration immediately
    Run { id: String },
    /// Delete a Goal Loop and its run ledger
    Delete { id: String },
}

#[derive(Subcommand)]
pub(crate) enum TriggersCmd {
    /// List configured webhook routing rules and workspace watchers with live rate-limit telemetry
    List,
}


#[derive(clap::Args)]
pub(crate) struct McpClientAddArgs {
    /// Unique server name (tools become `mcp__<name>__<tool>`)
    #[arg(long)]
    pub(crate) name: String,
    /// Transport (`stdio` | `http`)
    #[arg(long, default_value = "stdio")]
    pub(crate) transport: String,
    /// Executable command (for `stdio` transport)
    #[arg(long, default_value = "")]
    pub(crate) command: String,
    /// Command argument (repeatable, for `stdio`)
    #[arg(long = "arg")]
    pub(crate) args: Vec<String>,
    /// Streamable HTTP endpoint URL (for `http` transport)
    #[arg(long, default_value = "")]
    pub(crate) url: String,
    /// SecretVault key name used as `Authorization: Bearer <secret>` (for `http`)
    #[arg(long)]
    pub(crate) auth_secret: Option<String>,
    /// Environment secret mapping `ENV_VAR=VAULT_KEY` (repeatable, for `stdio`)
    #[arg(long = "env-secret")]
    pub(crate) env_secrets: Vec<String>,
    /// Optional remote tool allowlist (repeatable)
    #[arg(long = "allow-tool")]
    pub(crate) enabled_tools: Vec<String>,
    /// Optional remote tool denylist overriding allowlist (repeatable)
    #[arg(long = "deny-tool")]
    pub(crate) disabled_tools: Vec<String>,
    /// Optional risk override (`safe` | `moderate` | `dangerous`)
    #[arg(long)]
    pub(crate) risk: Option<String>,
    /// Allow concurrent parallel calls to this MCP server
    #[arg(long)]
    pub(crate) parallel: bool,
    /// Permit private/loopback URLs for local HTTP MCP servers
    #[arg(long)]
    pub(crate) allow_private_url: bool,
    /// Immediately connect and sync `tools/list` after saving
    #[arg(long)]
    pub(crate) sync: bool,
}

#[derive(Subcommand)]
pub(crate) enum HooksCmd {
    /// Show active Hook Profile, env overrides, and built-in quality-gate hook states
    Status,
    /// Set persistent Hook Profile (`minimal` | `standard` | `strict`)
    Profile {
        /// Target strictness profile (`minimal` | `standard` | `strict`)
        level: String,
    },
    /// Enable a previously disabled built-in or custom hook by ID
    Enable {
        /// Hook ID (e.g. `post_edit.conflict_and_hygiene`)
        hook_id: String,
    },
    /// Disable a built-in or custom hook by ID without deleting it
    Disable {
        /// Hook ID (e.g. `post_edit.stack_check`)
        hook_id: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum WorkflowsCmd {
    /// List active, draft, built-in, and auto-active stack workflows for the workspace
    List {
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Show stages, verify commands, triggers, and run telemetry for a workflow
    Show {
        /// Workflow slug (e.g. `rust-verify-dag` or `ts-typecheck-build`)
        slug: String,
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Execute a workflow DAG and print stage-by-stage results (exits non-zero on failure)
    Run {
        /// Workflow slug to run
        slug: String,
        /// Optional goal override passed to agent stages
        #[arg(short, long)]
        goal: Option<String>,
        /// Optional prior run ID to resume from completed stages
        #[arg(long)]
        resume: Option<String>,
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Approve a draft workflow so it can be executed
    Approve {
        /// Workflow slug to approve
        slug: String,
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// Delete a user or workspace workflow
    Delete {
        /// Workflow slug to delete
        slug: String,
        /// Optional workspace path (defaults to configured workspace)
        #[arg(short, long)]
        workspace: Option<PathBuf>,
    },
    /// List recent workflow execution history from SQLite
    History {
        /// Optional workflow slug filter
        #[arg(short, long)]
        slug: Option<String>,
        /// Maximum runs to display
        #[arg(short = 'n', long, default_value_t = zenko_core::WORKFLOW_RUN_DEFAULT_LIMIT)]
        limit: usize,
    },
}

#[derive(Subcommand)]
pub(crate) enum BrowserCmd {
    /// Launch standalone desktop ZBrowser (or open URLs in the already-running instance)
    Open {
        /// Optional URLs or !bang search queries to open in tabs
        urls: Vec<String>,
        /// Open an ephemeral private window (no saved cookies/history/IPC socket)
        #[arg(long)]
        private: bool,
        /// Open a separate desktop window instead of reusing an existing instance
        #[arg(long)]
        new_window: bool,
    },
    /// Install `zenko-browser` into ~/.local/bin + XDG desktop launcher & hicolor icon
    Install {
        /// Also register ZBrowser as the system default web browser (`xdg-settings`)
        #[arg(long)]
        set_default: bool,
    },
    /// Remove desktop launcher entry, icon, and ~/.local/bin/zenko-browser (keeps bookmarks & vault)
    Uninstall,
    /// Show desktop install status and inspect any live standalone ZBrowser instance
    Status,
    /// Run browser codec, profile, and standalone IPC diagnostics
    Doctor,
}

#[derive(Subcommand)]
pub(crate) enum ZCraftCmd {
    /// List Zenko's built-in 60/30/10 executive templates (PDF, DOCX, PPTX) & selectable themes
    Templates {
        /// Optional target format filter (`pdf` | `docx` | `pptx`)
        #[arg(long)]
        format: Option<String>,
        /// Optional intent query to deterministically rank best matching templates
        #[arg(long)]
        query: Option<String>,
    },
    /// Inspect PDF, DOCX, XLSX/CSV, or PPTX metadata, structure, sheets, slides, formulas, tracked changes, and extracted text
    Inspect {
        /// Path to PDF, DOCX, XLSX, PPTX, or CSV file
        file: PathBuf,
        /// Detail level (`metadata_only` | `summary` | `full`)
        #[arg(long, default_value = "summary")]
        detail: String,
    },
    /// Compile Markdown or text into a styled pure-Rust multi-page PDF (`krilla`)
    CreatePdf {
        /// Output PDF path
        output: PathBuf,
        /// Optional Markdown source file
        #[arg(long)]
        from_md: Option<PathBuf>,
        /// Optional inline Markdown/text body
        #[arg(long)]
        text: Option<String>,
        /// Document title
        #[arg(long)]
        title: Option<String>,
        /// Document subtitle
        #[arg(long)]
        subtitle: Option<String>,
        /// Document author
        #[arg(long)]
        author: Option<String>,
        /// Running header on pages 2+
        #[arg(long)]
        header: Option<String>,
        /// Custom running footer template supporting `{{page}}` and `{{total}}`
        #[arg(long)]
        footer: Option<String>,
        /// 60/30/10 theme (`vermilion_print` | `obsidian_vermilion` | `executive_slate` | `minimal_mono`)
        #[arg(long, default_value = "vermilion_print")]
        theme: String,
        /// Page size (`letter` | `a4` | `a3` | `legal` | `a5` | `letter_landscape` | `a4_landscape` | `a3_landscape` | `slide_16_9` | `slide_4_3`)
        #[arg(long, default_value = "letter")]
        page_size: String,
        /// Optional orientation override (`portrait` | `landscape`)
        #[arg(long)]
        orientation: Option<String>,
        /// Generate a 2-pass clickable Table of Contents with exact page numbers
        #[arg(long)]
        toc: bool,
        /// Render a dedicated full-page typographic cover page
        #[arg(long)]
        cover_page: bool,
        /// Optional JSON object string of template variables (`{{var}}`, `{{#if}}`, `{{#each}}`)
        #[arg(long)]
        vars_json: Option<String>,
        /// Optional diagonal translucent watermark text
        #[arg(long)]
        watermark: Option<String>,
        /// Optional PDF archival/accessibility profile (`standard` | `pdf_a2b` | `pdf_a3b` | `pdf_ua1` | `pdf_a2b_ua1`)
        #[arg(long)]
        conformance: Option<String>,
        /// Optional built-in executive template ID (`invoice`, `resume`, `executive_report`, `proposal`, `contract_nda`, `technical_spec`, `meeting_brief`)
        #[arg(long)]
        template_preset: Option<String>,
        /// Optional JSON object string populating `--template-preset` fields
        #[arg(long)]
        data_json: Option<String>,
        /// Omit `Page N / M` footer
        #[arg(long)]
        no_page_numbers: bool,
    },
    /// Compile Markdown or text into a styled pure-Rust Word `.docx` document
    CreateDocx {
        /// Output DOCX path
        output: PathBuf,
        /// Optional Markdown source file
        #[arg(long)]
        from_md: Option<PathBuf>,
        /// Optional inline Markdown/text body
        #[arg(long)]
        text: Option<String>,
        /// Document title
        #[arg(long)]
        title: Option<String>,
        /// Document subtitle
        #[arg(long)]
        subtitle: Option<String>,
        /// Document author
        #[arg(long)]
        author: Option<String>,
        /// Optional running header text
        #[arg(long)]
        header: Option<String>,
        /// 60/30/10 theme (`vermilion_print` | `obsidian_vermilion` | `executive_slate` | `minimal_mono`)
        #[arg(long, default_value = "vermilion_print")]
        theme: String,
        /// Page size (`letter` | `a4` | `legal` | `a5`)
        #[arg(long, default_value = "letter")]
        page_size: String,
        /// Omit `Page N / M` footer
        #[arg(long)]
        no_page_numbers: bool,
        /// Include a native Word `TOC \o "1-3"` Table of Contents field
        #[arg(long)]
        toc: bool,
        /// Optional JSON object string of template variables (`{{var}}`, `{{#if}}`, `{{#each}}`)
        #[arg(long)]
        vars_json: Option<String>,
        /// Optional built-in executive template ID (`invoice`, `resume`, `executive_report`, `proposal`, `contract_nda`, `technical_spec`, `meeting_brief`)
        #[arg(long)]
        template_preset: Option<String>,
        /// Optional JSON object string populating `--template-preset` fields
        #[arg(long)]
        data_json: Option<String>,
    },
    /// Surgically edit a `.docx` via path selector (`p[N]` / `table[T].r[R].c[C]`) or cross-run find/replace
    EditDocx {
        /// Source DOCX path
        input: PathBuf,
        /// Output DOCX path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Path selector (`p[N]` or `table[T].r[R].c[C]`)
        #[arg(long)]
        selector: Option<String>,
        /// New text when using `--selector`
        #[arg(long)]
        text: Option<String>,
        /// Literal text to find across coalesced XML runs
        #[arg(long)]
        find: Option<String>,
        /// Replacement text for `--find`
        #[arg(long)]
        replace: Option<String>,
        /// Append a new paragraph to the end of the document
        #[arg(long)]
        append: Option<String>,
    },
    /// Apply native Word Tracked Changes (`<w:ins>`/`<w:del>`) and optional margin comment to a `.docx`
    Redline {
        /// Source DOCX path
        input: PathBuf,
        /// Output DOCX path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional paragraph selector (`p[N]`)
        #[arg(long)]
        selector: Option<String>,
        /// Literal substring to redline
        #[arg(long)]
        find: Option<String>,
        /// Replacement text
        #[arg(long)]
        replace: String,
        /// Revision author name
        #[arg(long, default_value = "Zenko")]
        author: String,
        /// Optional margin comment attached to the revision
        #[arg(long)]
        comment: Option<String>,
    },
    /// List, accept, or reject Word Tracked Changes (`<w:ins>`/`<w:del>`) and resolve margin comments
    ReviewDocx {
        /// Source DOCX path
        input: PathBuf,
        /// Output DOCX path (defaults to overwriting input when mutating)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Review mode (`list` | `accept_all` | `reject_all` | `accept_by_author` | `reject_by_author`)
        #[arg(long, default_value = "list")]
        mode: String,
        /// Optional author filter for `accept_by_author` / `reject_by_author`
        #[arg(long)]
        author: Option<String>,
        /// Remove all margin comments
        #[arg(long)]
        remove_comments: bool,
    },
    /// Bulk CSV/JSON mail merge over a `.docx` template into `merged_pdf`, `zip_docx`, or `zip_pdf`
    MailMerge {
        /// Source DOCX template path
        template: PathBuf,
        /// Output `.pdf` or `.zip` path
        output: PathBuf,
        /// Path to a CSV file containing recipient rows
        #[arg(long)]
        from_csv: Option<PathBuf>,
        /// Inline JSON array of recipient objects
        #[arg(long)]
        records_json: Option<String>,
        /// Output mode (`zip_docx` | `zip_pdf` | `merged_pdf`)
        #[arg(long, default_value = "zip_docx")]
        mode: String,
        /// Optional field used to name generated files
        #[arg(long)]
        filename_field: Option<String>,
    },
    /// Render a `.docx` or `.pptx` template losslessly using a JSON variables payload
    FillTemplate {
        /// Source DOCX or PPTX template path
        input: PathBuf,
        /// Output rendered DOCX or PPTX path
        output: PathBuf,
        /// JSON object string of variables (e.g. `'{"client":{"name":"Acme"}}'`)
        #[arg(long)]
        vars_json: String,
    },
    /// Create a styled pure-Rust Excel `.xlsx` workbook from CSV or JSON sheet specs
    CreateXlsx {
        /// Output XLSX path
        output: PathBuf,
        /// Optional CSV file to import as a styled worksheet
        #[arg(long)]
        from_csv: Option<PathBuf>,
        /// Optional JSON array of sheet specs (`[{name, headers, rows, column_formats, ...}]`)
        #[arg(long)]
        sheets_json: Option<String>,
        /// Optional workbook title
        #[arg(long)]
        title: Option<String>,
        /// Optional workbook author
        #[arg(long)]
        author: Option<String>,
        /// Optional worksheet name when importing `--from-csv`
        #[arg(long, default_value = "Data")]
        sheet_name: String,
        /// 60/30/10 theme (`vermilion_print` | `obsidian_vermilion` | `executive_slate` | `minimal_mono`)
        #[arg(long, default_value = "vermilion_print")]
        theme: String,
    },
    /// Surgically edit an `.xlsx` workbook (recalculating formulas while preserving charts/styles byte-for-byte)
    EditXlsx {
        /// Source XLSX path
        input: PathBuf,
        /// Output XLSX path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Repeatable cell assignment `Sheet1!B2=2500` or `B4==SUM(B2:B3)`
        #[arg(long = "set")]
        set_cells: Vec<String>,
        /// Optional JSON array of cell patch objects `[{"cell":"Sheet1!B2","value":2500}]`
        #[arg(long)]
        updates_json: Option<String>,
        /// Optional JSON map of sheet name -> rows to append
        #[arg(long)]
        append_json: Option<String>,
        /// Optional new worksheet name(s) to add
        #[arg(long = "add-sheet")]
        add_sheets: Vec<String>,
    },
    /// Evaluate all formulas in an `.xlsx` workbook and audit for errors (`#DIV/0!`, `#REF!`, `#NAME?`) or circular cycles
    FormulaCheck {
        /// Source XLSX path
        input: PathBuf,
    },
    /// Create a styled pure-Rust PowerPoint `.pptx` deck with deterministic TrueType font-metric overflow solving
    CreatePptx {
        /// Output PPTX path
        output: PathBuf,
        /// Optional Markdown source file (slides split on `---` or `#`/`##` headings)
        #[arg(long)]
        from_md: Option<PathBuf>,
        /// Optional JSON array of slide specs
        #[arg(long)]
        slides_json: Option<String>,
        /// Optional presentation title
        #[arg(long)]
        title: Option<String>,
        /// Optional author name
        #[arg(long)]
        author: Option<String>,
        /// Slide aspect ratio (`16:9` | `4:3`)
        #[arg(long, default_value = "16:9")]
        aspect: String,
        /// 60/30/10 theme (`vermilion_print` | `obsidian_vermilion` | `executive_slate` | `minimal_mono`)
        #[arg(long, default_value = "obsidian_vermilion")]
        theme: String,
        /// Omit slide `N / M` footer
        #[arg(long)]
        no_slide_numbers: bool,
        /// Optional default slide transition (`fade` | `push` | `wipe` | `morph` | `cut` | `split`)
        #[arg(long)]
        transition: Option<String>,
        /// Optional default entrance animation (`appear` | `fade` | `fly_in` | `wipe`)
        #[arg(long)]
        animation: Option<String>,
        /// Optional JSON object string of template variables (`{{var}}`, `{{#if}}`, `{{#each}}`)
        #[arg(long)]
        vars_json: Option<String>,
        /// Optional corporate `.pptx` template path whose SlideMaster/Layouts/Theme are cloned intact
        #[arg(long)]
        template: Option<PathBuf>,
        /// Optional built-in executive deck template ID (`pitch_deck`, `quarterly_review`, `architecture_deck`, `project_roadmap`, `sales_deck`)
        #[arg(long)]
        template_preset: Option<String>,
        /// Optional JSON object string populating `--template-preset` fields
        #[arg(long)]
        data_json: Option<String>,
    },
    /// Surgically edit a `.pptx` deck while preserving SlideMasters, Themes, Charts, and Media byte-for-byte
    EditPptx {
        /// Source PPTX path
        input: PathBuf,
        /// Output PPTX path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional selector (`slide[0].title`, `slide[1].body`, `slide[2].shape[3]`, `slide[0].notes`)
        #[arg(long)]
        selector: Option<String>,
        /// Replacement text for `--selector`
        #[arg(long)]
        text: Option<String>,
        /// Literal text to find across coalesced runs
        #[arg(long)]
        find: Option<String>,
        /// Replacement text for `--find`
        #[arg(long)]
        replace: Option<String>,
        /// Optional 0-based slide index restricting `--find`/`--replace`
        #[arg(long)]
        slide_index: Option<usize>,
        /// Optional JSON map of slide index -> speaker notes text
        #[arg(long)]
        notes_json: Option<String>,
        /// Optional JSON array of new slides to append
        #[arg(long)]
        add_slides_json: Option<String>,
    },
    /// Losslessly reorder, duplicate, and/or delete slides in a `.pptx` deck preserving SlideMasters & media
    OrganizePptx {
        /// Source PPTX path
        input: PathBuf,
        /// Output PPTX path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Comma-separated 1-based slide order (e.g. `4,1,2`)
        #[arg(long)]
        order: Option<String>,
        /// Comma-separated 1-based slide indices to duplicate (e.g. `2`)
        #[arg(long)]
        duplicate: Option<String>,
        /// Comma-separated 1-based slide indices to delete (e.g. `3`)
        #[arg(long)]
        delete: Option<String>,
    },
    /// Convert documents purely in Rust (`docx/xlsx/pptx/csv/md/pdf`)
    Convert {
        /// Source file path
        input: PathBuf,
        /// Output file path (target format inferred from extension)
        output: PathBuf,
        /// Optional theme for PDF/DOCX/XLSX targets
        #[arg(long, default_value = "vermilion_print")]
        theme: String,
        /// Optional page size for PDF/DOCX targets
        #[arg(long, default_value = "letter")]
        page_size: String,
        /// Optional worksheet name for `xlsx->csv` or `csv->xlsx`
        #[arg(long)]
        sheet_name: Option<String>,
        /// Optional PPTX->PDF export layout (`slides` | `notes_pages` | `handouts_2` | `handouts_3` | `handouts_4` | `handouts_6`)
        #[arg(long, default_value = "slides")]
        export_mode: String,
    },
    /// Merge multiple PDF files into one PDF
    Merge {
        /// Output merged PDF path
        output: PathBuf,
        /// Two or more input PDF paths
        inputs: Vec<PathBuf>,
    },
    /// Extract a 1-based page range (e.g. `1-3,5`) into a new PDF
    Split {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path
        output: PathBuf,
        /// Page range specification (e.g. `1-3,5`)
        #[arg(long)]
        pages: String,
    },
    /// Reorder, delete, and/or rotate (`0|90|180|270`) pages in a PDF purely in Rust
    OrganizePdf {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Comma-separated 1-based page order (e.g. `3,1,2`)
        #[arg(long)]
        order: Option<String>,
        /// Comma-separated `page:deg` rotations (e.g. `1:90,3:180`)
        #[arg(long)]
        rotate: Option<String>,
        /// Comma-separated 1-based page numbers to delete (e.g. `2,5`)
        #[arg(long)]
        delete: Option<String>,
    },
    /// Flate-compress PDF streams, prune unused objects & report exact byte/percentage savings
    CompressPdf {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Also strip `/Info` and XMP `/Metadata`
        #[arg(long)]
        strip_metadata: bool,
    },
    /// Destructively scrub literal terms/PII out of PDF content streams & metadata
    RedactPdf {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Repeatable literal term to scrub (`--term "123-45-6789" --term "Secret"`)
        #[arg(long = "term", required = true)]
        terms: Vec<String>,
        /// Replacement mask string (default `[REDACTED]`)
        #[arg(long, default_value = "[REDACTED]")]
        replacement: String,
        /// Require exact case match (default is case-insensitive)
        #[arg(long)]
        case_sensitive: bool,
    },
    /// Package ordered PNG/JPEG/GIF/WebP images into a clean multi-page PDF
    ImagesToPdf {
        /// Output PDF path
        output: PathBuf,
        /// Page size preset (`letter` | `a4` | `a3` | `a4_landscape` ...)
        #[arg(long, default_value = "a4")]
        page_size: String,
        /// Use original image dimensions instead of fitting to page margins
        #[arg(long)]
        original_size: bool,
        /// Ordered input image file paths
        inputs: Vec<PathBuf>,
    },
    /// Stamp Bates numbering (`EXH-0001`), headers, footers, or `Page N / M` onto an existing PDF
    StampPdf {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional header text (`{{page}}`, `{{total}}`, `{{bates}}`)
        #[arg(long)]
        header: Option<String>,
        /// Optional footer text (`{{page}}`, `{{total}}`, `{{bates}}`)
        #[arg(long)]
        footer: Option<String>,
        /// Optional Bates numbering prefix (e.g. `EXH-`)
        #[arg(long)]
        bates_prefix: Option<String>,
        /// Starting Bates sequence number
        #[arg(long, default_value_t = 1)]
        bates_start: u32,
        /// Zero-padded Bates digits width
        #[arg(long, default_value_t = 4)]
        bates_digits: usize,
        /// Add `Page N / M` stamp
        #[arg(long)]
        page_numbers: bool,
        /// Optional 1-based page range filter
        #[arg(long)]
        pages: Option<String>,
    },
    /// Strip sensitive PDF metadata (`/Info`, XMP `/Metadata`) & active script hooks (`/JavaScript`, `/OpenAction`)
    SanitizePdf {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Search text in a PDF and return exact page & coordinate bounding boxes
    SearchPdf {
        /// Source PDF path
        input: PathBuf,
        /// Literal text query to locate
        query: String,
        /// Require exact case match
        #[arg(long)]
        case_sensitive: bool,
    },
    /// List or add PDF review annotations (highlights, underlines, strikeouts, sticky notes, freetext)
    AnnotatePdf {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path when adding annotations (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional JSON array of annotation specs (lists existing annotations when omitted)
        #[arg(long)]
        annotations_json: Option<String>,
    },
    /// Encrypt a PDF with PDF 2.0 AES-256 passwords & permissions
    ProtectPdf {
        /// Source PDF path
        input: PathBuf,
        /// Output encrypted PDF path
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// User password required to open the PDF
        #[arg(long, default_value = "")]
        user_password: String,
        /// Owner password for full permissions
        #[arg(long, default_value = "")]
        owner_password: String,
        /// Disallow printing
        #[arg(long)]
        no_print: bool,
        /// Disallow text copying
        #[arg(long)]
        no_copy: bool,
    },
    /// Decrypt a password-protected PDF back to an unencrypted PDF
    UnlockPdf {
        /// Encrypted PDF path
        input: PathBuf,
        /// Output decrypted PDF path
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Decryption password
        #[arg(long)]
        password: String,
    },
    /// Author interactive AcroForm fields (`text`, `checkbox`, `dropdown`) onto any PDF
    AddFormFields {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// JSON array of AcroForm field specs
        #[arg(long)]
        fields_json: String,
    },
    /// List or replace PDF `/Outlines` bookmarks
    Bookmarks {
        /// Source PDF path
        input: PathBuf,
        /// Optional JSON array of bookmark entries `[{"title":"Intro","page":1}]` (lists when omitted)
        #[arg(long)]
        set_json: Option<String>,
        /// Output PDF path when setting bookmarks
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Set logical ISO 32000 `/PageLabels` numbering ranges (`roman_lower`, `decimal`, prefixes)
    PageLabels {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// JSON array of page label ranges
        #[arg(long)]
        labels_json: String,
    },
    /// Read a targeted Excel A1 range (e.g. `Sales!A1:F25`) with formatted display values & formulas
    ReadRange {
        /// Source `.xlsx` workbook path
        input: PathBuf,
        /// Excel A1 range selector (`Sales!A1:F25` or `A1:D10`)
        range: String,
    },
    /// Deterministically filter, sort, and deduplicate an Excel `.xlsx` worksheet
    TransformXlsx {
        /// Source `.xlsx` workbook path
        input: PathBuf,
        /// Output `.xlsx` path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Source worksheet name (defaults to first sheet)
        #[arg(long)]
        sheet: Option<String>,
        /// Optional target worksheet name (updates in-place when omitted)
        #[arg(long)]
        target_sheet: Option<String>,
        /// Optional JSON array of filters `[{"column":"Revenue","op":"gte","value":1000}]`
        #[arg(long)]
        filters_json: Option<String>,
        /// Optional JSON array of sorts `[{"column":"Revenue","descending":true}]`
        #[arg(long)]
        sort_json: Option<String>,
        /// Comma-separated column names/letters to deduplicate by
        #[arg(long)]
        dedup_cols: Option<String>,
        /// Deduplicate across all columns
        #[arg(long)]
        dedup_all: bool,
        /// Optional max rows to retain
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Generate a GroupBy Pivot / Cross-Tab worksheet with live `=SUMIFS`/`=COUNTIFS` formulas
    PivotXlsx {
        /// Source `.xlsx` workbook path
        input: PathBuf,
        /// Output `.xlsx` path (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Source worksheet name (defaults to first sheet)
        #[arg(long)]
        sheet: Option<String>,
        /// Target pivot worksheet name (default `Pivot`)
        #[arg(long, default_value = "Pivot")]
        target_sheet: String,
        /// Row grouping column name or letter
        #[arg(long)]
        row_field: String,
        /// Optional column cross-tab field name or letter
        #[arg(long)]
        col_field: Option<String>,
        /// Value column name or letter to aggregate
        #[arg(long)]
        value_field: String,
        /// Aggregation (`sum` | `avg` | `count` | `min` | `max`)
        #[arg(long, default_value = "sum")]
        agg: String,
        /// Write static computed values instead of live Excel formulas
        #[arg(long)]
        static_values: bool,
    },
    /// Stamp a diagonal translucent text watermark onto a PDF
    Watermark {
        /// Source PDF path
        input: PathBuf,
        /// Output PDF path
        output: PathBuf,
        /// Watermark text (e.g. `CONFIDENTIAL`)
        #[arg(long)]
        text: String,
        /// Optional page range (defaults to all pages)
        #[arg(long)]
        pages: Option<String>,
    },
    /// List or fill AcroForm fields in a PDF
    Forms {
        /// Source PDF path
        input: PathBuf,
        /// Optional JSON object of field names -> values to fill
        #[arg(long)]
        fill_json: Option<String>,
        /// Output path when filling (defaults to overwriting input)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Rasterize PDF, DOCX, XLSX, or PPTX page(s)/slide(s) to PNG using pure-Rust CPU `hayro` (zero Poppler/LibreOffice)
    Preview {
        /// Source PDF, DOCX, XLSX, or PPTX path
        input: PathBuf,
        /// Optional 1-based page/slide range (default `1`)
        #[arg(long)]
        pages: Option<String>,
        /// Render DPI (`72..300`, default `144`)
        #[arg(long, default_value_t = 144.0)]
        dpi: f32,
        /// Output directory for PNG files
        #[arg(short, long, default_value = ".")]
        out_dir: PathBuf,
    },
    /// Validate PDF (optional PDF/A), DOCX OOXML, XLSX formulas, or PPTX structure & font-metric overflow/overlap via closed-loop QA gate
    Verify {
        /// Source PDF, DOCX, XLSX, or PPTX path
        input: PathBuf,
        /// Enforce strict PDF/A checks for PDFs
        #[arg(long)]
        pdf_a: bool,
        /// Also run Page-1 pure-Rust PNG render smoke check
        #[arg(long)]
        render_smoke: bool,
    },
    /// Zip-bomb-safe recursive archive digester inspecting PDF, DOCX, XLSX, PPTX, CSV & text inside nested `.zip` bundles
    DigestArchive {
        /// Path to `.zip` archive
        input: PathBuf,
        /// Max nested archive depth (`1..=3`, default `3`)
        #[arg(long, default_value_t = 3)]
        max_depth: usize,
    },
    /// Convert any supported file (PDF, DOCX, XLSX, PPTX, CSV, ZIP, EPUB, IPYNB, HTML, RSS/Atom, EML, image EXIF) into clean bounded Markdown or grounded RAG chunks
    ToMarkdown {
        /// Source file path
        input: PathBuf,
        /// Optional output `.md` or `.json` path (prints to stdout when omitted)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Output mode (`markdown` | `chunks` | `json`)
        #[arg(long, default_value = "markdown")]
        output_mode: String,
        /// Keep repeating PDF headers, footers & page numbers instead of stripping them
        #[arg(long)]
        no_strip_artifacts: bool,
        /// Target max characters per semantic RAG chunk (`chunks` / `json` modes)
        #[arg(long)]
        chunk_max_chars: Option<usize>,
        /// Starting character offset for bounded chunked reading
        #[arg(long, default_value_t = 0)]
        offset_chars: usize,
        /// Optional max characters to return
        #[arg(long)]
        max_chars: Option<usize>,
    },
    /// Export a `.docx`, `.xlsx`, or `.pptx` into a portable replayable JSON blueprint + addressable node selector map
    Dump {
        /// Source DOCX, XLSX, or PPTX path
        input: PathBuf,
        /// Optional output JSON file path (prints to stdout when omitted)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Run an atomic multi-operation transaction against a `.docx`, `.xlsx`, or `.pptx` with OPC schema verification & rollback
    Batch {
        /// Source DOCX, XLSX, or PPTX path
        input: PathBuf,
        /// Output path (defaults to overwriting input when committed)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Inline JSON array of batch operations
        #[arg(long)]
        ops_json: Option<String>,
        /// Path to a JSON file containing the batch operations array
        #[arg(long)]
        ops_file: Option<PathBuf>,
        /// Rollback mode (`atomic` | `best_effort` | `stop_on_error`)
        #[arg(long, default_value = "atomic")]
        mode: String,
        /// Skip ECMA-376 OPC/OOXML schema verification before commit
        #[arg(long)]
        no_verify_schema: bool,
    },
    /// Compute structured paragraph & inline word diff between two documents
    Diff {
        /// First file
        file_a: PathBuf,
        /// Second file
        file_b: PathBuf,
    },
    /// Visually compare two PDF/DOCX/XLSX/PPTX files pixel-by-pixel and write a Vermilion diff heatmap PNG
    VisualDiff {
        /// First document (PDF, DOCX, XLSX, or PPTX)
        file_a: PathBuf,
        /// Second document (PDF, DOCX, XLSX, or PPTX)
        file_b: PathBuf,
        /// Optional 1-based page range (default `1..=min(pages, 16)`)
        #[arg(long)]
        pages: Option<String>,
        /// Rasterization DPI (`72..300`, default `110`)
        #[arg(long, default_value_t = 110.0)]
        dpi: f32,
        /// Per-channel RGBA delta threshold (`0..255`, default `8`)
        #[arg(long, default_value_t = 8)]
        threshold: u8,
        /// Optional output PNG path for Page-1 heatmap overlay
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Stream rows from large `.xlsx` spreadsheets in constant O(1) memory without full-DOM parsing
    StreamXlsx {
        /// Source `.xlsx` workbook path
        input: PathBuf,
        /// Optional worksheet name (defaults to first sheet)
        #[arg(long)]
        sheet: Option<String>,
        /// 0-based matching row offset (default `0`)
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Maximum rows to return (`1..=2000`, default `100`)
        #[arg(long, default_value_t = 100)]
        max_rows: usize,
        /// Optional case-insensitive substring filter applied while streaming
        #[arg(long)]
        filter: Option<String>,
        /// Scan to EOF after collecting rows to report exact total row count
        #[arg(long)]
        count_all: bool,
    },
    /// Run Zenko ZCraft as a pure-Rust outbound MCP stdio server (for Claude Desktop, Cursor, VS Code)
    Mcp {
        /// Workspace root directory jailed for MCP tool calls (defaults to current working directory)
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Optional Zenko hub directory override (defaults to configured `~/.zenko/hub`)
        #[arg(long)]
        hub_dir: Option<PathBuf>,
    },
    /// Run built-in deterministic full-suite ZCraft PDF, DOCX, XLSX, PPTX, Archive & QA latency benchmark
    Bench,
}
