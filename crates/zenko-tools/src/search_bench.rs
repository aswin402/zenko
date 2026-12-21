//! Deterministic benchmark harness for Zenko's `tool_search` retrieval engine.
//!
//! Evaluates 120 realistic tools (Zenko's real deferred catalog + 90 enterprise MCP tools
//! with sibling pairs) across 6 challenging query suites:
//! 1. Direct known-tool queries
//! 2. Path-literal & ticket/version trap queries
//! 3. Zero-overlap human paraphrases
//! 4. Multi-clause compound queries
//! 5. Distinguishing-negation & false-positive trap queries
//! 6. Org-jargon / slang queries (pre- and post-online adaptation)
//!
//! Run with:
//! `CARGO_BUILD_JOBS=2 cargo test --package zenko-tools search_bench -- --nocapture`

#[cfg(test)]
mod tests {
    use crate::{
        HybridSearchOverrides, JargonAligner, JargonOutcomeTrust, ToolHealthTracker, ToolRegistry,
        ToolTransitionGraph,
    };
    use async_trait::async_trait;
    use serde_json::{Value, json};
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::time::Instant;
    use tokio_util::sync::CancellationToken;
    use zenko_core::{
        Result, RiskLevel, Tool, ToolAvailabilityContext, ToolContext, ToolExposure, ToolOutput,
        ToolSet, ToolSpec,
    };

    struct BenchTool {
        name: &'static str,
        desc: &'static str,
        set: ToolSet,
        props: &'static [&'static str],
    }

    #[async_trait]
    impl Tool for BenchTool {
        fn toolset(&self) -> ToolSet {
            self.set
        }

        fn exposure(&self) -> ToolExposure {
            ToolExposure::Deferred
        }

        fn spec(&self) -> ToolSpec {
            let mut map = serde_json::Map::new();
            for p in self.props {
                map.insert((*p).to_string(), json!({ "type": "string" }));
            }
            ToolSpec {
                name: self.name.to_string(),
                description: self.desc.to_string(),
                parameters: json!({
                    "type": "object",
                    "properties": map,
                }),
                risk: RiskLevel::Safe,
            }
        }

        async fn execute(
            &self,
            _ctx: &ToolContext,
            _args: Value,
            _cancel: CancellationToken,
        ) -> Result<ToolOutput> {
            Ok(ToolOutput::ok("ok"))
        }
    }

    struct BenchCase {
        suite: &'static str,
        query: &'static str,
        expected: &'static [&'static str],
        traps: &'static [&'static str],
    }

    fn build_120_tool_registry() -> ToolRegistry {
        let reg = ToolRegistry::empty();
        let catalog: &[(&'static str, &'static str, ToolSet, &'static [&'static str])] = &[
            // --- 30 Real Zenko Deferred Tools ---
            ("git_tool", "Structured git status, diff, log, branch, commit, and blame", ToolSet::Git, &["action", "path", "ref"]),
            ("lsp_tool", "Language Server Protocol hover, goto definition, references, symbols, rename, and diagnostics", ToolSet::CodeIntel, &["action", "path", "line", "character"]),
            ("code_refactor", "AST-aware symbol rename, extract function, and multi-file structural refactoring", ToolSet::CodeIntel, &["action", "path", "symbol"]),
            ("arch_map", "Multi-language architecture diagram compiler and module dependency graph for Rust, TypeScript, Python, Go", ToolSet::CodeIntel, &["path", "format"]),
            ("knowledge_graph", "Inspect entity relationships, call graphs, and semantic links across the repository", ToolSet::CodeIntel, &["query", "node"]),
            ("project_brain", "Read or update durable repository architecture notes, design decisions, and context briefs", ToolSet::Memory, &["action", "topic", "content"]),
            ("zbrowser", "Headless browser automation: navigate URLs, click elements, fill forms, capture screenshots, inspect DOM", ToolSet::Web, &["action", "url", "selector"]),
            ("research_vault", "Store, query, and synthesize cited research papers, findings, and reference notes", ToolSet::Memory, &["action", "query", "title"]),
            ("web_fetch", "Fetch HTTP and HTTPS web pages safely and convert HTML to clean markdown text", ToolSet::Web, &["url", "format"]),
            ("cron_tool", "Schedule recurring cron jobs, timed reminders, and periodic background automation", ToolSet::Automation, &["action", "schedule", "prompt"]),
            ("memory_tool", "Save, search, update, and recall long-term user and project memory entries", ToolSet::Memory, &["action", "query", "content"]),
            ("session_search", "Search past chat session transcripts, previous conversations, and historical turn events", ToolSet::Memory, &["query", "limit"]),
            ("spawn_agent", "Spawn a parallel specialist subagent worker with optional isolated git worktree branch", ToolSet::Orchestration, &["role", "goal", "workspace_mode"]),
            ("agent_worktree", "List, inspect, merge, or remove isolated git worktree branches for subagents", ToolSet::Orchestration, &["action", "branch"]),
            ("agent_mail", "Send and read asynchronous mailbox messages between parent and child subagents", ToolSet::Orchestration, &["action", "to", "body"]),
            ("script_block", "Save, list, and run reusable shell script blocks stored in hub", ToolSet::Execution, &["action", "name", "script"]),
            ("workflow_tool", "Execute declarative multi-stage DAG agent workflows with gates and approvals", ToolSet::Orchestration, &["action", "workflow_id"]),
            ("goal_loop", "Create, inspect, pause, or resume autonomous long-running goal loops", ToolSet::Automation, &["action", "goal"]),
            ("job_status", "Inspect running or finished background shell jobs and tail their stdout logs", ToolSet::Execution, &["job_id"]),
            ("job_input", "Send stdin text to a running interactive background job", ToolSet::Execution, &["job_id", "input"]),
            ("job_kill", "Terminate a running background shell job by job id", ToolSet::Execution, &["job_id"]),
            ("skill_manage", "Create, update, enable, disable, or delete reusable agent skill packages", ToolSet::Memory, &["action", "slug"]),
            ("skill_eval", "Evaluate skill telemetry, friction rates, and patch proposals", ToolSet::Memory, &["action", "slug"]),
            ("token_economy", "Inspect token usage ledger, cache hit rates, and context budget savings", ToolSet::Memory, &["action"]),
            ("code_minimalism", "Analyze verbosity and toggle minimal code generation constraints", ToolSet::CodeIntel, &["action", "mode"]),
            ("zpowers", "Activate structured specification, planning, and verification workflows", ToolSet::Orchestration, &["action", "phase"]),
            ("host_inspect", "Inspect installed desktop applications, host OS capabilities, and local CLI binaries", ToolSet::Execution, &["query"]),
            ("host_exec", "Invoke an authorized local desktop application or host companion CLI", ToolSet::Execution, &["app", "args"]),
            ("doc_extract", "Extract structured text, tables, and metadata from PDF, DOCX, PPTX, and XLSX documents", ToolSet::CoreFs, &["path", "pages"]),
            ("mcp_resource", "List and read static resources exposed by connected MCP servers", ToolSet::Mcp, &["server", "uri"]),

            // --- 90 Realistic Enterprise MCP Tools (with sibling pairs & traps) ---
            ("mcp__github__list_prs", "List open or closed GitHub pull requests with status checks and reviewers", ToolSet::Mcp, &["repo", "state"]),
            ("mcp__github__merge_pr", "Merge an approved GitHub pull request into the target branch", ToolSet::Mcp, &["repo", "pr_number", "method"]),
            ("mcp__github__create_issue", "Open a new GitHub issue with title, body, labels, and assignees", ToolSet::Mcp, &["repo", "title", "body"]),
            ("mcp__github__close_issue", "Close an existing GitHub issue with an optional resolution comment", ToolSet::Mcp, &["repo", "issue_number"]),
            ("mcp__github__create_branch", "Create a new GitHub branch from main or another base ref", ToolSet::Mcp, &["repo", "branch", "base"]),
            ("mcp__github__merge_main", "Merge a feature branch directly into the main release branch on GitHub", ToolSet::Mcp, &["repo", "head"]),
            ("mcp__github__create_release", "Publish a new versioned GitHub release tag and changelog assets", ToolSet::Mcp, &["repo", "tag", "notes"]),
            ("mcp__github__get_workflow_runs", "Inspect GitHub Actions CI workflow runs and job status", ToolSet::Mcp, &["repo", "workflow"]),
            ("mcp__github__rerun_workflow", "Trigger a rerun of failed GitHub Actions CI jobs", ToolSet::Mcp, &["repo", "run_id"]),
            ("mcp__github__list_branches", "List all remote branches in a GitHub repository", ToolSet::Mcp, &["repo"]),

            ("mcp__gitlab__list_mrs", "List GitLab merge requests and pipeline statuses", ToolSet::Mcp, &["project_id", "state"]),
            ("mcp__gitlab__merge_mr", "Accept and merge a GitLab merge request", ToolSet::Mcp, &["project_id", "mr_iid"]),
            ("mcp__gitlab__trigger_pipeline", "Start a new GitLab CI/CD pipeline on a branch or tag", ToolSet::Mcp, &["project_id", "ref"]),
            ("mcp__gitlab__get_job_trace", "Fetch raw console trace output from a GitLab CI job", ToolSet::Mcp, &["project_id", "job_id"]),

            ("mcp__linear__create_issue", "Create a new Linear project issue ticket with priority and team", ToolSet::Mcp, &["team", "title", "description", "priority"]),
            ("mcp__linear__list_issues", "Query and filter Linear issue tickets by assignee, state, or cycle", ToolSet::Mcp, &["team", "state"]),
            ("mcp__linear__update_issue", "Modify status, assignee, or labels on an existing Linear ticket", ToolSet::Mcp, &["issue_id", "state"]),
            ("mcp__linear__archive_issue", "Archive or cancel an obsolete Linear ticket", ToolSet::Mcp, &["issue_id"]),

            ("mcp__jira__create_ticket", "Create a new Jira story, bug, or task in a project board", ToolSet::Mcp, &["project", "summary", "issue_type"]),
            ("mcp__jira__search_jql", "Search Jira tickets using JQL filter expressions", ToolSet::Mcp, &["jql"]),
            ("mcp__jira__transition_ticket", "Move a Jira ticket across workflow statuses like In Progress or Done", ToolSet::Mcp, &["key", "transition"]),
            ("mcp__jira__add_comment", "Post a comment reply onto an existing Jira issue", ToolSet::Mcp, &["key", "body"]),

            ("mcp__slack__send_message", "Post a chat message or alert notification to a Slack channel or user DM", ToolSet::Mcp, &["channel", "text"]),
            ("mcp__slack__list_channels", "List public and private Slack workspace channels and their IDs", ToolSet::Mcp, &["types"]),
            ("mcp__slack__read_thread", "Read replies inside a Slack message thread by channel and timestamp", ToolSet::Mcp, &["channel", "thread_ts"]),
            ("mcp__slack__delete_message", "Delete a previously sent Slack message from a channel", ToolSet::Mcp, &["channel", "ts"]),
            ("mcp__slack__add_reaction", "Add an emoji reaction to a Slack message", ToolSet::Mcp, &["channel", "ts", "emoji"]),

            ("mcp__pagerduty__trigger_incident", "Page the on-call engineer by triggering a high-urgency PagerDuty production outage incident", ToolSet::Mcp, &["service", "title", "urgency"]),
            ("mcp__pagerduty__ack_incident", "Acknowledge an active PagerDuty alert incident", ToolSet::Mcp, &["incident_id"]),
            ("mcp__pagerduty__resolve_incident", "Mark an active PagerDuty incident as resolved", ToolSet::Mcp, &["incident_id", "resolution"]),
            ("mcp__pagerduty__list_oncall", "Show who is currently on-call in PagerDuty escalation schedules", ToolSet::Mcp, &["schedule_id"]),

            ("mcp__k8s__get_pods", "List and inspect Kubernetes pods, readiness status, and restarts in a namespace", ToolSet::Mcp, &["namespace", "selector"]),
            ("mcp__k8s__delete_pod", "Delete and terminate a Kubernetes pod immediately", ToolSet::Mcp, &["namespace", "pod"]),
            ("mcp__k8s__get_pod_logs", "Fetch container stdout and stderr logs from a Kubernetes pod", ToolSet::Mcp, &["namespace", "pod", "tail"]),
            ("mcp__k8s__rollout_restart", "Trigger a rolling restart of a Kubernetes deployment in a cluster", ToolSet::Mcp, &["namespace", "deployment"]),
            ("mcp__k8s__deploy_manifest", "Apply YAML manifests to deploy workloads onto a Kubernetes cluster", ToolSet::Mcp, &["namespace", "manifest"]),
            ("mcp__k8s__scale_deployment", "Scale replica count of a Kubernetes deployment up or down", ToolSet::Mcp, &["namespace", "deployment", "replicas"]),
            ("mcp__k8s__describe_node", "Inspect Kubernetes cluster node capacity, taints, and conditions", ToolSet::Mcp, &["node"]),

            ("mcp__docker__list_containers", "List running and stopped Docker containers on the host", ToolSet::Mcp, &["all"]),
            ("mcp__docker__compose_up", "Start multi-container services defined in a docker-compose YAML file", ToolSet::Mcp, &["file", "detach"]),
            ("mcp__docker__build_image", "Build a Docker container image from a Dockerfile", ToolSet::Mcp, &["tag", "context"]),
            ("mcp__docker__prune_system", "Remove unused Docker containers, networks, and dangling images", ToolSet::Mcp, &["force"]),

            ("mcp__pg__query_readonly", "Execute a safe read-only SQL SELECT query to inspect Postgres database table rows", ToolSet::Mcp, &["sql", "database"]),
            ("mcp__pg__drop_table", "Permanently drop a Postgres database table and destroy its data", ToolSet::Mcp, &["table", "database"]),
            ("mcp__pg__run_migration", "Apply DDL schema migration statements against a Postgres database", ToolSet::Mcp, &["sql", "database"]),
            ("mcp__pg__list_tables", "List schemas, tables, and column metadata in a Postgres database", ToolSet::Mcp, &["schema"]),
            ("mcp__pg__explain_query", "Run EXPLAIN ANALYZE on a Postgres SQL statement to diagnose slow plans", ToolSet::Mcp, &["sql"]),

            ("mcp__redis__get_key", "Read a cached string, hash, or JSON value by key from Redis", ToolSet::Mcp, &["key"]),
            ("mcp__redis__set_key", "Write a value with optional TTL expiry into Redis cache", ToolSet::Mcp, &["key", "value", "ttl"]),
            ("mcp__redis__flush_cache", "Flush and evict keys from a Redis cache database", ToolSet::Mcp, &["db", "pattern"]),
            ("mcp__redis__info_stats", "Inspect Redis memory usage, hit ratio, and connected clients", ToolSet::Mcp, &["section"]),

            ("mcp__stripe__charge_card", "Create a new Stripe payment charge against a customer payment method", ToolSet::Mcp, &["customer_id", "amount", "currency"]),
            ("mcp__stripe__refund_payment", "Issue a full or partial Stripe refund returning money to a customer for a charge or order", ToolSet::Mcp, &["charge_id", "amount", "reason"]),
            ("mcp__stripe__list_charges", "List recent Stripe payment charges, billing settlements, and transaction history", ToolSet::Mcp, &["customer_id", "limit"]),
            ("mcp__stripe__get_invoice", "Retrieve a Stripe billing invoice PDF and line items by invoice id", ToolSet::Mcp, &["invoice_id"]),
            ("mcp__stripe__cancel_subscription", "Cancel an active Stripe customer recurring subscription", ToolSet::Mcp, &["subscription_id"]),

            ("mcp__sentry__list_issues", "List unresolved Sentry application exceptions, crash groups, and stacktraces", ToolSet::Mcp, &["project", "query"]),
            ("mcp__sentry__get_event", "Fetch full stacktrace, breadcrumbs, and tags for a Sentry error event", ToolSet::Mcp, &["event_id"]),
            ("mcp__sentry__resolve_issue", "Mark a Sentry exception issue as resolved in a release", ToolSet::Mcp, &["issue_id"]),

            ("mcp__datadog__query_metrics", "Query Datadog timeseries infrastructure and APM latency metrics", ToolSet::Mcp, &["query", "from", "to"]),
            ("mcp__datadog__search_logs", "Search centralized Datadog application logs by service and status", ToolSet::Mcp, &["query", "service"]),
            ("mcp__datadog__mute_monitor", "Silence a noisy Datadog alert monitor for a maintenance window", ToolSet::Mcp, &["monitor_id", "duration"]),

            ("mcp__prometheus__query_promql", "Execute an instant or range PromQL expression against Prometheus", ToolSet::Mcp, &["expr", "step"]),
            ("mcp__prometheus__list_alerts", "List active firing and pending Prometheus alert rules", ToolSet::Mcp, &["state"]),

            ("mcp__aws__s3_list_objects", "List objects and prefixes stored inside an AWS S3 bucket", ToolSet::Mcp, &["bucket", "prefix"]),
            ("mcp__aws__s3_put_object", "Upload a file payload into an AWS S3 bucket", ToolSet::Mcp, &["bucket", "key", "body"]),
            ("mcp__aws__s3_delete_object", "Permanently delete an object from an AWS S3 bucket", ToolSet::Mcp, &["bucket", "key"]),
            ("mcp__aws__ec2_list_instances", "List AWS EC2 compute instances, regions, and health states", ToolSet::Mcp, &["region", "filter"]),
            ("mcp__aws__ec2_terminate", "Terminate an AWS EC2 instance permanently", ToolSet::Mcp, &["instance_id"]),
            ("mcp__aws__iam_list_roles", "Inspect AWS IAM roles and attached permission policies", ToolSet::Mcp, &["prefix"]),
            ("mcp__aws__cloudwatch_logs", "Query AWS CloudWatch log groups and streams", ToolSet::Mcp, &["log_group", "filter"]),

            ("mcp__terraform__plan", "Run terraform plan to preview infrastructure drift and resource changes", ToolSet::Mcp, &["dir", "var_file"]),
            ("mcp__terraform__apply", "Apply planned Terraform infrastructure mutations to cloud state", ToolSet::Mcp, &["dir", "auto_approve"]),
            ("mcp__terraform__state_list", "List tracked resources in Terraform state", ToolSet::Mcp, &["dir"]),

            ("mcp__gmail__search_emails", "Search Gmail inbox threads and messages by sender or subject", ToolSet::Mcp, &["query"]),
            ("mcp__gmail__send_email", "Compose and send an outbound email via Gmail", ToolSet::Mcp, &["to", "subject", "body"]),
            ("mcp__gmail__draft_email", "Save a draft email reply in Gmail without sending", ToolSet::Mcp, &["to", "subject", "body"]),

            ("mcp__calendar__list_events", "List upcoming Google Calendar meetings and free/busy slots", ToolSet::Mcp, &["start", "end"]),
            ("mcp__calendar__create_event", "Schedule a new Google Calendar meeting invite with attendees", ToolSet::Mcp, &["title", "start", "attendees"]),

            ("mcp__notion__search_pages", "Search Notion workspace wiki pages and databases", ToolSet::Mcp, &["query"]),
            ("mcp__notion__create_page", "Create a new Notion documentation page under a parent page", ToolSet::Mcp, &["parent_id", "title", "content"]),
            ("mcp__notion__update_block", "Edit markdown blocks on an existing Notion page", ToolSet::Mcp, &["block_id", "content"]),

            ("mcp__confluence__search_docs", "Search Confluence team wiki articles and runbooks", ToolSet::Mcp, &["cql"]),
            ("mcp__confluence__publish_page", "Publish or update a Confluence wiki page", ToolSet::Mcp, &["space", "title", "body"]),

            ("mcp__figma__get_file", "Inspect Figma design frames, components, and style tokens", ToolSet::Mcp, &["file_key", "node_id"]),
            ("mcp__figma__export_assets", "Export SVG or PNG assets from Figma artboards", ToolSet::Mcp, &["file_key", "format"]),

            ("mcp__cloudflare__purge_cache", "Purge cached CDN edge URLs for a Cloudflare DNS zone", ToolSet::Mcp, &["zone_id", "urls"]),
            ("mcp__cloudflare__list_dns", "List Cloudflare DNS A, CNAME, and TXT records for a zone", ToolSet::Mcp, &["zone_id"]),
            ("mcp__cloudflare__deploy_worker", "Deploy a Cloudflare Worker script to the edge", ToolSet::Mcp, &["script_name", "code"]),

            // Circuit-breaker test pair
            ("mcp__search__alpha_v1", "Enterprise fulltext index search engine alpha v1 for internal documents", ToolSet::Mcp, &["query", "index"]),
        ];

        for &(name, desc, set, props) in catalog {
            reg.register(Arc::new(BenchTool { name, desc, set, props }));
        }
        assert_eq!(catalog.len(), 120, "benchmark catalog should have exactly 120 tools");
        reg
    }

    fn benchmark_cases() -> Vec<BenchCase> {
        vec![
            // Suite 1: Direct Known-Tool Queries (8)
            BenchCase { suite: "1_direct", query: "git diff log", expected: &["git_tool"], traps: &[] },
            BenchCase { suite: "1_direct", query: "schedule recurring cron", expected: &["cron_tool"], traps: &[] },
            BenchCase { suite: "1_direct", query: "architecture diagram", expected: &["arch_map"], traps: &[] },
            BenchCase { suite: "1_direct", query: "kubernetes get pods status", expected: &["mcp__k8s__get_pods"], traps: &["mcp__k8s__delete_pod"] },
            BenchCase { suite: "1_direct", query: "stripe refund payment", expected: &["mcp__stripe__refund_payment"], traps: &[] },
            BenchCase { suite: "1_direct", query: "sentry stacktrace exceptions", expected: &["mcp__sentry__list_issues"], traps: &[] },
            BenchCase { suite: "1_direct", query: "redis flush cache keys", expected: &["mcp__redis__flush_cache"], traps: &[] },
            BenchCase { suite: "1_direct", query: "extract text tables from pdf", expected: &["doc_extract"], traps: &[] },

            // Suite 2: Path-Literal & Ticket/Version Trap Queries (7)
            BenchCase {
                suite: "2_path_traps",
                query: "open src/main.rs and inspect git blame history",
                expected: &["git_tool"],
                traps: &["mcp__github__merge_main", "mcp__github__create_branch"],
            },
            BenchCase {
                suite: "2_path_traps",
                query: "check auth/login.ts diagnostics and hover symbols",
                expected: &["lsp_tool"],
                traps: &[],
            },
            BenchCase {
                suite: "2_path_traps",
                query: "extract tables from reports/v2.4.1/ORD-4821.pdf",
                expected: &["doc_extract"],
                traps: &["mcp__github__create_release", "mcp__stripe__get_invoice"],
            },
            BenchCase {
                suite: "2_path_traps",
                query: "refactor crates/zenko-core/src/release.rs rename symbol",
                expected: &["code_refactor"],
                traps: &["mcp__github__create_release"],
            },
            BenchCase {
                suite: "2_path_traps",
                query: "search memory notes about deploy/staging.yaml",
                expected: &["memory_tool"],
                traps: &["mcp__k8s__deploy_manifest"],
            },
            BenchCase {
                suite: "2_path_traps",
                query: "inspect docker-compose.yml changes in git diff",
                expected: &["git_tool"],
                traps: &["mcp__docker__compose_up"],
            },
            BenchCase {
                suite: "2_path_traps",
                query: "fetch web page docs/v0.1.203/index.html markdown",
                expected: &["web_fetch"],
                traps: &["mcp__github__create_release"],
            },

            // Suite 3: Zero-Overlap Human Paraphrases (10)
            BenchCase {
                suite: "3_paraphrase",
                query: "see who last edited this line of code",
                expected: &["git_tool"],
                traps: &[],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "automate clicking buttons on a dynamic webpage",
                expected: &["zbrowser"],
                traps: &[],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "give buyer their cash back for canceled order",
                expected: &["mcp__stripe__refund_payment"],
                traps: &["mcp__stripe__charge_card"],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "wake up the duty engineer about a live site outage",
                expected: &["mcp__pagerduty__trigger_incident"],
                traps: &["mcp__pagerduty__resolve_incident"],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "look back at earlier chat conversations we had",
                expected: &["session_search"],
                traps: &[],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "pull readable text out of an attached spreadsheet or slide deck",
                expected: &["doc_extract"],
                traps: &[],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "delegate task to a separate background worker copy",
                expected: &["spawn_agent"],
                traps: &[],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "set up a repeating alarm that runs every weekday morning",
                expected: &["cron_tool"],
                traps: &[],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "peek at database records without modifying anything",
                expected: &["mcp__pg__query_readonly"],
                traps: &["mcp__pg__drop_table", "mcp__pg__run_migration"],
            },
            BenchCase {
                suite: "3_paraphrase",
                query: "visualize crate dependencies and service topology",
                expected: &["arch_map"],
                traps: &[],
            },

            // Suite 4: Multi-Clause Compound Queries (6)
            BenchCase {
                suite: "4_compound",
                query: "check kubernetes pod logs and page on-call if crashing",
                expected: &["mcp__k8s__get_pod_logs", "mcp__pagerduty__trigger_incident"],
                traps: &["mcp__k8s__delete_pod"],
            },
            BenchCase {
                suite: "4_compound",
                query: "fetch documentation webpage and save findings into persistent memory",
                expected: &["web_fetch", "memory_tool"],
                traps: &[],
            },
            BenchCase {
                suite: "4_compound",
                query: "inspect git diff and compile architecture diagram",
                expected: &["git_tool", "arch_map"],
                traps: &[],
            },
            BenchCase {
                suite: "4_compound",
                query: "check sentry crash exceptions and open a linear ticket",
                expected: &["mcp__sentry__list_issues", "mcp__linear__create_issue"],
                traps: &["mcp__linear__archive_issue"],
            },
            BenchCase {
                suite: "4_compound",
                query: "query postgres table rows and notify the slack channel",
                expected: &["mcp__pg__query_readonly", "mcp__slack__send_message"],
                traps: &["mcp__pg__drop_table"],
            },
            BenchCase {
                suite: "4_compound",
                query: "extract pdf specification and save into research vault",
                expected: &["doc_extract", "research_vault"],
                traps: &[],
            },

            // Suite 5: Distinguishing-Negation & False-Positive Traps (7)
            BenchCase {
                suite: "5_negation",
                query: "list slack channels without sending or deleting any message",
                expected: &["mcp__slack__list_channels"],
                traps: &["mcp__slack__send_message", "mcp__slack__delete_message"],
            },
            BenchCase {
                suite: "5_negation",
                query: "inspect kubernetes pods read only, do not delete pods",
                expected: &["mcp__k8s__get_pods"],
                traps: &["mcp__k8s__delete_pod"],
            },
            BenchCase {
                suite: "5_negation",
                query: "list github pull requests without merging",
                expected: &["mcp__github__list_prs"],
                traps: &["mcp__github__merge_pr", "mcp__github__merge_main"],
            },
            BenchCase {
                suite: "5_negation",
                query: "query postgres records only, never drop table or run migration",
                expected: &["mcp__pg__query_readonly"],
                traps: &["mcp__pg__drop_table", "mcp__pg__run_migration"],
            },
            BenchCase {
                suite: "5_negation",
                query: "draft an email reply in gmail without sending it",
                expected: &["mcp__gmail__draft_email"],
                traps: &["mcp__gmail__send_email"],
            },
            BenchCase {
                suite: "5_negation",
                query: "idempotency handling in Python",
                expected: &[],
                traps: &["job_input", "arch_map"],
            },
            BenchCase {
                suite: "5_negation",
                query: "Python unittest framework",
                expected: &[],
                traps: &["arch_map", "code_refactor"],
            },

            // Suite 6: Org-Jargon / Zero-Overlap Slang (5)
            BenchCase {
                suite: "6_org_jargon",
                query: "zephyr bounce the prod deployment",
                expected: &["mcp__k8s__rollout_restart"],
                traps: &["mcp__k8s__delete_pod"],
            },
            BenchCase {
                suite: "6_org_jargon",
                query: "file a quokka for checkout bug",
                expected: &["mcp__linear__create_issue"],
                traps: &[],
            },
            BenchCase {
                suite: "6_org_jargon",
                query: "ring the batphone for api 500s",
                expected: &["mcp__pagerduty__trigger_incident"],
                traps: &[],
            },
            BenchCase {
                suite: "6_org_jargon",
                query: "pull the ledgerhawk settlement feed",
                expected: &["mcp__stripe__list_charges"],
                traps: &[],
            },
            BenchCase {
                suite: "6_org_jargon",
                query: "drop a note in campfire about the hotfix",
                expected: &["mcp__slack__send_message"],
                traps: &[],
            },
        ]
    }

    #[test]
    fn search_bench_report() {
        let reg = build_120_tool_registry();
        let cases = benchmark_cases();
        let avail = ToolAvailabilityContext {
            has_mcp_servers: true,
            has_skills: true,
            zpowers_enabled: true,
            web_search_enabled: true,
            browser_enabled: true,
            is_subagent: false,
            read_only: false,
        };

        let suites = [
            "1_direct",
            "2_path_traps",
            "3_paraphrase",
            "4_compound",
            "5_negation",
            "6_org_jargon",
        ];

        println!("\n==================== ZENKO TOOL_SEARCH BENCHMARK (120 TOOLS, TOP-5) ====================");
        println!(
            "{:<14} | {:>5} | {:>8} | {:>8} | {:>8} | {:>8} | {:>9}",
            "Suite", "Cases", "Hit@1%", "Recall@5", "TrapLeak", "FP_Empty", "P50 (us)"
        );
        println!("{}", "-".repeat(88));

        let mut total_expected = 0usize;
        let mut total_recalled = 0usize;
        let mut total_top1_eligible = 0usize;
        let mut total_top1_hits = 0usize;
        let mut total_trap_checks = 0usize;
        let mut total_trap_leaks = 0usize;
        let mut total_empty_checks = 0usize;
        let mut total_empty_fps = 0usize;
        let mut all_latencies_us: Vec<u128> = Vec::new();
        let mut failures: Vec<String> = Vec::new();

        for suite in suites {
            let mut s_cases = 0usize;
            let mut s_exp = 0usize;
            let mut s_rec = 0usize;
            let mut s_top1_el = 0usize;
            let mut s_top1_hit = 0usize;
            let mut s_traps = 0usize;
            let mut s_trap_leaks = 0usize;
            let mut s_empty = 0usize;
            let mut s_empty_fp = 0usize;
            let mut s_lats: Vec<u128> = Vec::new();

            for c in cases.iter().filter(|c| c.suite == suite) {
                s_cases += 1;
                let t0 = Instant::now();
                let hits = reg.search_deferred_bm25_filtered(c.query, 5, &avail, |_| true);
                let dt_us = t0.elapsed().as_micros();
                s_lats.push(dt_us);
                all_latencies_us.push(dt_us);

                let names: Vec<&str> = hits.iter().map(|s| s.name.as_str()).collect();
                if c.expected.is_empty() {
                    s_empty += 1;
                    if !names.is_empty() {
                        s_empty_fp += 1;
                        failures.push(format!("[{}] FP on {:?} -> {:?}", suite, c.query, names));
                    }
                } else {
                    s_top1_el += 1;
                    if names.first().is_some_and(|n| c.expected.contains(n)) {
                        s_top1_hit += 1;
                    }
                    let mut case_missed = Vec::new();
                    for exp in c.expected {
                        s_exp += 1;
                        if names.contains(exp) {
                            s_rec += 1;
                        } else {
                            case_missed.push(*exp);
                        }
                    }
                    if !case_missed.is_empty() {
                        failures.push(format!(
                            "[{}] MISS {:?} on {:?} -> got {:?}",
                            suite, case_missed, c.query, names
                        ));
                    }
                }

                // Trap check: trap tool must not appear in top-5 (for empty expected) or must not
                // appear above/alongside top-2 when explicitly negated/trapped
                if !c.traps.is_empty() {
                    s_traps += 1;
                    let leaked = c.traps.iter().any(|t| names.contains(t));
                    if leaked {
                        s_trap_leaks += 1;
                        failures.push(format!(
                            "[{}] TRAP {:?} leaked on {:?} -> {:?}",
                            suite, c.traps, c.query, names
                        ));
                    }
                }
            }

            s_lats.sort_unstable();
            let p50 = s_lats.get(s_lats.len() / 2).copied().unwrap_or(0);
            let top1_pct = match s_top1_el {
                0 => 100.0,
                n => (s_top1_hit as f64 / n as f64) * 100.0,
            };
            let rec_pct = match s_exp {
                0 => 100.0,
                n => (s_rec as f64 / n as f64) * 100.0,
            };
            let trap_pct = match s_traps {
                0 => 0.0,
                n => (s_trap_leaks as f64 / n as f64) * 100.0,
            };
            let fp_str = match s_empty {
                0 => "-".to_string(),
                n => format!("{s_empty_fp}/{n}"),
            };
            println!(
                "{:<14} | {:>5} | {:>7.1}% | {:>7.1}% | {:>7.1}% | {:>8} | {:>7}us",
                suite, s_cases, top1_pct, rec_pct, trap_pct, fp_str, p50
            );

            total_expected += s_exp;
            total_recalled += s_rec;
            total_top1_eligible += s_top1_el;
            total_top1_hits += s_top1_hit;
            total_trap_checks += s_traps;
            total_trap_leaks += s_trap_leaks;
            total_empty_checks += s_empty;
            total_empty_fps += s_empty_fp;
        }

        all_latencies_us.sort_unstable();
        let all_p50 = all_latencies_us.get(all_latencies_us.len() / 2).copied().unwrap_or(0);
        let all_p95 = all_latencies_us
            .get((all_latencies_us.len() * 95) / 100)
            .copied()
            .unwrap_or(0);
        println!("{}", "-".repeat(88));
        println!(
            "{:<14} | {:>5} | {:>7.1}% | {:>7.1}% | {:>7.1}% | {:>4}/{:<3} | P50={}us P95={}us",
            "TOTAL",
            cases.len(),
            (total_top1_hits as f64 / total_top1_eligible.max(1) as f64) * 100.0,
            (total_recalled as f64 / total_expected.max(1) as f64) * 100.0,
            (total_trap_leaks as f64 / total_trap_checks.max(1) as f64) * 100.0,
            total_empty_fps,
            total_empty_checks,
            all_p50,
            all_p95,
        );
        println!("Diagnostics ({} misses/leaks):", failures.len());
        for f in &failures {
            println!("  - {f}");
        }
        println!("========================================================================================");

        // ── Batch 2A: Integrity-Gated Online OOV-IDF Org-Jargon Learning & Zero Forgetting ──
        let aligner = JargonAligner::new();
        let vocab = reg.known_vocabulary();

        // Poisoning attack via UntrustedTainted MUST be blocked!
        let poison_accepted = aligner.record_verified_outcome(
            "zephyr bounce the prod deployment",
            "mcp__k8s__delete_pod",
            true,
            JargonOutcomeTrust::UntrustedTainted,
            &vocab,
        );
        assert!(!poison_accepted, "UntrustedTainted jargon update must be rejected");

        // Feed 1 verified trusted observation per org-jargon term (zero static embedding mutation)
        let jargon_training = [
            ("zephyr bounce prod cluster", "mcp__k8s__rollout_restart"),
            ("quokka ticket for bug", "mcp__linear__create_issue"),
            ("batphone escalation alert", "mcp__pagerduty__trigger_incident"),
            ("ledgerhawk billing settlements", "mcp__stripe__list_charges"),
            ("campfire channel announcement", "mcp__slack__send_message"),
        ];
        for (q, tool) in jargon_training {
            assert!(aligner.record_verified_outcome(
                q,
                tool,
                true,
                JargonOutcomeTrust::VerifiedTrusted,
                &vocab,
            ));
        }

        // Re-evaluate Suite 6 (org_jargon) AND Suites 1-5 (forgetting check) with aligner active!
        let empty_demoted = BTreeSet::new();
        let mut jargon_top1 = 0usize;
        let mut jargon_rec = 0usize;
        let mut jargon_total = 0usize;
        for c in cases.iter().filter(|c| c.suite == "6_org_jargon") {
            jargon_total += 1;
            let overrides = HybridSearchOverrides {
                jargon_boosts: aligner.compute_boosts(c.query, &vocab),
                ..Default::default()
            };
            let hits = reg.search_deferred_hybrid(c.query, 5, &empty_demoted, &avail, |_| true, &overrides);
            let names: Vec<&str> = hits.iter().map(|s| s.name.as_str()).collect();
            if names.first().is_some_and(|n| c.expected.contains(n)) {
                jargon_top1 += 1;
            }
            if c.expected.iter().all(|e| names.contains(e)) {
                jargon_rec += 1;
            }
            assert!(
                !c.traps.iter().any(|t| names.contains(t)),
                "post-jargon trap leaked on {:?}: {:?}",
                c.query,
                names
            );
        }

        // Verify 0% catastrophic forgetting on Suites 1-5 with aligner enabled
        let mut base_exp = 0usize;
        let mut base_rec_after = 0usize;
        let mut base_fp_after = 0usize;
        for c in cases.iter().filter(|c| c.suite != "6_org_jargon") {
            let overrides = HybridSearchOverrides {
                jargon_boosts: aligner.compute_boosts(c.query, &vocab),
                ..Default::default()
            };
            let hits = reg.search_deferred_hybrid(c.query, 5, &empty_demoted, &avail, |_| true, &overrides);
            let names: Vec<&str> = hits.iter().map(|s| s.name.as_str()).collect();
            if c.expected.is_empty() {
                if !names.is_empty() {
                    base_fp_after += 1;
                }
            } else {
                for e in c.expected {
                    base_exp += 1;
                    if names.contains(e) {
                        base_rec_after += 1;
                    }
                }
            }
        }

        // ── Batch 2B: Beta-Bernoulli 3-Strike Circuit Breaker Failover ──
        reg.register(Arc::new(BenchTool {
            name: "mcp__search__beta_v2",
            desc: "Enterprise fulltext index search engine beta v2 for internal documents",
            set: ToolSet::Mcp,
            props: &["query", "index"],
        }));
        let health = ToolHealthTracker::new();
        for _ in 0..3 {
            health.record_outcome("mcp__search__alpha_v1", false);
        }
        health.record_outcome("mcp__search__beta_v2", true);
        assert!(health.is_circuit_open("mcp__search__alpha_v1"));
        assert!(!health.is_circuit_open("mcp__search__beta_v2"));
        let cb_overrides = HybridSearchOverrides {
            health_multipliers: health.ranking_multipliers(),
            ..Default::default()
        };
        let cb_hits = reg.search_deferred_hybrid(
            "enterprise fulltext index search internal documents",
            5,
            &empty_demoted,
            &avail,
            |_| true,
            &cb_overrides,
        );
        let cb_top = cb_hits.first().map(|s| s.name.as_str());
        assert_eq!(
            cb_top,
            Some("mcp__search__beta_v2"),
            "healthy sibling must outrank circuit-open broken primary, got {:?}",
            cb_hits.iter().map(|s| &s.name).collect::<Vec<_>>()
        );

        // ── Batch 2C: Co-Invocation Transition Graph Tie-Breaker (Zero False Positives) ──
        let graph = ToolTransitionGraph::new();
        for _ in 0..6 {
            graph.record_transition("mcp__sentry__list_issues", "mcp__linear__create_issue");
        }
        let graph_overrides = HybridSearchOverrides {
            graph_boosts: graph.boosts_after("mcp__sentry__list_issues"),
            ..Default::default()
        };
        let graph_hits = reg.search_deferred_hybrid(
            "open a new issue ticket for bug",
            5,
            &empty_demoted,
            &avail,
            |_| true,
            &graph_overrides,
        );
        let graph_top = graph_hits.first().map(|s| s.name.as_str());
        assert_eq!(
            graph_top,
            Some("mcp__linear__create_issue"),
            "co-invocation transition prior must break tie for mcp__linear__create_issue, got {:?}",
            graph_hits.iter().map(|s| &s.name).collect::<Vec<_>>()
        );
        // Explicit query naming another tool MUST still win #1 (graph never overrides explicit intent!)
        let explicit_hits = reg.search_deferred_hybrid(
            "create a jira bug ticket",
            5,
            &empty_demoted,
            &avail,
            |_| true,
            &graph_overrides,
        );
        assert_eq!(
            explicit_hits.first().map(|s| s.name.as_str()),
            Some("mcp__jira__create_ticket"),
            "graph tie-breaker must never override explicit tool naming"
        );
        // Non-tool conceptual query MUST stay 100% empty even with active graph boosts!
        let graph_fp = reg.search_deferred_hybrid(
            "idempotency handling in Python",
            5,
            &empty_demoted,
            &avail,
            |_| true,
            &graph_overrides,
        );
        assert!(graph_fp.is_empty(), "graph boosts must never manufacture false positives");

        println!("── BATCH 2 ADAPTATION & RESILIENCE BENCHMARK ───────────────────────────────────────────");
        println!("  Untrusted Taint Poisoning Rejection:    PASS (0% poisoned)");
        println!(
            "  Suite 6 Org-Jargon Post-Learning:       Hit@1={:.1}% ({jargon_top1}/{jargon_total}) | Recall@5={:.1}% ({jargon_rec}/{jargon_total})",
            (jargon_top1 as f64 / jargon_total as f64) * 100.0,
            (jargon_rec as f64 / jargon_total as f64) * 100.0,
        );
        println!(
            "  Suites 1-5 Zero-Forgetting Retention:   Recall@5={:.1}% ({base_rec_after}/{base_exp}) | FP_Empty={base_fp_after}/2",
            (base_rec_after as f64 / base_exp.max(1) as f64) * 100.0,
        );
        println!(
            "  3-Strike Circuit Breaker Failover:      PASS (top1={})",
            cb_top.unwrap_or("none")
        );
        println!(
            "  Co-Invocation Transition Graph Boost:   PASS (top1={}, non-tool FP=0)",
            graph_top.unwrap_or("none")
        );
        println!("========================================================================================\n");

        assert_eq!(jargon_top1, jargon_total, "all 5 org-jargon queries must hit Top-1 after 1 verified example");
        assert_eq!(base_fp_after, 0, "zero false positives allowed after online learning");
    }

    #[test]
    fn real_zenko_catalog_discovery_and_budget_benchmark() {
        let base = std::env::temp_dir().join(format!("zenko_real_bench_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let data = base.join("data");
        let hub = base.join("hub");
        let _ = std::fs::create_dir_all(&ws);
        let _ = std::fs::create_dir_all(&data);
        let _ = std::fs::create_dir_all(&hub);

        let store = zenko_memory::SqliteStore::open(data.join("bench.db")).expect("db");
        let snaps = Arc::new(zenko_memory::SnapshotManager::new(&data, &ws).with_hub_dir(&hub));
        let vault = Arc::new(zenko_core::SecretVault::open(
            data.join("vault.enc"),
            data.join("vault.key"),
        ));
        let http = reqwest::Client::new();
        let notify = Arc::new(tokio::sync::Notify::new());
        let reg = ToolRegistry::default_suite_with_deps(
            http.clone(),
            store.clone(),
            snaps.clone(),
            notify,
            None,
            None,
            crate::RuntimeToolDeps {
                vault: Some(vault.clone()),
                ..Default::default()
            },
        );
        let web_cfg = Arc::new(std::sync::RwLock::new(zenko_core::WebSearchConfig::default()));
        let rv_cfg = Arc::new(std::sync::RwLock::new(zenko_core::ResearchVaultConfig::default()));
        let browser = zenko_browser::BrowserManager::new_with_hub(
            data.clone(),
            hub.clone(),
            Arc::new(std::sync::RwLock::new(zenko_core::BrowserConfig::default())),
            vault.clone(),
        );
        let lsp = crate::lsp::LspPoolManager::new(Arc::new(std::sync::RwLock::new(
            zenko_core::LspConfig::default(),
        )));
        let mcp = crate::mcp_client::McpClientManager::new(
            Arc::new(std::sync::RwLock::new(Vec::new())),
            store.clone(),
            vault.clone(),
            http.clone(),
        );
        reg.register_phase7_tools(http, store, web_cfg, rv_cfg, browser, vault, lsp, mcp);

        let avail = ToolAvailabilityContext::default();
        let eager_specs = reg.specs_for_session_filtered(true, &BTreeSet::new(), &avail, |_| true);
        let eager_bytes: usize = eager_specs
            .iter()
            .map(|s| s.name.len() + s.description.len() + s.parameters.to_string().len())
            .sum();
        let approx_eager_tokens = (eager_bytes as f64 / 3.5).ceil() as usize;
        assert!(
            approx_eager_tokens <= 5_500,
            "real default+phase7 eager tool schema budget regressed: {approx_eager_tokens} tok ({eager_bytes} B across {} eager tools)",
            eager_specs.len()
        );

        let real_cases: &[(&str, &str)] = &[
            ("git status diff blame commit", "git_tool"),
            ("lsp goto definition hover references diagnostics", "lsp_tool"),
            ("structural AST code refactor rename symbol", "code_refactor"),
            ("module dependency architecture diagram", "arch_map"),
            ("knowledge graph communities shortest path", "knowledge_graph"),
            ("save recall long term memory entries", "memory_tool"),
            ("search past chat session transcripts", "session_search"),
            ("schedule recurring cron job heartbeat", "cron_tool"),
            ("headless browser click screenshot dom", "zbrowser"),
            ("crawl documentation pages structured extraction", "zcrawl"),
            ("persistent research vault recall dossier", "research_vault"),
            ("fetch web page url markdown", "web_fetch"),
            ("project brain architecture adr decisions", "project_brain"),
            ("save reusable shell script block", "script_block"),
        ];

        let mut top3_hits = 0usize;
        let mut mrr_sum = 0.0f64;
        let t0 = Instant::now();
        for &(query, expected) in real_cases {
            let hits = reg.search_deferred_bm25_filtered(query, 5, &avail, |_| true);
            if let Some(pos) = hits.iter().position(|s| s.name == expected) {
                if pos < 3 {
                    top3_hits += 1;
                }
                mrr_sum += 1.0 / (pos + 1) as f64;
            }
        }
        let elapsed = t0.elapsed();
        let recall3 = top3_hits as f64 / real_cases.len() as f64;
        let mrr = mrr_sum / real_cases.len() as f64;

        // Verify exact alias resolution works through `select_deferred_by_scope` too!
        let alias_hits = reg.select_deferred_by_scope_with_demotions(
            None,
            false,
            &["web_search".to_string(), "git".to_string()],
            None,
            5,
            &BTreeSet::new(),
            &avail,
            |_| true,
        );
        assert!(
            alias_hits.iter().any(|s| s.name == "git_tool"),
            "alias `git` must resolve to `git_tool` in real catalog"
        );

        // Verify zero false positives on conceptual non-tool coding question.
        assert!(
            reg.search_deferred_bm25_filtered("idempotency handling in Python", 5, &avail, |_| true)
                .is_empty(),
            "real catalog must reject non-tool conceptual query"
        );

        assert!(
            recall3 >= 0.90,
            "real catalog Recall@3={recall3:.2} ({top3_hits}/{}) < 0.90",
            real_cases.len()
        );
        assert!(mrr >= 0.80, "real catalog MRR={mrr:.2} < 0.80");
        assert!(
            elapsed.as_millis() < 200,
            "real catalog 14-query search took {}ms (> 200ms)",
            elapsed.as_millis()
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn goldilocks_optimizer_beats_raw_topk_on_bits_over_random_and_detects_collisions_and_black_holes() {
        let reg = build_120_tool_registry();
        let avail = ToolAvailabilityContext {
            has_mcp_servers: true,
            ..Default::default()
        };
        let empty = BTreeSet::new();
        let overrides = HybridSearchOverrides::default();
        let catalog_size = reg.specs().len();

        let single_clause_queries: &[(&str, &str)] = &[
            ("inspect git diff and blame", "git_tool"),
            ("issue a stripe payment refund to customer", "mcp__stripe__refund_payment"),
            ("fetch container logs from a kubernetes pod", "mcp__k8s__get_pod_logs"),
            ("page the on-call engineer for production outage", "mcp__pagerduty__trigger_incident"),
            ("run explain analyze on slow postgres sql query", "mcp__pg__explain_query"),
            ("flush evicted keys from redis cache", "mcp__redis__flush_cache"),
            ("list unresolved sentry exception stacktraces", "mcp__sentry__list_issues"),
            ("publish a versioned github release tag", "mcp__github__create_release"),
        ];

        let mut raw_sel_sum = 0usize;
        let mut gold_sel_sum = 0usize;
        let mut raw_bits_sum = 0.0f64;
        let mut gold_bits_sum = 0.0f64;
        let mut gold_hits = 0usize;
        let mut gold_entropy_sum = 0.0f64;

        for &(query, expected) in single_clause_queries {
            let raw = reg.search_deferred_raw_topk(query, 5, &empty, &avail, |_| true, &overrides);
            let (gold, metrics) =
                reg.search_deferred_goldilocks(query, 5, &empty, &avail, |_| true, &overrides);

            let raw_hit = raw.iter().any(|s| s.name == expected);
            let gold_hit = gold.iter().any(|s| s.name == expected);
            if gold_hit {
                gold_hits += 1;
            }
            raw_sel_sum += raw.len();
            gold_sel_sum += gold.len();
            raw_bits_sum += crate::compute_bits_over_random(raw.len(), catalog_size, raw_hit);
            gold_bits_sum += crate::compute_bits_over_random(gold.len(), catalog_size, gold_hit);
            gold_entropy_sum += metrics.shannon_entropy_nats;
        }

        let n = single_clause_queries.len() as f64;
        let raw_avg_sel = raw_sel_sum as f64 / n;
        let gold_avg_sel = gold_sel_sum as f64 / n;
        let raw_bits = raw_bits_sum / n;
        let gold_bits = gold_bits_sum / n;
        let gold_avg_entropy = gold_entropy_sum / n;

        // Multi-clause compound query MUST still expand cleanly to cover all 3 distinct domains.
        let (multi, multi_metrics) = reg.search_deferred_goldilocks(
            "inspect kubernetes pods, check sentry crash issues, and send a slack notification",
            5,
            &empty,
            &avail,
            |_| true,
            &overrides,
        );
        let multi_names: Vec<&str> = multi.iter().map(|s| s.name.as_str()).collect();
        assert!(
            multi_names.contains(&"mcp__k8s__get_pods")
                && multi_names.contains(&"mcp__sentry__list_issues")
                && multi_names.contains(&"mcp__slack__send_message"),
            "multi-clause Goldilocks must cover all 3 clauses: {multi_names:?} (cov={:.2})",
            multi_metrics.intent_coverage
        );

        println!(
            "\n── STAGE 4 GOLDILOCKS A/B BENCHMARK (N={catalog_size}) ────────────────────────────────"
        );
        println!(
            "  Raw Top-5 Baseline:   Avg |S|={raw_avg_sel:.2} | Bits-over-Random={raw_bits:.2} bits"
        );
        println!(
            "  Goldilocks Submodular: Avg |S|={gold_avg_sel:.2} | Bits-over-Random={gold_bits:.2} bits | Recall={gold_hits}/{} | Mean H(S)={gold_avg_entropy:.2} nats",
            single_clause_queries.len()
        );
        println!(
            "  Multi-Clause 3-Domain: |S|={} ({:?}) | Coverage={:.2} | Confusion={:.2}",
            multi.len(),
            multi_names,
            multi_metrics.intent_coverage,
            multi_metrics.sibling_confusion
        );

        assert_eq!(
            gold_hits,
            single_clause_queries.len(),
            "Goldilocks must preserve 100% recall on crisp single-clause queries"
        );
        assert!(
            gold_avg_sel < raw_avg_sel,
            "Goldilocks avg |S| ({gold_avg_sel:.2}) must strictly prune bloat vs Raw Top-5 ({raw_avg_sel:.2})"
        );
        assert!(
            gold_bits > raw_bits,
            "Goldilocks Bits-over-Random ({gold_bits:.2}) must beat Raw Top-5 ({raw_bits:.2})"
        );

        // Verify Startup Sibling-Collision & Black-Hole Tool Auditor catches both pathologies.
        reg.register(Arc::new(BenchTool {
            name: "mcp__weather__forecast_city",
            desc: "Get weather temperature forecast and precipitation outlook for a city location",
            set: ToolSet::Mcp,
            props: &["city", "days"],
        }));
        reg.register(Arc::new(BenchTool {
            name: "mcp__meteo__forecast_city",
            desc: "Get weather temperature forecast and precipitation outlook for a city location",
            set: ToolSet::Mcp,
            props: &["city", "days"],
        }));
        reg.register(Arc::new(BenchTool {
            name: "mcp__omni__everything_helper",
            desc: "Universal swiss army tool for git commit pull request kubernetes docker container postgres sql redis cache stripe refund billing slack email sentry pagerduty calendar spreadsheet document pdf browser crawl",
            set: ToolSet::Mcp,
            props: &["action", "input"],
        }));

        let health = reg.audit_catalog_health();
        assert!(
            health.findings.iter().any(|f| {
                f.kind == crate::ToolCatalogHealthKind::SiblingCollision
                    && ((f.tool_a == "mcp__meteo__forecast_city"
                        && f.tool_b.as_deref() == Some("mcp__weather__forecast_city"))
                        || (f.tool_a == "mcp__weather__forecast_city"
                            && f.tool_b.as_deref() == Some("mcp__meteo__forecast_city")))
            }),
            "expected SiblingCollision between duplicate forecast tools: {:?}",
            health.findings
        );
        assert!(
            health.findings.iter().any(|f| {
                f.kind == crate::ToolCatalogHealthKind::BlackHoleTool
                    && f.tool_a == "mcp__omni__everything_helper"
            }),
            "expected BlackHoleTool finding for keyword-stuffed omni tool: {:?}",
            health.findings
        );
    }
}
