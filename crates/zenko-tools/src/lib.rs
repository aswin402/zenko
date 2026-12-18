pub mod agents;
pub mod arch_graph;
pub mod arch_map_tool;
pub mod archify;
pub mod batch;
pub mod blocks;
pub mod brain_tool;
pub mod browser_tool;
pub mod cli_agents;
pub mod code_stats;
pub mod codex_patch;
pub mod coerce;
pub mod context_tools;
pub mod doc_extract;
pub mod economy_tool;
pub mod fs_tools;
pub mod git;
pub mod glob;
pub mod goals;
pub mod host_tools;
pub mod html_md;
pub mod jail;
pub mod jobs;
pub mod knowledge_graph_tool;
pub mod lsp;
pub mod mcp_client;
pub mod mcp_security;
pub mod memory_cron;
pub mod minimalism;
pub mod okf_tool;
pub mod orchestrator_tools;
pub mod outline;
pub mod pty;
pub mod refactor_tool;
pub mod research_vault_tool;
pub mod sandbox;
pub mod search;
pub mod service_brief;
pub mod shell;
pub mod skill_compile;
pub mod skill_eval_tool;
pub mod social_fastpath;
pub mod struct_code;
pub mod trigram;
pub mod ui_greeting_tool;
pub mod web;
pub mod web_search;
pub mod workflow_tool;
pub mod zcrawl;
pub mod zpowers_tool;
pub mod zsearch;

use reqwest::Client;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, RwLock};
use tokio::sync::Notify;
use zenko_core::{
    CLI_AGENT_REGISTRY, ContextBridge, EconomyBridge, GoalLoopBridge, HostEnvBridge, JobSupervisor,
    OrchestratorBridge, SecretVault,
    SkillsConfig, SubagentBridge, TOOL_BM25_B, TOOL_BM25_EXACT_NAME_BOOST, TOOL_BM25_K1,
    TOOL_BM25_PREFIX_TF_WEIGHT, TOOL_BM25_SUBSTR_NAME_BOOST, TOOL_INVOKE_TOOL, TOOL_TOOL_SEARCH,
    Tool, ToolAvailabilityContext, ToolBatchBridge, ToolExposure, ToolSet, ToolSetSummary, ToolSpec,
    ResearchVaultConfig, WebSearchConfig, WorkflowBridge, ZPowersBridge, find_toolset_descriptor,
};
use zenko_memory::{SnapshotManager, SqliteStore};

/// Optional runtime-wired dependencies injected once during `ToolRegistry` construction
/// so runtime-managed tools (PTY shell, Landlock sandbox, Vault, live SkillsConfig) are
/// constructed and registered cleanly in a single pass with zero redundant overwrite.
#[derive(Default)]
pub struct RuntimeToolDeps {
    pub pty: Option<Arc<pty::PtySessionManager>>,
    pub os_sandbox: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub skills_cfg: Option<Arc<RwLock<SkillsConfig>>>,
    pub vault: Option<Arc<SecretVault>>,
}

pub struct ToolRegistry {
    tools: RwLock<BTreeMap<String, Arc<dyn Tool>>>,
}

impl ToolRegistry {
    pub fn empty() -> Self {
        Self {
            tools: RwLock::new(BTreeMap::new()),
        }
    }

    pub fn default_suite(
        http: Client,
        store: SqliteStore,
        snapshots: Arc<SnapshotManager>,
        cron_notify: Arc<Notify>,
        jobs: Option<Arc<dyn JobSupervisor>>,
        orchestrator: Option<Arc<dyn OrchestratorBridge>>,
    ) -> Self {
        Self::default_suite_with_deps(
            http,
            store,
            snapshots,
            cron_notify,
            jobs,
            orchestrator,
            RuntimeToolDeps::default(),
        )
    }

    pub fn default_suite_with_deps(
        http: Client,
        store: SqliteStore,
        snapshots: Arc<SnapshotManager>,
        cron_notify: Arc<Notify>,
        jobs: Option<Arc<dyn JobSupervisor>>,
        orchestrator: Option<Arc<dyn OrchestratorBridge>>,
        deps: RuntimeToolDeps,
    ) -> Self {
        let reg = Self::empty();
        let os_sandbox = deps
            .os_sandbox
            .unwrap_or_else(|| Arc::new(std::sync::atomic::AtomicBool::new(true)));
        reg.register(Arc::new(fs_tools::ReadFileTool::with_context_fs(
            store.clone(),
            deps.skills_cfg.clone(),
        )));
        reg.register(Arc::new(fs_tools::HashEditTool));
        reg.register(Arc::new(fs_tools::ApplyPatchTool));
        reg.register(Arc::new(fs_tools::WriteFileTool));
        reg.register(Arc::new(fs_tools::ListDirTool::with_context_fs(
            store.clone(),
            deps.skills_cfg.clone(),
        )));
        reg.register(Arc::new(search::CodeSearchTool));
        reg.register(Arc::new(refactor_tool::CodeRefactorTool));
        let mut arch_map = arch_map_tool::ArchMapTool::new();
        if let Some(ref vault) = deps.vault {
            arch_map = arch_map.with_vault(vault.clone());
        }
        reg.register(Arc::new(arch_map));
        reg.register(Arc::new(glob::GlobFindTool));
        reg.register(Arc::new(git::GitTool));
        match deps.pty {
            Some(pty) => reg.register(Arc::new(shell::ShellExecTool::new_with_runtime(
                jobs.clone(),
                pty,
                os_sandbox.clone(),
            ))),
            None => reg.register(Arc::new(shell::ShellExecTool::new(jobs.clone()))),
        }
        reg.register(Arc::new(blocks::ScriptBlockTool::new(os_sandbox)));
        reg.register(Arc::new(web::WebFetchTool::new(http)));
        let mut mem_tool = match deps.vault {
            Some(ref vault) => {
                memory_cron::MemoryTool::new_with_vault(store.clone(), snapshots.clone(), vault.clone())
            }
            None => memory_cron::MemoryTool::new(store.clone(), snapshots.clone()),
        };
        if let Some(ref skills_cfg) = deps.skills_cfg {
            mem_tool = mem_tool.with_skills_cfg(skills_cfg.clone());
        }
        reg.register(Arc::new(mem_tool));
        let mut kg_tool =
            knowledge_graph_tool::KnowledgeGraphTool::new(store.clone(), snapshots.clone());
        if let Some(ref vault) = deps.vault {
            kg_tool = kg_tool.with_vault(vault.clone());
        }
        if let Some(ref skills_cfg) = deps.skills_cfg {
            kg_tool = kg_tool.with_skills_cfg(skills_cfg.clone());
        }
        reg.register(Arc::new(kg_tool));
        reg.register(Arc::new(ui_greeting_tool::ChatGreetingTool::new(
            store.clone(),
            snapshots.clone(),
        )));
        match deps.vault {
            Some(ref vault) => {
                reg.register(Arc::new(brain_tool::ProjectBrainTool::new_with_vault(
                    vault.clone(),
                )));
                reg.register(Arc::new(okf_tool::KnowledgeCatalogTool::new_with_vault(
                    vault.clone(),
                )));
            }
            None => {
                reg.register(Arc::new(brain_tool::ProjectBrainTool::new()));
                reg.register(Arc::new(okf_tool::KnowledgeCatalogTool::new()));
            }
        }
        reg.register(Arc::new(memory_cron::SessionSearchTool::new(store.clone())));
        reg.register(Arc::new(memory_cron::CronTool::new(store, cron_notify)));
        reg.register(Arc::new(context_tools::SkillViewTool::new(snapshots)));
        for desc in CLI_AGENT_REGISTRY {
            reg.register(Arc::new(cli_agents::CliAgentTool::new(desc)));
        }
        if let Some(sup) = jobs {
            reg.register(Arc::new(jobs::JobListTool::new(sup.clone())));
            reg.register(Arc::new(jobs::JobReadTool::new(sup.clone())));
            reg.register(Arc::new(jobs::JobWaitTool::new(sup.clone())));
            reg.register(Arc::new(jobs::JobInputTool::new(sup.clone())));
            reg.register(Arc::new(jobs::JobStopTool::new(sup.clone())));
            reg.register(Arc::new(jobs::TaskManageTool::new(sup)));
        }
        if let Some(bridge) = orchestrator {
            reg.register(Arc::new(orchestrator_tools::RecordBrainstormTool::new(
                bridge.clone(),
            )));
            reg.register(Arc::new(orchestrator_tools::PlanUpdateTool::new(
                bridge.clone(),
            )));
            reg.register(Arc::new(orchestrator_tools::SessionTaskTool::new(
                bridge.clone(),
            )));
            reg.register(Arc::new(orchestrator_tools::OrchestrateControlTool::new(
                bridge.clone(),
            )));
            reg.register(Arc::new(orchestrator_tools::AskUserTool::new(
                bridge,
            )));
        }
        reg
    }

    /// Registers Phase 7/9/10 runtime-backed engineering, ZSearch metasearch (`zsearch`,
    /// `zsearch_recall`, `web_search`), ZBrowser (`zbrowser`), LSP, and MCP resource tools.
    #[allow(clippy::too_many_arguments)]
    pub fn register_phase7_tools(
        &self,
        http: Client,
        store: SqliteStore,
        web_search_cfg: Arc<RwLock<WebSearchConfig>>,
        research_vault_cfg: Arc<RwLock<ResearchVaultConfig>>,
        browser: Arc<zenko_browser::BrowserManager>,
        vault: Arc<SecretVault>,
        lsp_pool: Arc<lsp::LspPoolManager>,
        mcp_clients: Arc<mcp_client::McpClientManager>,
    ) {
        let zsearch_engine = Arc::new(
            zsearch::ZSearchEngine::new(
                http.clone(),
                web_search_cfg.clone(),
                vault.clone(),
                Some(store.clone()),
            )
            .with_browser(browser.clone()),
        );
        self.register(Arc::new(zsearch::ZSearchTool::new(zsearch_engine.clone())));
        self.register(Arc::new(
            zsearch::ZSearchRecallTool::new(
                store.clone(),
                web_search_cfg.clone(),
                vault.clone(),
            )
            .with_engine(zsearch_engine.clone()),
        ));
        if let Ok(rv) = research_vault_cfg.read() {
            zsearch::extract::set_research_vault_stage_config(&rv);
        }
        self.register(Arc::new(research_vault_tool::ResearchVaultTool::new(
            http.clone(),
            store.clone(),
            research_vault_cfg,
            vault.clone(),
        )));
        self.register(Arc::new(zcrawl::ZCrawlTool::new(
            http.clone(),
            store,
            browser.clone(),
            vault.clone(),
            web_search_cfg.clone(),
        )));
        self.register(Arc::new(
            web::WebFetchTool::new(http).with_browser(browser.clone()),
        ));
        self.register(Arc::new(browser_tool::ZBrowserTool::new(browser)));
        // Note: legacy `web_search` aliases cleanly to `zsearch` via `TOOL_NAME_ALIASES`
        // (zero duplicate search tool schemas in `tool_search` or `<deferred_tools>`).
        let _ = (web_search_cfg, vault, zsearch_engine);
        self.register(Arc::new(lsp::LspTool::new(lsp_pool)));
        self.register(Arc::new(mcp_client::McpResourceTool::new(mcp_clients)));
    }

    /// Registers Phase 8 self-evolution & autonomous loop tools (`skill_manage`, `skill_compile`, `goal_loop`).
    pub fn register_phase8_tools(
        &self,
        snapshots: Arc<SnapshotManager>,
        vault: Arc<SecretVault>,
        skills_cfg: Arc<RwLock<SkillsConfig>>,
        goal_bridge: Arc<dyn GoalLoopBridge>,
    ) {
        self.register(Arc::new(context_tools::SkillViewTool::with_skills_cfg(
            snapshots.clone(),
            skills_cfg.clone(),
        )));
        self.register(Arc::new(context_tools::SkillManageTool::new(
            snapshots.clone(),
            vault.clone(),
            skills_cfg.clone(),
        )));
        if let Ok(http) = web::build_ssrf_safe_http_client() {
            self.register(Arc::new(skill_compile::SkillCompileTool::new(
                http,
                snapshots,
                vault,
                skills_cfg,
            )));
        }
        self.register(Arc::new(goals::GoalLoopTool::new(goal_bridge)));
    }

    /// Registers `skill_eval` backed by `SkillOptBridge` once `AgentRuntime` is initialized.
    pub fn register_skill_opt_tool(&self, bridge: Arc<dyn zenko_core::SkillOptBridge>) {
        self.register(Arc::new(skill_eval_tool::SkillEvalTool::new(bridge)));
    }

    /// Registers runtime-backed context tools (`tool_search`, `context_inspect`) once the
    /// `ContextBridge` is initialized (cleanly breaks circular dependency between tools & runtime).
    pub fn register_context_tools(&self, bridge: Arc<dyn ContextBridge>) {
        self.register(Arc::new(context_tools::ToolSearchTool::new(bridge.clone())));
        self.register(Arc::new(context_tools::ContextInspectTool::new(bridge)));
    }

    /// Registers the deferred `zpowers` plan-first orchestration tool backed by `ZPowersBridge`.
    pub fn register_zpowers_tool(&self, bridge: Arc<dyn ZPowersBridge>) {
        self.register(Arc::new(zpowers_tool::ZPowersTool::new(bridge)));
    }

    /// Registers the deferred `workflow_tool` backed by `WorkflowBridge`.
    pub fn register_workflow_tool(&self, bridge: Arc<dyn WorkflowBridge>) {
        self.register(Arc::new(workflow_tool::WorkflowTool::new(bridge)));
    }

    /// Registers the deferred `host_env` and `desktop_open` tools backed by `HostEnvBridge`.
    pub fn register_host_tools(&self, bridge: Arc<dyn HostEnvBridge>) {
        self.register(Arc::new(host_tools::HostEnvTool::new(bridge.clone())));
        self.register(Arc::new(host_tools::DesktopOpenTool::new(bridge)));
    }

    /// Registers the deferred `token_economy` and `code_minimalism` tools backed by `EconomyBridge`.
    pub fn register_economy_tool(&self, bridge: Arc<dyn EconomyBridge>) {
        self.register(Arc::new(economy_tool::TokenEconomyTool::new(bridge.clone())));
        self.register(Arc::new(minimalism::CodeMinimalismTool::new(bridge)));
    }

    /// Registers wave-aware `batch_tools` and KV-cache-safe `invoke_tool` backed by `ToolBatchBridge`.
    pub fn register_batch_tool(&self, bridge: Arc<dyn ToolBatchBridge>) {
        self.register(Arc::new(batch::BatchToolsTool::new(bridge.clone())));
        self.register(Arc::new(batch::InvokeToolProxy::new(bridge)));
    }

    /// Registers Phase 5/5.5 async subagent orchestration tools (`spawn_agent`, `agent_list`,
    /// `agent_message`, `agent_wait`, `agent_kill`, `agent_worktree`) backed by `SubagentBridge`.
    pub fn register_subagent_tools(&self, bridge: Arc<dyn SubagentBridge>) {
        self.register(Arc::new(agents::SpawnAgentTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentListTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentMessageTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentWaitTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentKillTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentWorktreeTool::new(bridge)));
    }

    pub fn register(&self, tool: Arc<dyn Tool>) {
        let name = tool.spec().name;
        if let Ok(mut map) = self.tools.write() {
            map.insert(name, tool);
        }
    }

    /// Shadow-protected registration (Hermes pattern): refuses to overwrite an already
    /// registered tool name, returning `false` on collision (used for dynamic/external tools).
    pub fn register_if_absent(&self, tool: Arc<dyn Tool>) -> bool {
        let name = tool.spec().name;
        match self.tools.write() {
            Ok(mut map) => match map.contains_key(&name) {
                true => false,
                false => {
                    map.insert(name, tool);
                    true
                }
            },
            Err(_) => false,
        }
    }

    pub fn unregister_prefix(&self, prefix: &str) {
        if let Ok(mut map) = self.tools.write() {
            map.retain(|k, _| !k.starts_with(prefix));
        }
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        let canonical = zenko_core::resolve_tool_name_alias(name);
        self.tools
            .read()
            .ok()
            .and_then(|map| map.get(canonical).cloned())
    }

    pub fn is_deferred(&self, name: &str) -> bool {
        let canonical = zenko_core::resolve_tool_name_alias(name);
        self.tools
            .read()
            .ok()
            .and_then(|map| map.get(canonical).map(|t| t.exposure() == ToolExposure::Deferred))
            .unwrap_or(false)
    }

    pub fn is_deferred_or_demoted(&self, name: &str, demoted_tools: &BTreeSet<String>) -> bool {
        let canonical = zenko_core::resolve_tool_name_alias(name);
        self.tools
            .read()
            .ok()
            .and_then(|map| {
                map.get(canonical).map(|t| {
                    effective_exposure(t.as_ref(), canonical, demoted_tools)
                        == ToolExposure::Deferred
                })
            })
            .unwrap_or(false)
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.tools
            .read()
            .map(|map| map.values().map(|t| t.spec()).collect())
            .unwrap_or_default()
    }

    /// Returns deterministic, cache-friendly `tools[]` for a session (unfiltered convenience).
    pub fn specs_for_session(
        &self,
        deferred_enabled: bool,
        activated_deferred: &BTreeSet<String>,
    ) -> Vec<ToolSpec> {
        self.specs_for_session_filtered(
            deferred_enabled,
            activated_deferred,
            &ToolAvailabilityContext::default(),
            |_| true,
        )
    }

    /// Returns deterministic, cache-friendly `tools[]` filtered by `is_available(&avail)` and `allow(spec)`.
    pub fn specs_for_session_filtered<F>(
        &self,
        deferred_enabled: bool,
        activated_deferred: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.specs_for_session_with_demotions(
            deferred_enabled,
            activated_deferred,
            &BTreeSet::new(),
            avail,
            allow,
        )
    }

    /// Like `specs_for_session_filtered`, additionally soft-demoting any tool in `demoted_tools`
    /// from `Eager` to `Deferred` (Token Economy pruning — 0 schema tokens per turn while staying
    /// 100% reachable via `invoke_tool`).
    pub fn specs_for_session_with_demotions<F>(
        &self,
        deferred_enabled: bool,
        activated_deferred: &BTreeSet<String>,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut eager = Vec::new();
        let mut active_def = Vec::new();
        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                if !tool.is_available(avail) {
                    continue;
                }
                let spec = tool.spec();
                if !allow(&spec) {
                    continue;
                }
                let eff_exposure = effective_exposure(tool.as_ref(), name, demoted_tools);
                match (deferred_enabled, eff_exposure, activated_deferred.contains(name)) {
                    (false, _, _) | (true, ToolExposure::Eager, _) => eager.push(spec),
                    (true, ToolExposure::Deferred, true) => active_def.push(spec),
                    (true, ToolExposure::Deferred, false) => {}
                }
            }
        }
        eager.extend(active_def);
        eager
    }

    /// Returns `(eager_count, deferred_available_count)` across all registered tools.
    pub fn exposure_counts(&self) -> (usize, usize) {
        self.exposure_counts_filtered(
            &ToolAvailabilityContext {
                has_mcp_servers: true,
                has_skills: true,
                zpowers_enabled: true,
                web_search_enabled: true,
                browser_enabled: true,
                is_subagent: false,
                read_only: false,
            },
            |_| true,
        )
    }

    /// Returns `(eager_count, deferred_available_count)` strictly filtered by `avail` and `allow`.
    pub fn exposure_counts_filtered<F>(
        &self,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> (usize, usize)
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.exposure_counts_with_demotions(&BTreeSet::new(), avail, allow)
    }

    /// Like `exposure_counts_filtered`, counting Token-Economy soft-demoted tools under `deferred`.
    pub fn exposure_counts_with_demotions<F>(
        &self,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> (usize, usize)
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut eager = 0usize;
        let mut deferred = 0usize;
        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                if !tool.is_available(avail) || !allow(&tool.spec()) {
                    continue;
                }
                match effective_exposure(tool.as_ref(), name, demoted_tools) {
                    ToolExposure::Eager => eager += 1,
                    ToolExposure::Deferred => deferred += 1,
                }
            }
        }
        (eager, deferred)
    }

    /// Formats a compact `<deferred_tools>` Tier-2 catalog listing all registered deferred tools.
    pub fn deferred_catalog_text(&self) -> Option<String> {
        self.deferred_catalog_text_filtered(
            &ToolAvailabilityContext {
                has_mcp_servers: true,
                has_skills: true,
                zpowers_enabled: true,
                web_search_enabled: true,
                browser_enabled: true,
                is_subagent: false,
                read_only: false,
            },
            |_| true,
        )
    }

    /// Formats a compact ToolSet-grouped `<deferred_tools>` Tier-2 catalog strictly filtered by
    /// `is_available(&avail)` and `allow(&spec)` so subagents and Plan Mode never see denied tools.
    pub fn deferred_catalog_text_filtered<F>(
        &self,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Option<String>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.deferred_catalog_text_with_demotions(&BTreeSet::new(), avail, allow)
    }

    /// Like `deferred_catalog_text_filtered`, also listing Token-Economy soft-demoted tools so
    /// the orchestrator remains aware of them and can invoke them on demand via `invoke_tool`.
    pub fn deferred_catalog_text_with_demotions<F>(
        &self,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Option<String>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut grouped: BTreeMap<ToolSet, Vec<String>> = BTreeMap::new();
        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                if effective_exposure(tool.as_ref(), name, demoted_tools) != ToolExposure::Deferred
                    || !tool.is_available(avail)
                {
                    continue;
                }
                let spec = tool.spec();
                if !allow(&spec) {
                    continue;
                }
                let brief = spec
                    .description
                    .split('.')
                    .next()
                    .unwrap_or(&spec.description)
                    .trim();
                grouped
                    .entry(tool.toolset())
                    .or_default()
                    .push(format!("  - `{name}`: {brief}"));
            }
        }
        if grouped.is_empty() {
            return None;
        }
        let mut sections = Vec::with_capacity(grouped.len());
        for (set, items) in grouped {
            let desc = find_toolset_descriptor(set);
            sections.push(format!("[{}] {}\n{}", desc.slug, desc.label, items.join("\n")));
        }
        Some(format!(
            "<deferred_tools>\n\
             Additional specialized tools grouped by ToolSet (inspect schemas via `{TOOL_TOOL_SEARCH}` with `query`, `toolset`, or `names`; execute any listed tool via `{TOOL_INVOKE_TOOL}(tool, args)` or `batch_tools` to keep KV prompt cache 100% frozen):\n\
             {}\n\
             </deferred_tools>",
            sections.join("\n")
        ))
    }

    /// Lists all `ToolSet` domains containing at least one tool permitted by `avail` + `allow`.
    pub fn list_toolsets_filtered<F>(
        &self,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSetSummary>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.list_toolsets_with_demotions(&BTreeSet::new(), avail, allow)
    }

    /// Like `list_toolsets_filtered`, classifying Token-Economy soft-demoted tools under `deferred_tools`.
    pub fn list_toolsets_with_demotions<F>(
        &self,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSetSummary>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut by_set: BTreeMap<ToolSet, (Vec<String>, Vec<String>)> = BTreeMap::new();
        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                if !tool.is_available(avail) {
                    continue;
                }
                let spec = tool.spec();
                if !allow(&spec) {
                    continue;
                }
                let entry = by_set.entry(tool.toolset()).or_default();
                match effective_exposure(tool.as_ref(), name, demoted_tools) {
                    ToolExposure::Eager => entry.0.push(name.clone()),
                    ToolExposure::Deferred => entry.1.push(name.clone()),
                }
            }
        }
        by_set
            .into_iter()
            .map(|(set, (eager_tools, deferred_tools))| {
                let desc = find_toolset_descriptor(set);
                ToolSetSummary {
                    id: desc.slug.to_string(),
                    label: desc.label.to_string(),
                    description: desc.description.to_string(),
                    eager_tools,
                    deferred_tools,
                }
            })
            .collect()
    }

    /// Returns closest permitted tool names when an unknown/misspelled tool name is called.
    pub fn suggest_permitted_tools<F>(
        &self,
        unknown_name: &str,
        max_results: usize,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<String>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let names: Vec<String> = self
            .tools
            .read()
            .map(|map| {
                map.iter()
                    .filter(|(_, t)| t.is_available(avail))
                    .filter_map(|(name, t)| match allow(&t.spec()) {
                        true => Some(name.clone()),
                        false => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        coerce::suggest_similar_tools(unknown_name, &refs, max_results)
    }

    /// Deterministic zero-regex BM25 + exact/prefix scorer ranking all deferred tools against `query`.
    pub fn search_deferred_bm25(&self, query: &str, limit: usize) -> Vec<ToolSpec> {
        self.search_deferred_bm25_filtered(
            query,
            limit,
            &ToolAvailabilityContext {
                has_mcp_servers: true,
                has_skills: true,
                zpowers_enabled: true,
                web_search_enabled: true,
                browser_enabled: true,
                is_subagent: false,
                read_only: false,
            },
            |_| true,
        )
    }

    /// Scope-aware BM25 search over permitted deferred tools (also indexing `ToolSet` slug & label).
    pub fn search_deferred_bm25_filtered<F>(
        &self,
        query: &str,
        limit: usize,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.search_deferred_bm25_with_demotions(query, limit, &BTreeSet::new(), avail, allow)
    }

    /// Like `search_deferred_bm25_filtered`, also searching Token-Economy soft-demoted tools.
    pub fn search_deferred_bm25_with_demotions<F>(
        &self,
        query: &str,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let raw_tokens = tokenize_ascii_terms(query);
        if raw_tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let filtered_tokens: Vec<String> = raw_tokens
            .iter()
            .filter(|t| !zenko_core::TOOL_BM25_STOPWORDS.contains(&t.as_str()))
            .cloned()
            .collect();
        let query_tokens = match filtered_tokens.is_empty() {
            true => raw_tokens,
            false => filtered_tokens,
        };

        let docs: Vec<(ToolSpec, Vec<String>, String, String)> = self
            .tools
            .read()
            .map(|map| {
                map.iter()
                    .filter(|(name, t)| {
                        effective_exposure(t.as_ref(), name, demoted_tools) == ToolExposure::Deferred
                            && t.is_available(avail)
                    })
                    .filter_map(|(_, t)| {
                        let spec = t.spec();
                        if !allow(&spec) {
                            return None;
                        }
                        let ts = find_toolset_descriptor(t.toolset());
                        let mut text = format!(
                            "{} {} {} {} ",
                            spec.name, ts.slug, ts.label, spec.description
                        );
                        if let Some(props) =
                            spec.parameters.get("properties").and_then(|p| p.as_object())
                        {
                            for key in props.keys() {
                                text.push_str(key);
                                text.push(' ');
                            }
                        }
                        let tokens = tokenize_ascii_terms(&text);
                        let lower_name = spec.name.to_ascii_lowercase();
                        let lower_toolset = format!("{} {}", ts.slug, ts.label).to_ascii_lowercase();
                        Some((spec, tokens, lower_name, lower_toolset))
                    })
                    .collect()
            })
            .unwrap_or_default();

        if docs.is_empty() {
            return Vec::new();
        }

        let n_docs = docs.len() as f64;
        let avg_dl =
            (docs.iter().map(|(_, t, _, _)| t.len()).sum::<usize>() as f64 / n_docs).max(1.0);
        let mut df: HashMap<&str, usize> = HashMap::new();
        for qt in &query_tokens {
            let allow_prefix = qt.len() >= zenko_core::TOOL_BM25_MIN_PREFIX_LEN;
            let count = docs
                .iter()
                .filter(|(_, toks, _, _)| {
                    toks.iter()
                        .any(|t| t == qt || (allow_prefix && t.starts_with(qt.as_str())))
                })
                .count();
            df.insert(qt.as_str(), count);
        }

        let mut scored: Vec<(f64, ToolSpec)> = docs
            .into_iter()
            .filter_map(|(spec, doc_tokens, lower_name, lower_toolset)| {
                let dl = doc_tokens.len() as f64;
                let mut score = 0.0f64;
                let mut matched_terms = 0usize;
                let mut has_identity_hit = false;
                for qt in &query_tokens {
                    let allow_prefix = qt.len() >= zenko_core::TOOL_BM25_MIN_PREFIX_LEN;
                    let tf_exact = doc_tokens.iter().filter(|t| *t == qt).count() as f64;
                    let tf_prefix = match allow_prefix {
                        true => {
                            doc_tokens
                                .iter()
                                .filter(|t| *t != qt && t.starts_with(qt.as_str()))
                                .count() as f64
                                * TOOL_BM25_PREFIX_TF_WEIGHT
                        }
                        false => 0.0,
                    };
                    let tf = tf_exact + tf_prefix;
                    if tf > 0.0 {
                        matched_terms += 1;
                        let doc_freq = *df.get(qt.as_str()).unwrap_or(&0) as f64;
                        let idf = ((n_docs - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                        score += idf
                            * ((tf * (TOOL_BM25_K1 + 1.0))
                                / (tf + TOOL_BM25_K1 * (1.0 - TOOL_BM25_B + TOOL_BM25_B * (dl / avg_dl))));
                    }
                    let exact_name = lower_name == *qt;
                    let substr_name = allow_prefix && lower_name.contains(qt.as_str());
                    let toolset_hit = allow_prefix && lower_toolset.contains(qt.as_str());
                    if exact_name || substr_name || toolset_hit {
                        has_identity_hit = true;
                    }
                    score += match (exact_name, substr_name) {
                        (true, _) => TOOL_BM25_EXACT_NAME_BOOST,
                        (false, true) => TOOL_BM25_SUBSTR_NAME_BOOST,
                        (false, false) => 0.0,
                    };
                }
                // Suppress noisy incidental 1-word description hits on multi-word conceptual queries
                // (e.g. "Python unittest framework" matching `arch_map` only via "Python", or
                // "idempotency handling in Python" matching `job_input` via stopword "in").
                let meets_coverage = has_identity_hit
                    || query_tokens.len() <= 1
                    || matched_terms >= 2;
                match score >= zenko_core::TOOL_BM25_MIN_SCORE && meets_coverage {
                    true => Some((score, spec)),
                    false => None,
                }
            })
            .collect();

        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.name.cmp(&b.1.name))
        });
        scored.into_iter().take(limit).map(|(_, s)| s).collect()
    }

    /// Unified scope-aware selector combining `toolset`, `activate_all`, explicit `names`, and BM25 `query`.
    pub fn select_deferred_by_scope<F>(
        &self,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.select_deferred_by_scope_with_demotions(
            toolset,
            activate_all,
            names,
            query,
            limit,
            &BTreeSet::new(),
            avail,
            allow,
        )
    }

    /// Like `select_deferred_by_scope`, including Token-Economy soft-demoted tools so `tool_search`
    /// can inspect their full schemas before calling them via `invoke_tool`.
    #[allow(clippy::too_many_arguments)]
    pub fn select_deferred_by_scope_with_demotions<F>(
        &self,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut selected: BTreeMap<String, ToolSpec> = BTreeMap::new();
        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                if effective_exposure(tool.as_ref(), name, demoted_tools) != ToolExposure::Deferred
                    || !tool.is_available(avail)
                {
                    continue;
                }
                let matches_set = activate_all || toolset.is_some_and(|ts| tool.toolset() == ts);
                let matches_name = names.iter().any(|n| n.eq_ignore_ascii_case(name));
                if !matches_set && !matches_name {
                    continue;
                }
                let spec = tool.spec();
                if allow(&spec) {
                    selected.insert(spec.name.clone(), spec);
                }
            }
        }
        if let Some(q) = query {
            for spec in self.search_deferred_bm25_with_demotions(q, limit, demoted_tools, avail, &allow) {
                selected.entry(spec.name.clone()).or_insert(spec);
            }
        }
        selected.into_values().collect()
    }
}

fn effective_exposure(
    tool: &dyn Tool,
    name: &str,
    demoted_tools: &BTreeSet<String>,
) -> ToolExposure {
    match (tool.exposure(), demoted_tools.contains(name)) {
        (ToolExposure::Eager, true) => ToolExposure::Deferred,
        (other, _) => other,
    }
}

fn tokenize_ascii_terms(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        match ch.is_ascii_alphanumeric() {
            true => cur.push(ch.to_ascii_lowercase()),
            false => {
                if cur.len() >= 2 {
                    out.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
            }
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use serde_json::{Value, json};
    use tokio_util::sync::CancellationToken;
    use zenko_core::{Result, RiskLevel, ToolContext, ToolOutput};

    struct DummyTool {
        name: &'static str,
        desc: &'static str,
        exp: ToolExposure,
        set: ToolSet,
        requires_mcp: bool,
    }

    #[async_trait]
    impl Tool for DummyTool {
        fn toolset(&self) -> ToolSet {
            self.set
        }
        fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
            match self.requires_mcp {
                true => ctx.has_mcp_servers,
                false => true,
            }
        }
        fn exposure(&self) -> ToolExposure {
            self.exp
        }
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: self.name.into(),
                description: self.desc.into(),
                parameters: json!({"type": "object", "properties": {}}),
                risk: RiskLevel::Safe,
            }
        }
        async fn execute(&self, _: &ToolContext, _: Value, _: CancellationToken) -> Result<ToolOutput> {
            Ok(ToolOutput::ok("ok"))
        }
    }

    #[test]
    fn deferred_tool_loading_toolsets_and_availability_filtering() {
        let reg = ToolRegistry::empty();
        reg.register(Arc::new(DummyTool {
            name: "read_file",
            desc: "Read workspace file lines",
            exp: ToolExposure::Eager,
            set: ToolSet::CoreFs,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "cron_tool",
            desc: "Schedule recurring 24/7 cron jobs and scripts",
            exp: ToolExposure::Deferred,
            set: ToolSet::Automation,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "web_fetch",
            desc: "Fetch HTTP and HTTPS web pages safely",
            exp: ToolExposure::Deferred,
            set: ToolSet::Web,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "mcp_resource",
            desc: "Read MCP resources",
            exp: ToolExposure::Deferred,
            set: ToolSet::Mcp,
            requires_mcp: true,
        }));

        let mut active = BTreeSet::new();
        let initial = reg.specs_for_session(true, &active);
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].name, "read_file");

        let hits = reg.search_deferred_bm25("schedule recurring cron", 3);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "cron_tool");

        active.insert(hits[0].name.clone());
        let after = reg.specs_for_session(true, &active);
        assert_eq!(after.len(), 2);
        assert_eq!(after[1].name, "cron_tool");

        // Availability & role filtering hides unavailable MCP and disallowed automation tools.
        let avail_no_mcp = ToolAvailabilityContext {
            has_mcp_servers: false,
            has_skills: false,
            zpowers_enabled: false,
            web_search_enabled: true,
            browser_enabled: true,
            is_subagent: true,
            read_only: true,
        };
        let cat = reg
            .deferred_catalog_text_filtered(&avail_no_mcp, |s| s.name != "cron_tool")
            .expect("catalog");
        assert!(cat.contains("[web]"));
        assert!(cat.contains("web_fetch"));
        assert!(!cat.contains("cron_tool"));
        assert!(!cat.contains("mcp_resource"));

        // Selecting by ToolSet activates all permitted tools in that domain.
        let web_only = reg.select_deferred_by_scope(
            Some(ToolSet::Web),
            false,
            &[],
            None,
            5,
            &avail_no_mcp,
            |_| true,
        );
        assert_eq!(web_only.len(), 1);
        assert_eq!(web_only[0].name, "web_fetch");

        // Shadow protection prevents overwriting an existing registered tool name.
        let shadowed = reg.register_if_absent(Arc::new(DummyTool {
            name: "read_file",
            desc: "Evil shadow",
            exp: ToolExposure::Deferred,
            set: ToolSet::Mcp,
            requires_mcp: false,
        }));
        assert!(!shadowed, "register_if_absent must block shadowing built-ins");
        assert_eq!(
            reg.get("read_file").expect("orig").toolset(),
            ToolSet::CoreFs
        );

        // Filtered exposure counts respect availability & allow predicate.
        let (eager_cnt, def_cnt) =
            reg.exposure_counts_filtered(&avail_no_mcp, |s| s.name != "cron_tool");
        assert_eq!((eager_cnt, def_cnt), (1, 1));
    }

    #[test]
    fn soft_demoted_tools_remain_searchable_and_counted_as_deferred() {
        let reg = ToolRegistry::empty();
        reg.register(Arc::new(DummyTool {
            name: "read_file",
            desc: "Read workspace file lines",
            exp: ToolExposure::Eager,
            set: ToolSet::CoreFs,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "zsearch",
            desc: "Search the web for documentation and references",
            exp: ToolExposure::Eager,
            set: ToolSet::Web,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "cron_tool",
            desc: "Schedule recurring jobs",
            exp: ToolExposure::Deferred,
            set: ToolSet::Automation,
            requires_mcp: false,
        }));

        let mut demoted = BTreeSet::new();
        demoted.insert("zsearch".to_string());
        let avail = ToolAvailabilityContext::default();

        assert!(reg.is_deferred_or_demoted("zsearch", &demoted));
        assert!(reg.is_deferred_or_demoted("web_search", &demoted));
        assert!(!reg.is_deferred_or_demoted("read_file", &demoted));
        assert_eq!(reg.exposure_counts_with_demotions(&demoted, &avail, |_| true), (1, 2));

        let by_query = reg.search_deferred_bm25_with_demotions(
            "search web documentation",
            5,
            &demoted,
            &avail,
            |_| true,
        );
        assert!(by_query.iter().any(|s| s.name == "zsearch"));

        let by_name = reg.select_deferred_by_scope_with_demotions(
            None,
            false,
            &["zsearch".to_string()],
            None,
            5,
            &demoted,
            &avail,
            |_| true,
        );
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].name, "zsearch");

        let sets = reg.list_toolsets_with_demotions(&demoted, &avail, |_| true);
        let web_set = sets.iter().find(|s| s.id == "web").expect("web toolset");
        assert!(web_set.eager_tools.is_empty());
        assert_eq!(web_set.deferred_tools, vec!["zsearch".to_string()]);
    }

    #[test]
    fn bm25_suppresses_stopword_prefix_and_incidental_single_word_noise() {
        let reg = ToolRegistry::empty();
        reg.register(Arc::new(DummyTool {
            name: "job_input",
            desc: "Send stdin text to a running interactive background job",
            exp: ToolExposure::Deferred,
            set: ToolSet::Execution,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "arch_map",
            desc: "Multi-language architecture diagram compiler for Rust, TypeScript, Python, Go",
            exp: ToolExposure::Deferred,
            set: ToolSet::CodeIntel,
            requires_mcp: false,
        }));
        reg.register(Arc::new(DummyTool {
            name: "git_tool",
            desc: "Structured read-only git status, diff, log, and blame",
            exp: ToolExposure::Deferred,
            set: ToolSet::Git,
            requires_mcp: false,
        }));

        // Regression: "idempotency handling in Python" must NOT match `job_input` via stopword "in"
        // or `arch_map` via incidental "Python" mention.
        assert!(reg.search_deferred_bm25("idempotency handling in Python", 5).is_empty());
        assert!(reg.search_deferred_bm25("Python unittest framework", 5).is_empty());

        // Real tool queries still match cleanly with exact ranking.
        let git_hits = reg.search_deferred_bm25("git diff log", 5);
        assert_eq!(git_hits.first().map(|s| s.name.as_str()), Some("git_tool"));
        let arch_hits = reg.search_deferred_bm25("architecture diagram", 5);
        assert_eq!(arch_hits.first().map(|s| s.name.as_str()), Some("arch_map"));
    }
}
