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
pub mod desktop_gui;
pub mod doc_extract;
pub mod economy_tool;
pub mod fs_tools;
pub mod git;
pub mod glob;
pub mod goals;
pub mod host_tools;
pub mod html_md;
pub mod hybrid_search;
pub mod jail;
pub mod jargon_aligner;
pub mod jobs;
pub mod knowledge_graph_tool;
pub mod logic_lattice;
pub mod lsp;
pub mod mcp_client;
pub mod mcp_security;
pub mod memory_cron;
pub mod minimalism;
pub mod okf_tool;
pub mod orchestrator_tools;
pub mod outline;
pub mod polyglot;
pub mod pty;
pub mod read_cache;
pub mod refactor_tool;
pub mod research_vault_tool;
pub mod sandbox;
pub mod search;
pub mod service_brief;
pub mod shell;
pub mod skill_compile;
pub mod skill_eval_tool;
pub mod social_fastpath;
pub mod stack_graph;
pub mod struct_code;
pub mod tool_graph;
pub mod tool_health;
pub mod trigram;
pub mod tscg;
pub mod ui_greeting_tool;
pub mod utcp;
pub mod web;
pub mod web_search;
pub mod widgets;
pub mod workflow_tool;
pub mod zcraft_tool;
pub mod zcrawl;
pub mod zdata_tool;
pub mod zpowers_tool;
pub mod zsearch;
pub mod zstudio_tool;
#[cfg(test)]
mod search_bench;

use reqwest::Client;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use tokio::sync::Notify;
use zenko_core::{
    CLI_AGENT_REGISTRY, ContextBridge, EconomyBridge, GoalLoopBridge, HostEnvBridge, JobSupervisor,
    OrchestratorBridge, ResearchVaultConfig, SecretVault, SkillsConfig, SubagentBridge,
    TOOL_INVOKE_TOOL, TOOL_TOOL_SEARCH, Tool, ToolAvailabilityContext, ToolBatchBridge,
    ToolExposure, ToolSet, ToolSetSummary, ToolSpec, WebSearchConfig, WorkflowBridge,
    ZPowersBridge, find_toolset_descriptor,
};
use zenko_memory::{SnapshotManager, SqliteStore};

pub use hybrid_search::{
    GoldilocksSelectionMetrics, HybridSearchOverrides, ToolCatalogHealthFinding,
    ToolCatalogHealthKind, ToolCatalogHealthReport, compute_bits_over_random,
    shannon_decision_entropy,
};
pub use jargon_aligner::{JargonAligner, JargonOutcomeTrust};
pub use logic_lattice::{LogicLatticeEngine, ToolFeasibility, format_ready_frontier_banner};
pub use read_cache::{FileFingerprint, PrefetchSlotGuard, ReadCacheStats, WriteEpochReadCache};
pub use tool_graph::ToolTransitionGraph;
pub use tool_health::{ToolHealthState, ToolHealthTracker};
pub use tscg::{TscgCompiledTool, compile_tool_tscg, compile_tool_tscg_for_query, format_tool_search_tscg_doc};
pub use utcp::{UtcpClientManager, UtcpSyncSummary, UtcpToolBinding};

struct CachedSearchIndex {
    generation: u64,
    docs: HashMap<String, hybrid_search::IndexedToolDoc>,
    known_vocab: Arc<HashSet<String>>,
}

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
    registry_gen: AtomicU64,
    search_index: RwLock<Option<Arc<CachedSearchIndex>>>,
    viewed_skills: context_tools::ViewedSkillsTracker,
}

impl ToolRegistry {
    pub fn empty() -> Self {
        Self {
            tools: RwLock::new(BTreeMap::new()),
            registry_gen: AtomicU64::new(1),
            search_index: RwLock::new(None),
            viewed_skills: context_tools::ViewedSkillsTracker::default(),
        }
    }

    fn bump_generation(&self) {
        self.registry_gen.fetch_add(1, Ordering::Release);
    }

    fn snapshot_search_index(&self) -> Arc<CachedSearchIndex> {
        let current_gen = self.registry_gen.load(Ordering::Acquire);
        if let Ok(guard) = self.search_index.read()
            && let Some(ref cached) = *guard
            && cached.generation == current_gen
        {
            return Arc::clone(cached);
        }
        let mut docs = HashMap::new();
        let mut vocab = HashSet::new();
        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                let spec = tool.spec();
                let ts = find_toolset_descriptor(tool.toolset());
                let contract = tool.precondition_contract();
                let indexed = hybrid_search::build_indexed_tool_doc(
                    spec,
                    ts.slug,
                    ts.label,
                    (!contract.is_empty()).then_some(&contract),
                );
                for tok in &indexed.pos_tokens {
                    vocab.insert(tok.clone());
                }
                for stem in &indexed.pos_stems {
                    vocab.insert(stem.clone());
                }
                docs.insert(name.clone(), indexed);
            }
        }
        let built = Arc::new(CachedSearchIndex {
            generation: current_gen,
            docs,
            known_vocab: Arc::new(vocab),
        });
        if let Ok(mut guard) = self.search_index.write() {
            *guard = Some(Arc::clone(&built));
        }
        built
    }

    /// Returns the cached catalog vocabulary (tokens + stems across all registered tools)
    /// used by `JargonAligner` to detect OOV org jargon in O(1) without re-indexing.
    pub fn known_vocabulary(&self) -> Arc<HashSet<String>> {
        Arc::clone(&self.snapshot_search_index().known_vocab)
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
        reg.register(Arc::new(
            fs_tools::ReadFileTool::with_context_fs(store.clone(), deps.skills_cfg.clone())
                .with_viewed_tracker(reg.viewed_skills.clone()),
        ));
        reg.register(Arc::new(fs_tools::HashEditTool));
        reg.register(Arc::new(fs_tools::ApplyPatchTool));
        reg.register(Arc::new(fs_tools::WriteFileTool));
        reg.register(Arc::new(zcraft_tool::ZCraftTool::new()));
        reg.register(Arc::new(zstudio_tool::ZStudioTool::new()));
        reg.register(Arc::new(zdata_tool::ZDataTool::new()));
        reg.register(Arc::new(desktop_gui::DesktopGuiTool::new()));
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
        let widget_tool = match deps.vault {
            Some(ref vault) => widgets::WidgetTool::new().with_vault(vault.clone()),
            None => widgets::WidgetTool::new(),
        };
        reg.register(Arc::new(widget_tool));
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
        let skill_view = match deps.skills_cfg {
            Some(ref sc) => context_tools::SkillViewTool::with_skills_cfg(snapshots, sc.clone()),
            None => context_tools::SkillViewTool::new(snapshots),
        };
        reg.register(Arc::new(skill_view));
        for desc in CLI_AGENT_REGISTRY {
            reg.register(Arc::new(cli_agents::CliAgentTool::new(desc)));
        }
        if let Some(sup) = jobs {
            reg.register(Arc::new(jobs::JobTool::new(sup)));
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
    /// `zsearch_recall`), ZCrawl (`zcrawl`), ZBrowser (`zbrowser`), Research Vault, LSP, and
    /// MCP resource tools (`web_search` resolves transparently to `zsearch` via `TOOL_NAME_ALIASES`).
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
        self.register(Arc::new(
            zstudio_tool::ZStudioTool::new().with_browser(browser.clone()),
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
        let viewed_tracker = self.viewed_skills.clone();
        let known_tools_snapshot = Arc::new(RwLock::new(
            self.specs().into_iter().map(|s| s.name).collect::<Vec<_>>(),
        ));
        self.register(Arc::new(
            context_tools::SkillViewTool::with_skills_cfg(snapshots.clone(), skills_cfg.clone())
                .with_viewed_tracker(viewed_tracker.clone()),
        ));
        self.register(Arc::new(
            context_tools::SkillManageTool::new(
                snapshots.clone(),
                vault.clone(),
                skills_cfg.clone(),
            )
            .with_read_before_write(viewed_tracker)
            .with_known_tools(known_tools_snapshot),
        ));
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

    /// Registers the `zpowers` plan-first orchestration tool backed by `ZPowersBridge`.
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

    /// Registers Phase 5/5.5 async subagent orchestration tools (`spawn_agent`, `agent_control`,
    /// `agent_worktree`) backed by `SubagentBridge` (legacy `agent_list`/`agent_message`/
    /// `agent_wait`/`agent_kill` resolve transparently via `TOOL_ACTION_SHIMS`).
    pub fn register_subagent_tools(&self, bridge: Arc<dyn SubagentBridge>) {
        self.register(Arc::new(agents::SpawnAgentTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentControlTool::new(bridge.clone())));
        self.register(Arc::new(agents::AgentWorktreeTool::new(bridge)));
    }

    pub fn register(&self, tool: Arc<dyn Tool>) {
        let name = tool.spec().name;
        if let Ok(mut map) = self.tools.write() {
            map.insert(name, tool);
            self.bump_generation();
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
                    self.bump_generation();
                    true
                }
            },
            Err(_) => false,
        }
    }

    pub fn unregister_prefix(&self, prefix: &str) {
        if let Ok(mut map) = self.tools.write() {
            let before = map.len();
            map.retain(|k, _| !k.starts_with(prefix));
            if map.len() != before {
                self.bump_generation();
            }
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

/// Deterministic single-line brief extractor for `<deferred_tools>` (handles descriptions
/// with no early period and clamps safely on a UTF-8 char boundary).
fn compact_deferred_brief(desc: &str, max_chars: usize) -> String {
    let first_line = desc.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let sentence = first_line
        .split(". ")
        .next()
        .unwrap_or(first_line)
        .trim()
        .trim_end_matches('.');
    if sentence.chars().count() <= max_chars {
        return sentence.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = sentence.chars().take(keep).collect();
    if let Some(sp) = out.rfind(' ')
        && sp >= keep / 2
    {
        out.truncate(sp);
    }
    out.push('…');
    out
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
        self.deferred_catalog_text_with_options(demoted_tools, avail, false, allow)
    }

    /// Returns `true` when any whitespace/punctuation-delimited word in `text` directly names
    /// a registered tool (or canonical tool alias), guaranteeing zero-tool fast paths never blind
    /// an explicit tool request.
    pub fn prompt_mentions_registered_tool(&self, text: &str) -> bool {
        let Ok(map) = self.tools.read() else {
            return false;
        };
        let mut cur = String::new();
        for ch in text.chars().chain(std::iter::once(' ')) {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                cur.push(ch.to_ascii_lowercase());
            } else if !cur.is_empty() {
                let tok = std::mem::take(&mut cur);
                let canon = zenko_core::resolve_tool_name_alias(&tok);
                if map.contains_key(&tok) || map.contains_key(canon) {
                    return true;
                }
            }
        }
        false
    }

    /// Formats `<deferred_tools>` in either detailed mode (`compact_names_only = false`) or
    /// ultra-compact ToolSet-grouped name-only index mode (`compact_names_only = true`), which
    /// trims ~70% of Tier-2 catalog tokens while keeping every permitted tool discoverable via
    /// `tool_search` and 1-hop callable via `invoke_tool(tool, args)`.
    pub fn deferred_catalog_text_with_options<F>(
        &self,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        compact_names_only: bool,
        allow: F,
    ) -> Option<String>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut grouped: BTreeMap<ToolSet, Vec<String>> = BTreeMap::new();
        let mut mcp_by_server: BTreeMap<String, Vec<String>> = BTreeMap::new();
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
                let set = tool.toolset();
                let formatted = match compact_names_only {
                    true => name.clone(),
                    false => {
                        let brief = Self::compact_deferred_brief(
                            &spec.description,
                            zenko_core::DEFERRED_CATALOG_MAX_BRIEF_CHARS,
                        );
                        format!("  - `{name}`: {brief}")
                    }
                };
                match set == ToolSet::Mcp {
                    true => {
                        let server = extract_mcp_server_bucket(name);
                        mcp_by_server.entry(server).or_default().push(formatted);
                    }
                    false => grouped.entry(set).or_default().push(formatted),
                }
            }
        }
        // Fair round-robin MCP slot allocation across servers so one large MCP server never
        // starves other configured servers alphabetically.
        if !mcp_by_server.is_empty() {
            let cap = zenko_core::DEFERRED_CATALOG_MAX_MCP_TOOLS;
            let servers: Vec<String> = mcp_by_server.keys().cloned().collect();
            let mut cursors: BTreeMap<String, usize> =
                servers.iter().map(|s| (s.clone(), 0usize)).collect();
            let mut picked: Vec<String> = Vec::new();
            while picked.len() < cap {
                let mut advanced = false;
                for srv in &servers {
                    if picked.len() >= cap {
                        break;
                    }
                    let cur = cursors.get(srv).copied().unwrap_or(0);
                    if let Some(items) = mcp_by_server.get(srv)
                        && cur < items.len()
                    {
                        picked.push(items[cur].clone());
                        cursors.insert(srv.clone(), cur + 1);
                        advanced = true;
                    }
                }
                if !advanced {
                    break;
                }
            }
            let mut omitted_total: usize = 0;
            let mut omitted_servers: Vec<String> = Vec::new();
            for srv in &servers {
                let total_len = mcp_by_server.get(srv).map_or(0, Vec::len);
                let taken = cursors.get(srv).copied().unwrap_or(0);
                let rem = total_len.saturating_sub(taken);
                if rem > 0 {
                    omitted_total += rem;
                    omitted_servers.push(format!("{srv}(+{rem})"));
                }
            }
            if omitted_total > 0 {
                let srv_suffix = match omitted_servers.len() > 1 {
                    true => format!(" across {}", omitted_servers.join(", ")),
                    false => String::new(),
                };
                match compact_names_only {
                    true => picked.push(format!("+{omitted_total} more{srv_suffix}")),
                    false => picked.push(format!(
                        "  - ... (+{omitted_total} more MCP tools{srv_suffix}; discover via `{TOOL_TOOL_SEARCH}(toolset=\"mcp\", query=\"...\")`)"
                    )),
                }
            }
            grouped.insert(ToolSet::Mcp, picked);
        }
        if grouped.is_empty() {
            return None;
        }
        let mut sections = Vec::with_capacity(grouped.len());
        for (set, items) in grouped {
            let desc = find_toolset_descriptor(set);
            match compact_names_only {
                true => sections.push(format!("[{}] {}", desc.slug, items.join(", "))),
                false => sections.push(format!(
                    "[{}] {}\n{}",
                    desc.slug,
                    desc.label,
                    items.join("\n")
                )),
            }
        }
        let header = match compact_names_only {
            true => format!(
                "Deferred tools by ToolSet — call `{TOOL_TOOL_SEARCH}` for schemas or `{TOOL_INVOKE_TOOL}(tool, args)` / `batch_tools` to run directly with zero cache drift:"
            ),
            false => format!(
                "Additional specialized tools grouped by ToolSet (inspect schemas via `{TOOL_TOOL_SEARCH}` with `query`, `toolset`, or `names`; execute any listed tool via `{TOOL_INVOKE_TOOL}(tool, args)` or `batch_tools` to keep KV prompt cache 100% frozen):"
            ),
        };
        Some(format!(
            "<deferred_tools>\n{header}\n{}\n</deferred_tools>",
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
        let names = self.collect_permitted_tool_names(avail, allow);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        coerce::suggest_similar_tools(unknown_name, &refs, max_results)
    }

    fn collect_permitted_tool_names<F>(
        &self,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Vec<String>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.tools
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
            .unwrap_or_default()
    }

    /// Zero-retry unambiguous tool-name resolver for SLMs (`tool-lattice` canonicalization):
    /// 1. Case-insensitive exact match (`READ_FILE` -> `read_file`)
    /// 2. Separator normalization (`fs.read_file`, `read-file`, `mcp.orders.refund` <-> `_` / `__`)
    /// 3. Unique bare-suffix match (`refund_order` -> single `mcp__orders__refund_order`)
    /// 4. Unique Damerau-Levenshtein distance-1 typo auto-resolve (`raed_file` -> `read_file`)
    /// Returns `None` whenever a candidate is ambiguous (2+ matches) so safety is never compromised.
    pub fn resolve_unambiguous_permitted_tool<F>(
        &self,
        raw_name: &str,
        avail: &ToolAvailabilityContext,
        allow: F,
    ) -> Option<String>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let needle = raw_name.trim();
        if needle.is_empty() {
            return None;
        }
        let permitted = self.collect_permitted_tool_names(avail, allow);
        if permitted.is_empty() {
            return None;
        }
        // 1. Exact case-insensitive
        let ci_hits: Vec<&String> = permitted
            .iter()
            .filter(|n| n.eq_ignore_ascii_case(needle))
            .collect();
        if ci_hits.len() == 1 {
            return Some(ci_hits[0].clone());
        }

        // 2. Separator-normalized match (`.` / `-` / `:` -> `_`)
        let norm_sep = |s: &str| -> String {
            s.chars()
                .map(|c| match c {
                    '.' | '-' | ':' => '_',
                    other => other.to_ascii_lowercase(),
                })
                .collect()
        };
        let needle_norm = norm_sep(needle);
        let sep_hits: Vec<&String> = permitted
            .iter()
            .filter(|n| norm_sep(n) == needle_norm)
            .collect();
        if sep_hits.len() == 1 {
            return Some(sep_hits[0].clone());
        }

        // 3. Unique bare-suffix match (handles `fs.read_file` -> `read_file` AND `refund` -> `mcp__srv__refund`)
        let bare = |s: &str| -> String {
            s.rsplit("__")
                .next()
                .and_then(|p| p.rsplit('.').next())
                .unwrap_or(s)
                .to_ascii_lowercase()
        };
        let needle_bare = bare(needle);
        if needle_bare.len() >= 3 {
            let suffix_hits: Vec<&String> = permitted
                .iter()
                .filter(|n| bare(n) == needle_bare || n.eq_ignore_ascii_case(&needle_bare))
                .collect();
            if suffix_hits.len() == 1 {
                return Some(suffix_hits[0].clone());
            }
        }

        // 4. Unique Damerau-Levenshtein distance-1 typo auto-resolve (min len 4 to prevent short collisions)
        if needle_norm.len() >= 4 {
            let dist1_hits: Vec<&String> = permitted
                .iter()
                .filter(|n| damerau_levenshtein_is_one(&needle_norm, &n.to_ascii_lowercase()))
                .collect();
            if dist1_hits.len() == 1 {
                return Some(dist1_hits[0].clone());
            }
        }
        None
    }

    /// Proactive Pre-Turn Goldilocks Ready-Frontier selector over ALL permitted tools (both eager
    /// and deferred): ranks the top `limit` high-confidence (`>= min_score`) task-relevant tools
    /// for `user_query` in `<1 ms` so tight-window local SLMs receive the exact needed tools on
    /// Turn 1 without fragile 2-hop `tool_search -> invoke_tool` loops or false-positive bloat.
    #[allow(clippy::too_many_arguments)]
    pub fn select_local_frontier_tools<F>(
        &self,
        user_query: &str,
        limit: usize,
        min_score: f64,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
        world: &zenko_core::WorldState,
    ) -> zenko_core::ReadyFrontierReport
    where
        F: Fn(&ToolSpec) -> bool,
    {
        if limit == 0 || user_query.trim().is_empty() {
            return zenko_core::ReadyFrontierReport::default();
        }
        let index = self.snapshot_search_index();
        let eligible_names: Vec<String> = self
            .tools
            .read()
            .map(|map| {
                map.iter()
                    .filter(|(_, t)| t.is_available(avail))
                    .filter_map(|(name, _)| {
                        index
                            .docs
                            .get(name)
                            .filter(|doc| allow(&doc.spec))
                            .map(|_| name.clone())
                    })
                    .collect()
            })
            .unwrap_or_default();
        if eligible_names.is_empty() {
            return zenko_core::ReadyFrontierReport::default();
        }
        let candidate_docs: Vec<&hybrid_search::IndexedToolDoc> = eligible_names
            .iter()
            .filter_map(|n| index.docs.get(n))
            .collect();
        let (ranked, _) =
            hybrid_search::select_goldilocks_indexed_tools(user_query, &candidate_docs, limit, overrides);
        let primary_specs: Vec<ToolSpec> = ranked
            .into_iter()
            .filter(|(score, _)| *score >= min_score)
            .map(|(_, spec)| spec)
            .collect();
        self.project_frontier_from_primaries(primary_specs, avail, &allow, world)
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
        self.search_deferred_hybrid(
            query,
            limit,
            demoted_tools,
            avail,
            allow,
            &HybridSearchOverrides::default(),
        )
    }

    /// Full Jevons-invariant Goldilocks hybrid retrieval over permitted deferred & soft-demoted
    /// tools with runtime health circuit-breaker multipliers, verified org-jargon boosts, and
    /// co-invocation transition priors.
    pub fn search_deferred_hybrid<F>(
        &self,
        query: &str,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.search_deferred_goldilocks(query, limit, demoted_tools, avail, allow, overrides)
            .0
    }

    /// Like `search_deferred_hybrid`, also returning the submodular Goldilocks selection metrics
    /// (`intent_coverage`, `sibling_confusion`, `shannon_entropy_nats`, `objective_value`).
    pub fn search_deferred_goldilocks<F>(
        &self,
        query: &str,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
    ) -> (Vec<ToolSpec>, GoldilocksSelectionMetrics)
    where
        F: Fn(&ToolSpec) -> bool,
    {
        self.search_deferred_goldilocks_in_toolset(
            query,
            limit,
            None,
            demoted_tools,
            avail,
            allow,
            overrides,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn search_deferred_goldilocks_in_toolset<F>(
        &self,
        query: &str,
        limit: usize,
        toolset_filter: Option<ToolSet>,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
    ) -> (Vec<ToolSpec>, GoldilocksSelectionMetrics)
    where
        F: Fn(&ToolSpec) -> bool,
    {
        if limit == 0 {
            return (Vec::new(), GoldilocksSelectionMetrics::default());
        }
        let index = self.snapshot_search_index();
        let eligible_names: Vec<String> = self
            .tools
            .read()
            .map(|map| {
                map.iter()
                    .filter(|(name, t)| {
                        effective_exposure(t.as_ref(), name, demoted_tools) == ToolExposure::Deferred
                            && t.is_available(avail)
                            && toolset_filter.is_none_or(|ts| t.toolset() == ts)
                    })
                    .filter_map(|(name, _)| {
                        index
                            .docs
                            .get(name)
                            .filter(|doc| allow(&doc.spec))
                            .map(|_| name.clone())
                    })
                    .collect()
            })
            .unwrap_or_default();

        if eligible_names.is_empty() {
            return (Vec::new(), GoldilocksSelectionMetrics::default());
        }
        let candidate_docs: Vec<&hybrid_search::IndexedToolDoc> = eligible_names
            .iter()
            .filter_map(|n| index.docs.get(n))
            .collect();

        let (ranked, metrics) =
            hybrid_search::select_goldilocks_indexed_tools(query, &candidate_docs, limit, overrides);
        (ranked.into_iter().map(|(_, spec)| spec).collect(), metrics)
    }

    /// Deterministically audits all registered tools for pairwise sibling collisions (`>= 84%`
    /// 256-D hybrid embedding overlap) and retrieval "black-hole" descriptions.
    pub fn audit_catalog_health(&self) -> ToolCatalogHealthReport {
        let index = self.snapshot_search_index();
        let mut docs: Vec<&hybrid_search::IndexedToolDoc> = index.docs.values().collect();
        docs.sort_by(|a, b| a.spec.name.cmp(&b.spec.name));
        hybrid_search::audit_indexed_tools(&docs)
    }

    /// Raw Top-K hybrid baseline (without Goldilocks submodular stopping / confusion pruning),
    /// kept strictly for head-to-head A/B benchmarking in `search_bench`.
    #[cfg(test)]
    pub(crate) fn search_deferred_raw_topk<F>(
        &self,
        query: &str,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        if limit == 0 {
            return Vec::new();
        }
        let index = self.snapshot_search_index();
        let eligible_names: Vec<String> = self
            .tools
            .read()
            .map(|map| {
                map.iter()
                    .filter(|(name, t)| {
                        effective_exposure(t.as_ref(), name, demoted_tools) == ToolExposure::Deferred
                            && t.is_available(avail)
                    })
                    .filter_map(|(name, _)| {
                        index
                            .docs
                            .get(name)
                            .filter(|doc| allow(&doc.spec))
                            .map(|_| name.clone())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let candidate_docs: Vec<&hybrid_search::IndexedToolDoc> = eligible_names
            .iter()
            .filter_map(|n| index.docs.get(n))
            .collect();
        hybrid_search::rank_indexed_tools(query, &candidate_docs, limit, overrides)
            .into_iter()
            .map(|(_, spec)| spec)
            .collect()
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
        self.select_deferred_by_scope_with_overrides(
            toolset,
            activate_all,
            names,
            query,
            limit,
            demoted_tools,
            avail,
            allow,
            &HybridSearchOverrides::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn select_deferred_by_scope_with_overrides<F>(
        &self,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
    ) -> Vec<ToolSpec>
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let mut selected: Vec<ToolSpec> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let trimmed_query = query.map(str::trim).filter(|q| !q.is_empty());

        match (!names.is_empty(), trimmed_query, toolset, activate_all) {
            // 1. Explicit `names` provided (with or without `toolset` / `"all"`):
            //    Narrow strictly to requested names; if `query` is also given, fill up to `limit`.
            (true, opt_q, ts, _) => {
                if let Ok(map) = self.tools.read() {
                    for (name, tool) in map.iter() {
                        if effective_exposure(tool.as_ref(), name, demoted_tools)
                            != ToolExposure::Deferred
                            || !tool.is_available(avail)
                        {
                            continue;
                        }
                        let matches_name = names.iter().any(|n| {
                            let canon = zenko_core::resolve_tool_name_alias(n.trim());
                            n.eq_ignore_ascii_case(name) || canon.eq_ignore_ascii_case(name)
                        });
                        if !matches_name {
                            continue;
                        }
                        let spec = tool.spec();
                        if allow(&spec) && seen.insert(spec.name.clone()) {
                            selected.push(spec);
                        }
                    }
                }
                if let Some(q) = opt_q {
                    let remaining = limit.saturating_sub(selected.len());
                    if remaining > 0 {
                        let (hits, _) = self.search_deferred_goldilocks_in_toolset(
                            q,
                            remaining,
                            ts,
                            demoted_tools,
                            avail,
                            &allow,
                            overrides,
                        );
                        for spec in hits {
                            if seen.insert(spec.name.clone()) {
                                selected.push(spec);
                            }
                        }
                    }
                }
            }
            // 2. Semantic/BM25 `query` provided (`toolset: "all"` means search across ALL domains
            //    within `limit`, NEVER unconditionally activate every deferred tool in the registry).
            (false, Some(q), ts, _) => {
                let (hits, _) = self.search_deferred_goldilocks_in_toolset(
                    q,
                    limit,
                    ts,
                    demoted_tools,
                    avail,
                    &allow,
                    overrides,
                );
                selected = hits;
            }
            // 3. Domain browse only (`toolset: Some(ts)`, no `names`, no `query`):
            //    Activate permitted deferred tools in domain `ts`.
            (false, None, Some(ts), _) => {
                if let Ok(map) = self.tools.read() {
                    for (name, tool) in map.iter() {
                        if effective_exposure(tool.as_ref(), name, demoted_tools)
                            != ToolExposure::Deferred
                            || !tool.is_available(avail)
                            || tool.toolset() != ts
                        {
                            continue;
                        }
                        let spec = tool.spec();
                        if allow(&spec) && seen.insert(spec.name.clone()) {
                            selected.push(spec);
                        }
                    }
                }
                selected.sort_by(|a, b| a.name.cmp(&b.name));
            }
            // 4. Bare `toolset: "all"` with NO `names` and NO `query`:
            //    Deterministically bound to `limit` so it can never blow up prompt context with 40+ tools.
            (false, None, None, true) => {
                if let Ok(map) = self.tools.read() {
                    for (name, tool) in map.iter() {
                        if effective_exposure(tool.as_ref(), name, demoted_tools)
                            != ToolExposure::Deferred
                            || !tool.is_available(avail)
                        {
                            continue;
                        }
                        let spec = tool.spec();
                        if allow(&spec) && seen.insert(spec.name.clone()) {
                            selected.push(spec);
                        }
                    }
                }
                selected.sort_by(|a, b| a.name.cmp(&b.name));
                selected.truncate(limit);
            }
            // 5. Nothing specified -> empty
            (false, None, None, false) => {}
        }
        selected
    }

    /// Returns the declarative STRIPS/Horn precondition/effect contract for `name` (if registered).
    pub fn precondition_contract(&self, name: &str) -> zenko_core::ToolPreconditionContract {
        self.tools
            .read()
            .ok()
            .and_then(|map| map.get(name).map(|t| t.precondition_contract()))
            .unwrap_or_default()
    }

    /// Ready-Frontier deferred selector (`select_deferred_by_scope_with_overrides` + symbolic
    /// Horn-clause backward chaining + `WorldState` gating + Pink-Elephant Opacity):
    /// 1. Selects candidate deferred tools via Goldilocks hybrid retrieval / explicit scope.
    /// 2. Evaluates preconditions against `world` over ALL permitted tools (eager + deferred) so
    ///    zero-lexical-overlap prerequisites are deductively chained in topological order.
    /// 3. Masks `Blocked` (unsatisfiable) tools and projects the Dynamic Ready Frontier `F*(S*, W)`.
    #[allow(clippy::too_many_arguments)]
    pub fn select_deferred_with_frontier<F>(
        &self,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
        demoted_tools: &BTreeSet<String>,
        avail: &ToolAvailabilityContext,
        allow: F,
        overrides: &HybridSearchOverrides,
        world: &zenko_core::WorldState,
    ) -> zenko_core::ReadyFrontierReport
    where
        F: Fn(&ToolSpec) -> bool,
    {
        let primary_specs = self.select_deferred_by_scope_with_overrides(
            toolset,
            activate_all,
            names,
            query,
            limit,
            demoted_tools,
            avail,
            &allow,
            overrides,
        );
        self.project_frontier_from_primaries(primary_specs, avail, &allow, world)
    }

    fn project_frontier_from_primaries<F>(
        &self,
        primary_specs: Vec<ToolSpec>,
        avail: &ToolAvailabilityContext,
        allow: &F,
        world: &zenko_core::WorldState,
    ) -> zenko_core::ReadyFrontierReport
    where
        F: Fn(&ToolSpec) -> bool,
    {
        if primary_specs.is_empty() {
            return zenko_core::ReadyFrontierReport::default();
        }

        let mut all_contracts: BTreeMap<String, zenko_core::ToolPreconditionContract> =
            BTreeMap::new();
        let mut all_risks: BTreeMap<String, zenko_core::RiskLevel> = BTreeMap::new();
        let mut all_specs: HashMap<String, ToolSpec> = HashMap::new();
        let mut any_has_preconditions = false;

        if let Ok(map) = self.tools.read() {
            for (name, tool) in map.iter() {
                if !tool.is_available(avail) {
                    continue;
                }
                let spec = tool.spec();
                if !allow(&spec) {
                    continue;
                }
                let contract = tool.precondition_contract();
                if !contract.preconditions.is_empty() {
                    any_has_preconditions = true;
                }
                all_risks.insert(name.clone(), spec.risk);
                if !contract.is_empty() {
                    all_contracts.insert(name.clone(), contract);
                }
                all_specs.insert(name.clone(), spec);
            }
        }

        // Fast path: if no permitted tool declares preconditions, preserve zero-overhead order
        // while still forwarding any `[NOT:...]` anti-patterns / contracts for TSCG rendering.
        if !any_has_preconditions {
            let mut ready_contracts = BTreeMap::new();
            for spec in &primary_specs {
                if let Some(c) = all_contracts.get(&spec.name) {
                    ready_contracts.insert(spec.name.clone(), c.clone());
                }
            }
            return zenko_core::ReadyFrontierReport {
                ready_tools: primary_specs,
                contracts: ready_contracts,
                prerequisite_order: Vec::new(),
                locked_count: 0,
                completed_prereq_count: 0,
            };
        }

        let target_names: Vec<String> = primary_specs.iter().map(|s| s.name.clone()).collect();
        let engine = LogicLatticeEngine::default();
        let eval = engine.evaluate_targets(&target_names, &all_contracts, &all_risks, world);

        // Apply depth-decay ranking (`TOOL_LOGIC_DEPTH_DECAY^depth`) so immediately Ready tools
        // and shallower prerequisite chains lead over deeper multi-hop chains cleanly.
        let mut weighted_primaries: Vec<(f64, usize, ToolSpec)> = primary_specs
            .into_iter()
            .enumerate()
            .filter_map(|(orig_idx, spec)| {
                let feas = eval.get(&spec.name);
                if matches!(feas, Some(ToolFeasibility::Blocked { .. })) {
                    return None;
                }
                let depth = feas.map(ToolFeasibility::depth).unwrap_or(0);
                let decay = zenko_core::TOOL_LOGIC_DEPTH_DECAY.powi(depth as i32);
                Some((decay, orig_idx, spec))
            })
            .collect();
        weighted_primaries.sort_by(|a, b| {
            b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1))
        });

        let mut combined_specs: Vec<ToolSpec> = Vec::with_capacity(weighted_primaries.len() + 4);
        let mut seen: HashSet<String> = HashSet::new();
        let mut prereq_names: BTreeSet<String> = BTreeSet::new();

        for (_, _, spec) in weighted_primaries {
            match eval.get(&spec.name) {
                Some(ToolFeasibility::Blocked { .. }) => continue,
                Some(ToolFeasibility::Reachable {
                    prerequisite_chain, ..
                }) => {
                    for pre_name in prerequisite_chain {
                        prereq_names.insert(pre_name.clone());
                        if seen.insert(pre_name.clone())
                            && let Some(pre_spec) = all_specs.get(pre_name)
                        {
                            combined_specs.push(pre_spec.clone());
                        }
                    }
                    if seen.insert(spec.name.clone()) {
                        combined_specs.push(spec);
                    }
                }
                Some(ToolFeasibility::Ready) | None => {
                    if seen.insert(spec.name.clone()) {
                        combined_specs.push(spec);
                    }
                }
            }
        }

        LogicLatticeEngine::project_ready_frontier(
            combined_specs,
            &prereq_names,
            &all_contracts,
            world,
        )
    }
}

/// Fast O(n) exact test checking whether Damerau-Levenshtein edit distance between `a` and `b`
/// equals 1 (single substitution, insertion, deletion, or adjacent transposition).
fn damerau_levenshtein_is_one(a: &str, b: &str) -> bool {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let (la, lb) = (ab.len(), bb.len());
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let mut i = 0usize;
    while i < la && i < lb && ab[i] == bb[i] {
        i += 1;
    }
    if i == la && i == lb {
        return false;
    }
    match la.cmp(&lb) {
        std::cmp::Ordering::Equal => {
            // Single substitution OR single adjacent transposition
            if ab[i + 1..] == bb[i + 1..] {
                return true;
            }
            i + 1 < la && ab[i] == bb[i + 1] && ab[i + 1] == bb[i] && ab[i + 2..] == bb[i + 2..]
        }
        std::cmp::Ordering::Greater => ab[i + 1..] == bb[i..],
        std::cmp::Ordering::Less => ab[i..] == bb[i + 1..],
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

fn extract_mcp_server_bucket(tool_name: &str) -> String {
    tool_name
        .strip_prefix(zenko_core::MCP_TOOL_PREFIX)
        .and_then(|rest| rest.split("__").next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("mcp")
        .to_string()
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

        // Regression test (session 01MAKMQJAWKYZ3HX0THQWNWMRT): passing explicit `names`
        // together with a different `toolset` must narrow strictly to `names`, NOT OR-dump
        // every deferred tool from `toolset`.
        let narrowed = reg.select_deferred_by_scope_with_demotions(
            Some(ToolSet::Automation),
            false,
            &["zsearch".to_string()],
            None,
            5,
            &demoted,
            &avail,
            |_| true,
        );
        assert_eq!(narrowed.len(), 1);
        assert_eq!(narrowed[0].name, "zsearch");

        // Regression test (session 01MAM48DSE01FERF0Q28M68WDM): `toolset: "all"` (`activate_all = true`)
        // combined with `query` or `names` must NEVER dump all deferred tools unconditionally,
        // and bare `toolset: "all"` must respect `limit`.
        let all_with_query = reg.select_deferred_by_scope_with_demotions(
            None,
            true,
            &[],
            Some("schedule recurring jobs"),
            5,
            &demoted,
            &avail,
            |_| true,
        );
        assert_eq!(all_with_query.len(), 1);
        assert_eq!(all_with_query[0].name, "cron_tool");

        let all_with_names = reg.select_deferred_by_scope_with_demotions(
            None,
            true,
            &["zsearch".to_string()],
            None,
            5,
            &demoted,
            &avail,
            |_| true,
        );
        assert_eq!(all_with_names.len(), 1);
        assert_eq!(all_with_names[0].name, "zsearch");

        let scoped_query = reg.select_deferred_by_scope_with_demotions(
            Some(ToolSet::Web),
            false,
            &[],
            Some("schedule recurring jobs"),
            5,
            &demoted,
            &avail,
            |_| true,
        );
        assert!(
            scoped_query.is_empty(),
            "query scoped to Web must not return Automation tools: {:?}",
            scoped_query.iter().map(|s| &s.name).collect::<Vec<_>>()
        );

        let bare_all_capped = reg.select_deferred_by_scope_with_demotions(
            None,
            true,
            &[],
            None,
            1,
            &demoted,
            &avail,
            |_| true,
        );
        assert_eq!(bare_all_capped.len(), 1);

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

    #[test]
    fn deferred_catalog_caps_long_descriptions_and_large_mcp_fleets() {
        struct DynTool {
            name: String,
            desc: String,
            set: ToolSet,
        }
        #[async_trait::async_trait]
        impl Tool for DynTool {
            fn toolset(&self) -> ToolSet {
                self.set
            }
            fn exposure(&self) -> ToolExposure {
                ToolExposure::Deferred
            }
            fn spec(&self) -> ToolSpec {
                ToolSpec {
                    name: self.name.clone(),
                    description: self.desc.clone(),
                    parameters: serde_json::json!({ "type": "object", "properties": {} }),
                    risk: zenko_core::RiskLevel::Safe,
                }
            }
            async fn execute(
                &self,
                _ctx: &zenko_core::ToolContext,
                _args: serde_json::Value,
                _cancel: tokio_util::sync::CancellationToken,
            ) -> zenko_core::Result<zenko_core::ToolOutput> {
                Ok(zenko_core::ToolOutput::ok("ok"))
            }
        }

        let reg = ToolRegistry::empty();
        // Long description with NO period must still be bounded cleanly.
        let long_desc = "a ".repeat(200);
        reg.register(Arc::new(DynTool {
            name: "mcp__srv__tool_00".into(),
            desc: long_desc,
            set: ToolSet::Mcp,
        }));
        for i in 1..55 {
            reg.register(Arc::new(DynTool {
                name: format!("mcp__srv__tool_{i:02}"),
                desc: format!("Synthetic MCP tool number {i} for catalog capping check."),
                set: ToolSet::Mcp,
            }));
        }
        let avail = ToolAvailabilityContext::default();
        let catalog = reg
            .deferred_catalog_text_filtered(&avail, |_| true)
            .expect("catalog");
        assert!(
            catalog.contains("+15 more MCP tools"),
            "expected MCP cap overflow marker in catalog:\n{catalog}"
        );
        let first_line = catalog
            .lines()
            .find(|l| l.contains("`mcp__srv__tool_00`"))
            .expect("tool_00 line");
        assert!(
            first_line.len() <= zenko_core::DEFERRED_CATALOG_MAX_BRIEF_CHARS + 40,
            "unpunctuated description must be clamped (len={}): {first_line}",
            first_line.len()
        );

        let compact = reg
            .deferred_catalog_text_with_options(&BTreeSet::new(), &avail, true, |_| true)
            .expect("compact catalog");
        assert!(
            compact.contains("[mcp] mcp__srv__tool_00, mcp__srv__tool_01"),
            "compact catalog should group tool names inline per ToolSet:\n{compact}"
        );
        assert!(
            compact.contains("+15 more"),
            "compact catalog should preserve MCP overflow marker:\n{compact}"
        );
        assert!(
            compact.len() * 2 < catalog.len(),
            "compact name-only catalog ({} B) should be <50% of detailed catalog ({} B)",
            compact.len(),
            catalog.len()
        );
    }

    #[test]
    fn deferred_catalog_round_robins_multiple_mcp_servers_without_starvation() {
        struct DynMcpTool {
            name: String,
        }
        #[async_trait::async_trait]
        impl Tool for DynMcpTool {
            fn toolset(&self) -> ToolSet {
                ToolSet::Mcp
            }
            fn exposure(&self) -> ToolExposure {
                ToolExposure::Deferred
            }
            fn spec(&self) -> ToolSpec {
                ToolSpec {
                    name: self.name.clone(),
                    description: format!("MCP action {}", self.name),
                    parameters: serde_json::json!({ "type": "object", "properties": {} }),
                    risk: zenko_core::RiskLevel::Safe,
                }
            }
            async fn execute(
                &self,
                _ctx: &zenko_core::ToolContext,
                _args: serde_json::Value,
                _cancel: tokio_util::sync::CancellationToken,
            ) -> zenko_core::Result<zenko_core::ToolOutput> {
                Ok(zenko_core::ToolOutput::ok("ok"))
            }
        }

        let reg = ToolRegistry::empty();
        // Server `alpha` has 45 tools (> cap of 40) while `github` and `zendesk` have 5 each.
        // Round-robin allocation MUST prevent `alpha` from starving `github` or `zendesk`.
        for i in 0..45 {
            reg.register(Arc::new(DynMcpTool {
                name: format!("mcp__alpha__tool_{i:02}"),
            }));
        }
        for i in 0..5 {
            reg.register(Arc::new(DynMcpTool {
                name: format!("mcp__github__tool_{i:02}"),
            }));
            reg.register(Arc::new(DynMcpTool {
                name: format!("mcp__zendesk__tool_{i:02}"),
            }));
        }

        let avail = ToolAvailabilityContext::default();
        let catalog = reg
            .deferred_catalog_text_filtered(&avail, |_| true)
            .expect("catalog");
        assert!(
            catalog.contains("`mcp__zendesk__tool_00`") && catalog.contains("`mcp__zendesk__tool_04`"),
            "all 5 zendesk tools must appear without alphabetical starvation:\n{catalog}"
        );
        assert!(
            catalog.contains("`mcp__github__tool_00`") && catalog.contains("`mcp__github__tool_04`"),
            "all 5 github tools must appear without alphabetical starvation:\n{catalog}"
        );
        assert!(
            catalog.contains("+15 more MCP tools"),
            "overflow count must equal 55 - 40 = 15:\n{catalog}"
        );

        // Register a second oversized server (`beta`, 30 tools) so multiple servers overflow
        // and verify per-server breakdown suffix appears cleanly.
        for i in 0..30 {
            reg.register(Arc::new(DynMcpTool {
                name: format!("mcp__beta__tool_{i:02}"),
            }));
        }
        let multi_overflow = reg
            .deferred_catalog_text_filtered(&avail, |_| true)
            .expect("multi overflow");
        assert!(
            multi_overflow.contains("across alpha(+") && multi_overflow.contains("beta(+"),
            "multi-server overflow must list per-server remainder counts:\n{multi_overflow}"
        );
    }

    #[test]
    fn resolve_unambiguous_permitted_tool_heals_ci_sep_suffix_and_typo_but_blocks_ambiguity() {
        let reg = ToolRegistry::empty();
        for name in [
            "read_file",
            "write_file",
            "mcp__orders__refund_order",
            "mcp__alpha__get_item",
            "mcp__beta__get_item",
        ] {
            reg.register(Arc::new(DummyTool {
                name,
                desc: "dummy",
                exp: ToolExposure::Deferred,
                set: ToolSet::CoreFs,
                requires_mcp: false,
            }));
        }
        let avail = ToolAvailabilityContext::default();
        assert_eq!(
            reg.resolve_unambiguous_permitted_tool("READ_FILE", &avail, |_| true),
            Some("read_file".to_string())
        );
        assert_eq!(
            reg.resolve_unambiguous_permitted_tool("fs.read_file", &avail, |_| true),
            Some("read_file".to_string())
        );
        assert_eq!(
            reg.resolve_unambiguous_permitted_tool("refund_order", &avail, |_| true),
            Some("mcp__orders__refund_order".to_string())
        );
        assert_eq!(
            reg.resolve_unambiguous_permitted_tool("raed_file", &avail, |_| true),
            Some("read_file".to_string())
        );
        // Ambiguous bare suffix across two servers MUST return None (never guess!)
        assert_eq!(
            reg.resolve_unambiguous_permitted_tool("get_item", &avail, |_| true),
            None
        );
    }
}
