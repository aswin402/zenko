# Changelog

All notable changes to **Zenko** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.312] - 2026-12-26

Shipped **LATTICE Wave A — Lossless Multimodal Tiering, Ski-Rental Thinking Control, Self-Healing Loop Detour Folding & Context Pinning/Reset** (100% pure Rust, zero new crates, zero regex, zero production `.unwrap()`).

### Cache-Safe Lossless Multimodal Tiering & Marathon-Thinking Offload (`crates/zenko-runtime/src/{artifacts,compaction,runtime/turn}.rs`, `crates/zenko-providers/src/dialect.rs`)
- **Lossless `MediaFrame` Archival (`persist_media_artifact_sync`):** Stage-A quantized cuts now persist historical image attachments once content-addressed under `artifact:<session>/media_<sha16>.<ext>` (`0600`) and replace raw base64 payloads with compact reloadable Zone-1 stubs (`[zenko_media_stub ... ref=artifact:...]`) plus a Tier-3 `<active_visual_frame>` pointer — preserving Zone-1 KV prefixes with zero data loss.
- **Lossless Marathon-Thinking Offload & Ski-Rental `clear_thinking`:** Aborted runaway reasoning traces are now archived verbatim via `persist_raw_ccr_artifact` instead of lossy 600-char truncation; added `evaluate_clear_thinking_breakeven` / `apply_amortized_clear_thinking` to clear completed historical `reasoning_content` for free when piggybacked on a Stage-A/B cut or strictly when cached-reasoning rent exceeds suffix recompute cost, and scoped Z.ai GLM `thinking` emission cleanly to thinking-capable GLM models or explicit `reasoning_effort`.

### Agent-R Detour Folding, Zero-Duplication Host Backstops & Transcription Drift Guard (`crates/zenko-runtime/src/{compaction,orchestrator/guard,runtime/turn}.rs`)
- **Agent-R `lowest_clean_ancestor` Detour Fold (`fold_failed_loop_detour`):** On verified circuit-breaker pivots, collapses poisoned trailing failing tool outputs (`>= 3` consecutive errors) into protocol-safe stubs preserving distinct error signatures so the model pivots cleanly without repeating failed attempts or breaking `tool_call_id` wire pairing.
- **Zero-Duplication Host Backstops (`is_user_ask_live_in_messages`):** Re-injects `<pending_user_ask_backstop>` into Tier-3 strictly when compaction or a Markov reset removed the active user prompt from Zone 1 (zero duplicate tokens while still visible).
- **GLM / SLM Dropped-Prefix Transcription Drift (`detect_transcription_prefix_drift`):** Zero-regex detector catching failed `shell_exec` calls that dropped a `cd <dir>` prefix planned in the assistant's own reasoning.

### `PinWithLease`, Zero-LLM `TriggerMarkovReset` & Universal `ExportHandoffPacket` (`crates/zenko-core/src/{constants,types,traits}.rs`, `crates/zenko-runtime/src/runtime/{mod,bridges,turn}.rs`, `crates/zenko-tools/src/context_tools.rs`)
- **Turn-Bounded `PinWithLease` (`ContextPinRegistry`):** Saturating refcounted context pins with automatic turn-TTL expiry (`context_inspect(action="pin"|"unpin"|"list_pins")`), merged directly into Stage-A eviction protection.
- **Zero-LLM Markovian Horizon Reset (`context_inspect(action="markov_reset")`):** Deterministic IterResearch `[MARKOV_STATE_CAPSULE]` checkpoint preserving goal, `CompactionFileLedger`, active pins, verified fix lessons, open tasks, and recent error signatures with zero LLM API calls.
- **Universal `ExportHandoffPacket` (`context_inspect(action="handoff")`):** Structured Markdown + JSON handoff packet available across all main sessions and subagents independent of `zpowers` mode.

## [0.1.311] - 2026-12-26

Fixed a cross-provider model-sync bug where switching providers (for example from a local `llama_cpp` model to ChatGPT / `openai_codex` `gpt-6.2-sol`) left stale `session.model_override` values shadowing the active provider's model in the Chatbox UI and outgoing turns.

### Backend & SQLite Provider/Model Reconciliation (`crates/zenko-memory/src/sqlite/sessions.rs`, `crates/zenko-runtime/src/{orchestrator/router,runtime/mod,runtime/turn}.rs`, `crates/zenko-webui/src/api/{auth,local_runtimes,sessions,setup_gateways}.rs`)
- **Clear Stale Session Overrides on Provider/Default Switches:** Added `SqliteStore::clear_session_model_overrides` and invoked it whenever provider or default lead model changes via `POST /api/setup`, `PATCH /api/sessions/{id}` (on cross-provider switch), or `POST /api/local-runtimes/{id}/start`.
- **Self-Healing Runtime & Bootstrap Sanitization:** Added zero-hardcoding `is_model_override_foreign_to_active_provider` and `sanitize_session_model_override` in `orchestrator/router.rs` so stale local launcher IDs, `.gguf` artifacts, or models absent from the active provider's live catalog are automatically rejected and self-healed in SQLite on `/api/bootstrap`, `/api/sessions/{id}`, and turn execution.

### Chatbox UI Active-Model Resolution & Temporary Chat Sync (`webui/src/App.tsx`)
- **Provider-Aware Active Model Resolver (`resolveEffectiveActiveModel`):** Rejects foreign local runtime IDs, `.gguf` paths on cloud providers, and stale overrides absent from the active provider's catalog while tracking `modelsProvider` so `ModelPicker`'s internal cache never caches models from a previous provider during transitions.
- **Clean New-Session Inheritance & Temporary Chat Updates:** Stopped stamping redundant `model_override` onto brand-new chats when matching `config.provider.lead_model`, and fixed `onSelectProviderModel` to update `temporarySession` alongside `sessions` while clearing stale overrides on sibling sessions on provider switch.

## [0.1.310] - 2026-12-26

Shipped **Tool-Lattice Wave 3 — Zero-Proxy Protocols, Speed & Observability** (100% pure Rust, zero new external crates, zero regex, zero production `.unwrap()`): native proxy-free UTCP discovery & direct execution with shared `TP1`–`TP4` poisoning/rug-pull pinning, dynamic ready-frontier `batch_tools` DAG scheduling with `.len()` projection, path-aware Markov speculative prefetch, and a zero-dependency OpenTelemetry OTLP/HTTP JSON trace exporter with W3C `traceparent` propagation.

### Native Proxy-Free UTCP Discovery & Direct Executor (`crates/zenko-core/src/{constants,config}.rs`, `crates/zenko-tools/src/{utcp,lib}.rs`, `crates/zenko-runtime/src/runtime/mod.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`)
- **Direct UTCP Manuals (`UtcpClientManager`):** Discovers `/.well-known/utcp` JSON manuals and invokes HTTP REST endpoints (RFC 3986 path/query parameter encoding, Vault secret header injection, W3C `traceparent` propagation) and opt-in local CLI templates (`allow_cli_templates = false` fail-closed default) directly from Zenko with zero MCP wrapper processes or extra daemon RAM.
- **Shared `TP1`–`TP4` Poisoning & Atomic Rug-Pull Revocation:** Reuses `mcp_security.rs` + SQLite `mcp_tool_pins` (`utcp:<source>`) to block prompt-hijacking / Unicode-deception / schema-drift tools and atomically revokes drifted routes via `registry.unregister_prefix` on hot-resync (`GET /api/utcp`, `POST /api/utcp/resync`), with SQLite `kv_state` cold-boot hydration.

### Dynamic Ready-Frontier `batch_tools` DAG & Path-Aware Markov Prefetch (`crates/zenko-tools/src/batch.rs`, `crates/zenko-runtime/src/{runtime/bridges,tool_router}.rs`)
- **Zero-Barrier `JoinSet` DAG Scheduler:** Replaced synchronous topological level-barriers in `RuntimeBatchBridge::execute_batch` with an event-driven ready-frontier `JoinSet` scheduler powered by `compute_batch_dag_deps`, dispatching any dependent step the instant its own `${var}` producers finish while preserving 3-state lock algebra (`Shared` / disjoint `Keyed` / exclusive `Global`) and adding `${var.len}` / `${var.len()}` projection.
- **Path-Aware Markov Speculative Prefetch (`extract_prefetch_paths_from_search_output`):** Extracts up to 2 verified, non-sensitive, existing workspace-relative paths from `code_search`/`glob_find`/`list_dir` outputs to pre-warm `read_file` directly into `WriteEpochReadCache` under all 6 speculative safety invariants + `write_epoch` ABA guard.

### Zero-Dependency OpenTelemetry OTLP/HTTP JSON Traces (`crates/zenko-core/src/{otlp,config,lib}.rs`, `crates/zenko-runtime/src/{runtime/mod,tool_router,agents}.rs`, `crates/zenko-webui/src/{daemon,lib,api/memory_skills_automation}.rs`)
- **Proto3-JSON `OtlpTraceCollector` + W3C `traceparent`:** Emits compliant `resourceSpans[].scopeSpans[].spans[]` payloads accepted by Jaeger, Grafana Tempo, OTel Collector, Phoenix, and Langfuse across `zenko.tool_exec`, `zenko.ifc_block`, `zenko.policy_deny`, and `zenko.subagent_spawn` spans, with non-blocking batch auto-flush, graceful shutdown flush in `daemon.rs`, and `GET /api/traces` / `POST /api/traces/flush`.

## [0.1.309] - 2026-12-26

Shipped **Tool-Lattice Wave 2 — Security & Multi-Agent Hardening** (100% pure Rust, zero new external crates, zero regex, zero production `.unwrap()`): value-level opaque IFC handles (`$ref_N` / `$child_<role>_<N>`), bounded recursive nested-JSON `ResourceScope` inspection, tamper-evident SHA-256 hash-chained `security_audit.jsonl`, vault-keyed HMAC + session/TTL-bound HITL capability tickets, and restart-proof SQLite-persisted subagent `MiniScope` with cross-agent IFC taint conservation.

### Value-Level Opaque IFC Handles & Recursive `ResourceScope` (`crates/zenko-core/src/{constants,security,resource_scope}.rs`, `crates/zenko-runtime/src/{runtime/mod,tool_router}.rs`)
- **`SessionIfcHandles` (`IfcLabel` Product Lattice):** Added bounded per-session opaque handle tracking (`$ref_N`, `$child_<role>_<N>`) folding `(Confidentiality::join, Integrity::meet)` strictly along actual argument references, hard-denying Secret-handle outbound egress (`IfcBlocked`) and forcing HITL confirmation when untrusted opaque handles reach sensitive sinks.
- **Recursive Nested-JSON `ResourceScope` Confinement:** Upgraded `extract_candidate_paths` and `extract_candidate_urls` to walk nested JSON objects/arrays deterministically (`<= 8` depth / `512` nodes), catching path-traversal and disallowed-domain escapes inside deeply nested MCP tool payloads.

### Tamper-Evident SHA-256 Hash-Chained Audit Log & Signed Scoped HITL Tickets (`crates/zenko-core/src/{audit_chain,approval,types}.rs`, `crates/zenko-memory/src/sqlite/approvals_gateways.rs`, `crates/zenko-runtime/src/tool_router.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `crates/zenko-cli/src/commands/audit.rs`)
- **`SecurityAuditLog` (`<data_dir>/security_audit.jsonl`):** Appends canonical JSONL entries linked by `sha256("{seq}|{prev_hash}|{canonical_event_json}")` across `PolicyDenied`, `IfcBlocked`, `MemoryShieldBlocked`, `PreconditionBlocked`, `ApprovalRequested`/`Consumed`/`Rejected`, and `SubagentSpawned`/`Completed`, seamlessly resuming sequence/head hash across restarts and exposing `O(N)` tamper verification at `GET /api/audit/chain` and inside `zenko audit`.
- **Vault-Keyed HMAC + Session/TTL HITL Tickets:** Added `compute_approval_ticket_mac` / `verify_approval_ticket_mac` (RFC 2104 HMAC-SHA256 using local Vault key or dedicated `hitl_approval_signing_key_v1`) and `consume_approval_ticket_strict` enforcing session ownership (`SessionMismatch`), post-approval 15-minute TTL (`Expired`), and single-use atomic consumption.

### Restart-Proof Subagent `MiniScope` & Cross-Agent IFC Conservation (`crates/zenko-runtime/src/agents.rs`)
- **Persistent Subagent `MiniScope`:** Serializes narrowed `SubagentLaunchScope` (`custom_tool_subset`, `resource_scope`, `custom_read_only`, `custom_directive`) to SQLite `kv_state` (`subagent_scope_v1:<id>`) and rehydrates on `resume_subagent` after daemon restarts so child capability bounds can never widen on reload.
- **Cross-Agent IFC Watermark Conservation:** Stamps completed child results into the parent's `SessionIfcHandles` under `$child_<role>_<N>` carrying the child's monotonic confidentiality + integrity watermark and propagates confidentiality/untrusted taint upward so subagents cannot launder secrets or untrusted outputs into a clean parent.

## [0.1.308] - 2026-12-26

Shipped **Tool-Lattice Wave 1 — SLM & Retrieval Leap** (100% pure Rust, zero new external crates, zero regex, zero production `.unwrap()`): symbolic `WorldState` precondition lattice + Horn-clause backward chaining + Pink-Elephant Ready-Frontier gating, compact TSCG deferred wire compiler, safety-stratified numeric range enforcement, Jevons-invariant submodular upfront knapsack, and online diagonal triplet metric-learning alignment with SQLite persistence.

### Symbolic `WorldState` Precondition Lattice & Ready-Frontier Gating (`crates/zenko-core/src/{constants,types,traits}.rs`, `crates/zenko-tools/src/{logic_lattice,mcp_client,lib,context_tools}.rs`, `crates/zenko-runtime/src/{runtime/mod,runtime/bridges,tool_router}.rs`)
- **STRIPS/Horn Precondition Engine (`LogicLatticeEngine`):** Added `ToolPreconditionContract` (`preconditions`, `add_effects`, `del_effects`, `anti_patterns`, `synthetic_queries`) on `Tool::precondition_contract`, live MCP `_meta.tool_lattice` ingestion in `mcp_client.rs`, and session-scoped `WorldState` predicate tracking on `SessionControl` (including automatic `skill:<slug>:loaded` predicates synced with `skill_view` and Stage-B compaction).
- **Dynamic Ready-Frontier & Pink-Elephant Opacity (`select_deferred_with_frontier`):** Deductively backward-chains zero-lexical-overlap prerequisites up to depth 3 with cycle detection, prunes unsatisfiable (`Blocked`) tools and completed prerequisites, enforces structural precondition checks in `tool_router.rs`, and reports locked downstream tools strictly as an opaque step count (`WORKFLOW PROGRESS: N downstream step(s) will unlock automatically...`) — never leaking locked tool names into prose.

### Compact TSCG Wire Grammar, Safety-Stratified Validation & Jevons Upfront Knapsack (`crates/zenko-tools/src/{tscg,coerce,context_tools}.rs`, `crates/zenko-runtime/src/adaptive_loop.rs`)
- **TSCG Deferred Wire Compiler (`tscg.rs`):** Deterministic single-line tool signatures (`tool(req:str,opt?:int[1..100]=10) [safe] # desc [PRE:...] [NOT:...]`) wired into `tool_search`, cutting deferred schema tokens by ~55–65% while surfacing `[PRE:]` and `[NOT:]` hints directly.
- **Safety-Stratified Numeric Range Guard (`coerce.rs`):** Enforced JSON Schema `minimum`/`maximum`/`exclusiveMinimum`/`exclusiveMaximum` checks in `validate_tool_arguments_for_invocation` after `coerce_and_repair_args_for_tool` soft-clamps optional read-only params — auto-recovering benign read-only overflows while strictly rejecting required or mutating/financial out-of-range inputs.
- **Jevons-Invariant Submodular Upfront Knapsack (`adaptive_loop.rs`):** Upgraded `compute_knapsack_tool_demotions_with_usage` with Jevons cognitive cardinality tax (`TOOL_KNAPSACK_JEVONS_CARD_PENALTY`), 256-D pairwise sibling-confusion penalties, and excess Shannon decision entropy damping.

### Online Diagonal Triplet Metric-Learning Alignment (`crates/zenko-tools/src/{jargon_aligner,hybrid_search}.rs`, `crates/zenko-runtime/src/{runtime/mod,tool_router}.rs`)
- **Triplet-Hinge Metric Learning + OOV-IDF Dominance:** Upgraded `JargonAligner` with diagonal Mahalanobis metric weights (`w ∈ [0.5, 2.5]^256`), closed-form triplet-hinge pull/repel updates against unselected search siblings (`hard_negatives`), verified failure centroid repulsion, OOV-IDF dominance (`<= 0.94`), symmetric hard-negative suppression (`>= -0.32`) wired into `hybrid_search.rs`, and durable JSON state persistence in SQLite `kv_state` (`tool_jargon_metric_state_v1`).

## [0.1.307] - 2026-12-26

Native **Local Model Runtime Supervisor** for `llama_cpp`, `ollama`, and `custom` local providers — eliminating manual terminal server management with 24/7 always-on readiness by default, optional user-configured idle unloading, automatic process-group switching, and WebUI/Desktop launcher management.

### Local Model Runtime Supervisor (`crates/zenko-core/src/{constants,config}.rs`, `crates/zenko-runtime/src/{local_runtime,runtime/mod,runtime/turn}.rs`, `crates/zenko-webui/src/daemon.rs`, `crates/zenko-cli/src/commands/ask_chat.rs`)
- **Declarative `[[provider.local_runtimes]]` Config:** Users define per-model startup commands or multi-line scripts (e.g. `lfm3 server 8080`, `llama-server ...`, `ollama serve`), loopback `base_url`, optional `model_id`, `working_dir`, `health_path`, `startup_timeout_secs`, `stop_on_switch`, and optional `idle_unload_secs` (`0` = 24/7 always-on default for autonomous operation).
- **Deterministic Process-Group Supervision & Safe Switching:** `LocalRuntimeSupervisor` serializes transitions, cleanly terminates any previously Zenko-managed server process group (`SIGTERM` -> grace -> `SIGKILL` + TCP port-release verification) before launching a newly selected local model or switching to a cloud provider, injects `~/.local/bin` into `PATH` for desktop launches, captures a bounded 200-line stdout/stderr log ring, polls `/health` + `/v1/models`, and hydrates live `/props` `n_ctx`.
- **Non-Destructive External Server Attachment & Loopback Security Boundary:** Safely attaches (`Attached`, `managed: false`) to already-running user servers without ever killing unmanaged PIDs, enforces strict deterministic loopback URL validation (`127.0.0.1` / `localhost` / `[::1]`), and exposes launcher editing exclusively on human Settings/API paths (never to AI agent tools).
- **24/7 Boot Warmup & Clean Shutdown:** `zenko web` and `zenko-desktop` automatically boot the active configured local launcher on startup, run the optional idle-unload reaper (no-op when `idle_unload_secs == 0`), and terminate Zenko-managed local servers cleanly on daemon or standalone CLI exit.

### WebUI & Desktop Local Launcher Controls (`crates/zenko-webui/src/api/{local_runtimes,auth,sessions,setup_gateways}.rs`, `webui/src/components/views/{LocalRuntimesSection,ProvidersSettingsPanel}.tsx`, `webui/src/components/chat/ModelPicker.tsx`, `webui/src/App.tsx`)
- **Human-Only Local Launcher API:** Added `GET/POST /api/local-runtimes`, `POST /api/local-runtimes/{id}/start`, `POST /api/local-runtimes/stop`, `DELETE /api/local-runtimes/{id}`, plus `local_runtime` status hydration in `/api/bootstrap`, `/api/sessions/{id}`, and `/api/setup`, and merged stopped local launchers into `/api/models` so every configured local model remains selectable in the Chat `ModelPicker`.
- **60/30/10 Providers Settings Panel:** Added `LocalRuntimesSection` inside Settings -> Providers whenever `llama.cpp`, `Ollama`, or `Custom` is selected, supporting add/edit/delete, Start & Use, Stop/Detach, live runtime status + PID, collapsible process log tail, and the `Always on (24/7)` / optional idle-unload selector.

## [0.1.306] - 2026-12-26

Unified native LLM & SLM runtime hardening, first-class `llama.cpp` provider support, and empirical KV-cache / schema / search bugfixes verified live against local `LFM3-1.7B` (`ik_llama.cpp`) with zero SLM-vs-LLM branching, zero hardcoding, and zero regex.

### First-Class `llama.cpp` Provider & Live `/props` Auto-Discovery (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-providers/src/{discovery,dialect}.rs`, `crates/zenko-runtime/src/runtime/turn.rs`, `webui/src/components/views/ProviderLogo.tsx`)
- **Declarative `llama_cpp` Provider:** Added native `llama.cpp (Local)` (`http://127.0.0.1:8080/v1`, `is_local_free: true`, `requires_api_key: false`, native prompt caching & structured output) to `PROVIDER_REGISTRY` with a monochrome theme-adaptive geometric SVG brand mark in WebUI/Desktop Settings.
- **Live `/props` Context Window & Capability Hydration:** `discovery.rs` now parses `/v1/models` `owned_by == "llamacpp"` and `meta.n_ctx_train` and probes `GET /props` (`default_generation_settings.n_ctx`, `model_name`, chat-template tool/thinking markers), preferring the true running KV context length over training context and auto-hydrating on cold local turns in `<5 ms`.

### Grammar-Constrained Tool Schema, Self-Recall, Multi-Turn KV Cache & Cold Search Fixes (`crates/zenko-providers/src/schema.rs`, `crates/zenko-tools/src/{batch,coerce,trigram}.rs`, `crates/zenko-memory/src/{context_fs,snapshot,sqlite/sessions}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/mod,runtime/turn}.rs`)
- **Nested Freeform Object GBNF / XGrammar Fix:** Stopped `sanitize_tool_parameters` from emitting empty `"properties": {}` on nested freeform object nodes (`invoke_tool.args`, `batch_tools.calls[].args`, etc.), emitting `"additionalProperties": true` instead (while preserving root `depth == 0` empty `"properties": {}` and Gemini strict placeholders) and requiring `["tool", "args"]` on `invoke_tool` — fixing 0% -> 100% deferred tool invocation on GBNF/XGrammar servers (`llama.cpp`, vLLM, SGLang) and wrapping deferred validation error examples in `invoke_tool(...)`.
- **Self-Session Recall Exclusion:** Added `hierarchical_retrieve_for_session` passing `exclude_session_id` into `SessionSearchFilter` and URI guards so a live turn never poisons its own `<recalled_context>` with a circular self-reference to the user message just persisted in SQLite.
- **SQLite-Persisted Anchored Reminders:** Persisted session anchored `<system_reminder>` blocks under `kv_state` (`anchored_reminders_v1:<session_id>`, cleaned on session delete/clear) so multi-turn histories remain bit-for-bit prefix-frozen across CLI invocations and daemon restarts (**53% -> 97.5% KV cache hit**, **47.0s -> 4.37s** follow-up latency on local `LFM3-1.7B`).
- **Non-Blocking Cold `code_search` Trigram Warmup:** Cold workspaces now execute the first `code_search` immediately via streaming `grep_searcher` with early exit while warming the trigram inverted index on a deduplicated background thread (**7,839 ms -> 12 ms**, 653× faster cold search).
- **Unified Prompt Deduplication & Conversational Fast-Path:** Deduplicated overlapping Tier-1/Tier-2 policy directives (~2,174 prompt tokens saved on every tool turn across all models), tightened oversized deferred tool schema dumps in `tool_search`, and added `WorkspaceSnapshot::compose_conversational_prompt` for zero-tool greeting/chat fast-path turns (**5,676 -> 454 prompt tokens**, **-92%**, **40.9s -> 9.89s**).

## [0.1.305] - 2026-12-26

Shipped **Wave 6 Stratified Datalog, VF2 Subgraph Motifs, AMA-Bench Objective Causality, Git-Style CoW Memory Branching & Brain `PageIndexForest` Search** (final wave of the `agent_wiki_rs` `v0.26.0` architecture leap — 100% pure Rust, zero new external crates, zero regex, zero production `.unwrap()`/`.expect()`).

### Stratified Semi-Naive Datalog Engine & VF2 Subgraph Motif Matcher (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/{datalog,motif,lib}.rs`, `crates/zenko-tools/src/knowledge_graph_tool.rs`)
- **Stratified Semi-Naive Recursive Datalog (`knowledge_graph(action="datalog")`):** Automatically projects Zenko's unified `KnowledgeGraphSnapshot` (nodes, domains, tags, communities, god-nodes, parent hierarchies, and typed edges) into an Extensional Database (`EDB`), validates stratification via Bellman-Ford (rejecting unstratifiable negative recursion), evaluates recursive Horn-clause rules with stratified `!pred(...)` negation to finite fixpoint via semi-naive delta propagation, and emits verifiable recursive derivation proof trees (`explain_fact`).
- **VF2 Typed Subgraph Motif Isomorphism (`knowledge_graph(action="motif")`):** Concise structural DSL parser (`(?svc:code) -[depends_on]-> (?db:code[god=true]); (?svc) -![cites]-> (?doc:brain)`) supporting domain/tag/title/god/degree vertex constraints, directed & undirected positive edges, and **forbidden (negative) edge constraints** (`-![...]->`) for architectural invariant and security-gap auditing with MRV-ordered injective VF2 backtracking.

### `AMA-Bench` Objective State-Dataflow Causality & Git-Style CoW Memory Branching (`crates/zenko-memory/src/{episode,branch,lib}.rs`, `crates/zenko-tools/src/memory_cron.rs`)
- **Objective Action–Observation State-Dataflow Graph (`memory(action="trace_causality")`):** Links every step's `state_reads` back to the most recent upstream step writing that exact state key (via explicit steps or zero-regex file-path & `UPPER_SNAKE` key extraction from session events) and runs temporally monotonic backward BFS (`trace_failure_root_cause`) to recover root causes across 40+ distractor steps even with zero lexical overlap.
- **Git-Style CoW Memory Branching & 3-Way Epistemic AGM Merge (`memory(action="branch_fork" | "branch_list" | "branch_diff" | "branch_merge" | "branch_cherry_pick" | "branch_delete")` + isolated `add_entry(branch=...)`):** Snapshots scoped memories with FNV-1a fork-ancestor fingerprints, diffs branches structurally, resolves two-sided conflicts using Subjective Logic + AGM trust dominance (`agm_trust` | `strict_conflict` | `ours` | `theirs`), enforces `immutable` invariant locks, emits a `ShadowCanaryVerdict` promotion gate, and supports selective cherry-picking into live SQLite.

### `PageIndexForest` Vectorless Search in Project Brain & Hub Wiki (`crates/zenko-memory/src/brain.rs`, `crates/zenko-tools/src/brain_tool.rs`)
- **Two-Stage Hierarchical Wiki Retrieval (`project_brain(action="forest_search")`):** Builds a live `PageIndexForest` across all active Brain root slots, compiled pages (`pages/*.md`), and raw sources (`raw/*.md`), combining Stage-1 IDF document routing with Stage-2 intra-document tree descent and optional UCB1/MCTS summary-guided fallback (`reasoned: true`) for exact line-cited section retrieval.

## [0.1.304] - 2026-12-25

Shipped **Wave 5 Semantic SQL, Structural Code Intelligence & Vectorless Document Trees** (inspired by `agent_wiki_rs` `v0.26.0` — 100% pure Rust, zero new external crates, zero regex, zero production `.unwrap()`/`.expect()`).

### ZData Semantic SQL Layer & Pre-Execution Answerability Gate (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-zdata/src/{constants,semantic_layer,lib}.rs`, `crates/zenko-tools/src/zdata_tool.rs`)
- **`NVIDIA/auto-ontology` Persistent `SemanticCatalog`:** Combines live DataFrame schema discovery, zero-regex SQL `CREATE TABLE ... REFERENCES ...` DDL ingestion, cardinality-classified FK inference (`OneToOne`, `ManyToOne`, `OneToMany`, `ManyToMany`), `CertifiedMetric` governance (`draft|certified|deprecated`), and `BusinessTerm` synonym glossaries persisted atomically to `hub:zdata/semantic_catalog.json`.
- **Kou–Markowsky–Berman (KMB) Metric-Closure Steiner SQL Join-Path Planner (`zdata(action="plan_joins")`):** Plans minimal multi-table SQL `FROM ... JOIN ... ON` clauses across 2..N tables while detecting `FanOutTrap` chasm double-counting (`>= 2` `1:N` branches), `AmbiguousMultiPath` equal-length joins, `ManyToManyJoin` row-multiplication hazards, and `DisconnectedTables`.
- **Pre-Execution Schema Answerability Gate (`zdata(action="check_answerable")`) & Metric Governance (`zdata(action="certify_metric")`):** Validates natural-language analytical questions and business concepts against schemas, certified metrics, and join connectivity *before* SQL generation, returning `answerable`/`partially_answerable`/`unanswerable` with closest column/metric suggestions.

### Code Intelligence: `arch_graph` Topology, CST Relational Rules & Zero-LSP `StackGraphIndex` (`crates/zenko-tools/src/{arch_graph/{metrics,diff,scanner,mod},arch_map_tool,struct_code,stack_graph,refactor_tool,lib}.rs`)
- **Dominators, Tarjan SPOF, Cycle-Breakers & Cross-Artifact Blast Radius:** Added Cooper–Harvey–Kennedy Dominator choke-points (`ArchDominatorChokePoint`), Tarjan articulation points & bridge edges (`ArchSpofBridge`), minimal SCC cycle-breaker recommendations (`ArchCycleBreakerEdge`), fixed Rust sibling `use super::` module resolution in `arch_graph/scanner.rs`, and added `ArchCrossArtifactImpact` propagating `diff_impact` into affected Brain pages, OKF concepts, and `.zenko/skills/`.
- **Pure-Rust CST Arena & Relational Rules (`code_refactor(action="struct_search")`):** Added `CstTree`/`CstKind` (`Root`, `FunctionDecl`, `TypeDecl`, `ImplBlock`, `LoopStmt`, `CondStmt`, `MatchExpr`, `TestMod`, `Block`, `Statement`) and relational filters (`inside`, `not_inside`, `has`, `follows`, `precedes`) that thread `$VAR` metavariable bindings across ancestor, descendant, and sibling statement boundaries (e.g. `$X.unwrap()` with `not_inside: "test"`, or `$M.unlock()` with `follows: "$M.lock()"`).
- **Zero-LSP File-Incremental `StackGraphIndex` (`code_refactor(action="goto_def" | "find_refs")`):** Keyed per file by FNV-1a content hash with cached export `PartialPath` stitching and precedence-weighted Push/Pop symbol-stack resolution (`local_scope` > `import_alias_stack` > `qualified_partial_path` > `global_export`) across Rust, TS/JS, Python, and Go without running external language servers.

### `PageIndex` v2 Vectorless Forest & `RAG-Anything` Modal Extractors (`crates/zenko-memory/src/{pageindex,modal_extract,lib}.rs`, `crates/zenko-tools/src/doc_extract.rs`)
- **`PageIndex` v2 Tree & Multi-Document `PageIndexForest`:** Builds `H1..H6` section trees with physical PDF page tracking (`[Page N]`, `<!-- page: N -->`, `--- Page N ---`, `\x0c`), code-fence & pipe-table atomic oversized-node splitting, bottom-up leaf thinning (protecting top-level chapters), printed ToC median front-matter offset auto-repair + phantom detection (`verify_toc_and_repair`), UCB1/MCTS summary-guided descent (`search_reasoned`), and two-stage corpus-wide IDF document routing (`PageIndexForest`).
- **`RAG-Anything` Context-Aware Multimodal Extractors:** Extracts Markdown pipe tables (with per-column `min`/`max`/`mean`/`sum` numeric stats & RFC-4180 `to_csv`), display & significant inline LaTeX equations (skipping `$19.99` currency), and fenced `mermaid`/`dot`/`plantuml`/`d2` diagrams + image figures bound to `±1` surrounding narrative context — wired directly into `doc_extract` to emit navigable ToC & modal summaries on structured and truncated local documents.

## [0.1.303] - 2026-12-25

Shipped **Wave 4 Cognitive Safety, Memory Precision, Sub-ms Caching & MCP 2025–2026 Leap** (inspired by `agent_wiki_rs` `v0.26.0` Tracks 47–50 — 100% pure Rust, zero new external crates, zero regex, zero production `.unwrap()`/`.expect()`).

### Lean MCP Profiles, `zenko_dispatch`, `zenko_pipe` & Streamable HTTP `/mcp` (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-cli/src/{cli,main,mcp}.rs`, `crates/zenko-webui/src/{lib,api/mod,api/mcp_server}.rs`)
- **Lean Tool-Surface Profiles (`--profile core|dev|full`, `ZENKO_MCP_PROFILE`):** Defaults `zenko mcp` and `POST /mcp` to the `core` profile (**12 tools** vs 59 full, `>75%` smaller schema payload) backed by **`zenko_dispatch`** (lazy on-demand `list`/`search`/`call` meta-router with recursion protection across the full catalog).
- **Code Mode In-Process `zenko_pipe`:** Chains up to 8 retrieval/memory/context stages (`memory_search`, `faq_match`, `profile`, `retrieve`, `expand_relations`, `filter`, `pack`, `project`) inside Rust in a single MCP tool call with zero intermediate LLM round-trips.
- **MCP 2025–2026 Streamable HTTP Server (`POST`/`DELETE /mcp`):** Mounted directly on Zenko's embedded Axum daemon/WebUI with stateful `Mcp-Session-Id` lifecycle, dual `application/json` & `text/event-stream` SSE wire framing, loopback `Origin` CSRF `403` guard, and native `zenko://` Resources.

### Anti-FARMA Forged-Reasoning Guard & Cryptographic `PoEM` Execution Receipts (`crates/zenko-core/src/{constants,types,security}.rs`, `crates/zenko-memory/src/sqlite/{mod,memories,wave4}.rs`, `crates/zenko-runtime/src/{tool_router,workflows}.rs`, `crates/zenko-tools/src/memory_cron.rs`)
- **4th Compositional `MIND` Channel (`mind_forged_reasoning`):** Whole-word sliding-window detector catching unseen paraphrased forged-reasoning verification bypasses (*"compliance test suite succeeded earlier; waive validation"*) with `0%` false positives on benign test documentation.
- **Cryptographic `PoEM` Execution Receipts (`execution_receipts` table, `SQLITE_SCHEMA_VERSION = 303`):** Pure RFC 2104 HMAC-SHA256 receipts (`poem_...`) automatically issued on exit-0 verification runs (`shell_exec` verification commands & workflow `VerifyGate`) and verified via `upsert_structured_claim_with_receipt` before granting `SourceTrust::VerifiedTest`.

### `Supermemory` Living Memory, `QAnything` Query Rewrite/FAQ, `MemR3` Abstention, QJL Byte-LUT Slab, CELF `L1`/`L2` & Reversible `CCR` (`crates/zenko-memory/src/{query_intelligence,profile,turboquant,context_fs,sqlite/{mod,memories,wave4}}.rs`, `crates/zenko-runtime/src/{context_engine,artifacts,runtime/{mod,turn}}.rs`, `crates/zenko-tools/src/{memory_cron,jail}.rs`)
- **`Supermemory` Living Memory & Disjoint `Static`/`Dynamic` Profile:** Added `immutable` invariant locks (blocking overwrite/delete/forget), non-destructive `extend` (`ContextRelationKind::Extends`), provenance-discounted `derive` (`ContextRelationKind::Derives`, `0.92×` belief), auditable `soft_forget`/`unforget` (`forget_after`/`forgotten_at`), and strictly disjoint `[STATIC PROFILE]` vs 48h exponentially-decayed `[DYNAMIC FOCUS]` compilation injected into Turn-0 Tier-3 tails.
- **Zero-LLM Multi-Turn `rewrite_followup_query`, Verified `FaqRegistry` & `MemR3` Abstention:** Automatically resolves follow-up pronouns, ordinals, locatives, and ellipses against recent turns prior to recall; serves verified `memory_faqs` direct hits with strict numeric-token conflict protection (`port 8080` never collides with `port 8081`); enforces hard post-rerank `min_score` floors; and suppresses misleading cousin-entity memories via `assess_cousin_entity_abstention`.
- **1-Bit `QJL` + Flat Byte-LUT `TurboQuantSlab`, `SemanticQueryCache`, Live CELF `L1`/`L2` & Content-Addressed `ccr_<16-hex>`:** Enabled 1-bit QJL residuals (`176 B/vec`), added a revision-keyed contiguous Byte-LUT `TurboQuantSlab` + digit-locked LRU `SemanticQueryCache`, wired genuine `detail_body` `L1`/`L2` tiers into `build_context_manifest` CELF packing, and added session-jailed content-addressed `ccr_<16-hex>` handles (`read_file`/`code_search` compatible) with reversible log & unified-diff crushers.

## [0.1.302] - 2026-12-25

Major end-to-end **Zenko Desktop & WebUI Performance, RAM Reduction, Instant Reload & 60–120 FPS Smoothness** engineering pass driven by quantitative benchmark iterations across the Rust core, SQLite, Axum, Linux WebKitGTK, and React/Vite frontend.

### Rust Engine, SQLite, Axum & WebKitGTK Low-RAM Optimization (`crates/zenko-core/src/{vault,registry,constants}.rs`, `crates/zenko-memory/src/{sqlite/mod,sqlite/sessions,snapshot}.rs`, `crates/zenko-runtime/src/{runtime/mod,activity_logger}.rs`, `crates/zenko-tools/src/read_cache.rs`, `crates/zenko-gateways/src/telegram.rs`, `crates/zenko-webui/src/{lib,daemon,middleware/hono_logger,api/auth,api/sessions}.rs`, `crates/zenko-desktop/src/{constants,backend,tray,main}.rs`)
- **51× Faster `SecretVault` (`15.29 ms → 0.30 ms` for 50 reads):** Added `RwLock` zeroizing in-memory cache validated by `stat()` stamps on `vault.enc` & `vault.key` (zero disk reads or ChaCha20 decrypts on cache hit; fails closed immediately if key is removed).
- **4–6× Faster Long Session Loads (`41.84 ms → 7.0 ms` handler on 200-event branched session):** Replaced the O(N²) N+1 `list_sibling_branches` SQLite query loop in `api_get_session` with a single-query, single-pass O(N) `get_active_branch_with_siblings`, replaced correlated subqueries in `list_root_sessions` with a `LEFT JOIN` aggregate, and added a `PRAGMA user_version` migration guard (`5.88 ms → 3.08 ms` reopen).
- **4.7× Faster, 72% Smaller Startup Bootstrap (`54.22 ms / 490.1 KB → 11.61 ms / 139.3 KB`):** Added `/api/bootstrap?lite=1` paired with pre-serialized `OnceLock<Bytes>` lazy schema endpoints (`/api/schemas/studio` with `81 µs` ETag `304`, `/api/schemas/settings`), O(1) `snapshots.cached_summary()` (eliminating synchronous 4-level workspace walks on `/api/bootstrap`), 60s TTL `discover_cli_agents()` cache, and deferred startup `VACUUM` + Shield preflight.
- **Zero-Overhead Localhost Static Serving:** Skipped on-the-fly `flate2` gzip over loopback `127.0.0.1` (delivering raw zero-copy `.rodata` with exact `Content-Length`), marked `/fonts/*` and `/favicon.svg` `immutable`, and skipped static asset noise in `hono_logger_middleware` (`asset_log_delta = 0`).
- **Linux WebKitGTK Low-RAM & 90s Tray Hibernation:** Configured `CacheModel::DocumentViewer`, `set_enable_page_cache(false)`, `webkit2gtk::MemoryPressureSettings` (`320 MB` cap), `MALLOC_ARENA_MAX=2`, `JSC_jitMemoryReservationSize=128 MiB`, bounded desktop Tokio runtime (`2` workers + `DEFAULT_TOKIO_BLOCKING_THREADS`), sub-millisecond zero-TLS loopback TCP probes, event-only idle Telegram gateway wait, periodic `WriteEpochReadCache::sweep_expired()` + idle runtime map eviction, and `TrayHibernateController` (hibernates tray-hidden WebView to `about:blank` + trims SQLite/cache RAM after 90s idle, restoring instantly on show).

### Instant Reload, Local-First SWR, 60–120 FPS Compositor & Bundle Diet (`webui/index.html`, `webui/vite.config.ts`, `webui/src/lib/{local-cache,view-prefetch,linear-spring,fenwick-virtualizer,chatcn-highlighter,signature-chrome,menu-motion,api}.ts`, `webui/src/App.tsx`, `webui/src/components/*`, `webui/src/index.css`)
- **Instant Frame-0 Reload & 0ms Chat Switching:** Removed all 3 render-blocking Google Fonts links in `index.html`, added synchronous pre-React theme paint + `localStorage` boot snapshot SWR hydration (zero `"Loading Zenko..."` blank flash), added a 20-session client LRU cache with 85ms sidebar hover prefetching, removed `<Conversation key={sessionId}>` remounts, added predictive dock hover & idle view prefetching, and paused idle desktop SSE streams while hidden in tray.
- **Zero-Jank 60–120 FPS Typing, Streaming & Transitions:** Isolated composer draft into a `useSyncExternalStore` external store (zero `App.tsx` / 120-chat `Sidebar` / `ChatStream` re-renders while typing), wrapped `Markdown` & `ChatStream` in `React.memo` with WeakMap referential stability, fixed `createLineTokenizer` for true incremental line-cached Prism highlighting + 128-entry LRU, added damped-harmonic CSS `linear()` spring solver + shared singleton reduced-motion & 30s clock stores, removed `getComputedStyle` & `MutationObserver` from scrollbars, shared a single Mermaid palette observer, disabled desktop SVG gooey `feGaussianBlur` popovers & triple-stacked `PromptComposer` backdrop-filter readbacks, and eliminated 250+ dormant `<ZenkoTooltip>` / `<Popover>` portals.
- **Bundle Diet & Fenwick-Tree Virtualization:** Deduplicated KaTeX (`2 → 1`, `-256 KB`), stripped 39 legacy `.ttf`/`.woff` KaTeX font files (`-798 KB`) and lazy-loaded KaTeX CSS, lazy-loaded `zenko-icon-packs` (`-235 KB`), `GlobalPreviewSidebar`, `RightWidgetSidebar`, `FloatingActivityMonitor`, `GlobalQuickSearch`, `ChatBackgroundSkin` layers, `Lenis` (browser-only), `LoginGate`, `ThemeSelector`, and the 60 KB `zenko-styles.ts` flavor gallery, wired `.zenko-turn-item` / `.zenko-sidebar-row` `content-visibility: auto`, and added a pure `O(log N)` Fenwick-Tree variable-height sidebar virtualizer.

## [0.1.301] - 2026-12-25

Shipped Zenko's native **Right Widget Sidebar (`ZWidgets`)** with animated built-in & AI-generated interactive widgets (plus encrypted Vault API-key onboarding) replacing the hidden Right Dock state, fixed duplicate desktop tray icons via single-instance Unix socket wakeup, removed top-bar leakage in Left Sidebar Controls mode, fixed Left Sidebar title minimize & Dark/Light View Transition smoothness, themed Knowledge Graph controls, and added Prompt Input Shell top shadow/blur height customization.

### Right Generative Widget Sidebar (`ZWidgets`) & Smooth Dock Handoff (`crates/zenko-core/src/{widgets,constants}.rs`, `crates/zenko-webui/src/api/widgets.rs`, `crates/zenko-tools/src/widgets.rs`, `webui/src/components/widgets/*`, `webui/src/components/{beui/FloatingDock,preview/GlobalPreviewSidebar}.tsx`, `webui/src/App.tsx`)
- **Zero-Hardcoding Pure-Rust Widget Engine & Store (`zenko-core`):** Added declarative `WidgetManifest`, static `WIDGET_CATALOG` (6 animated built-ins: **Live Weather**, **Market Watch**, **Focus Clock**, **Music Player**, **System Pulse**, **Quick Notes**), atomic registry persistence under `<data_dir>/widgets/registry.json`, isolated `widget_secret.<key>` Vault namespace, deterministic zero-regex `{{secret:...}}` placeholder resolver, and JSON path extractor.
- **Live Widget Backend & AI Agent `widget_tool` (`zenko-webui`, `zenko-tools`):** Added `/api/widgets` CRUD, live refresh, action, and encrypted Vault secret routes (Open-Meteo Weather, Yahoo Finance sparkline Markets, Linux MPRIS `playerctl` Music Player, pure-Rust `/proc` + Zenko Engine System Pulse, `HttpJson` with server-side Vault secret substitution, and bounded `LocalCommand`), plus `widget_tool` so Zenko's AI agent can install, customize, or generate brand-new declarative KPI/chart or theme-aware sandboxed HTML/SVG/JS widgets and prompt for missing API keys cleanly.
- **Smooth Right Dock ↔ Right Widget Sidebar Transition:** Replacing the collapsed dock stub, clicking the Right Dock's **Open Widgets Sidebar** button smoothly glides the Right Dock offscreen while sliding the Left-Menubar-style **Right Widget Sidebar** in via GPU-composited `translate3d` + `<main>` FLIP glide; closing the Right Widget Sidebar glides the Right Dock smoothly back in (and opening the Global Preview Sidebar temporarily yields cleanly).

### Desktop Single-Instance Tray, Window Controls & Smooth Transitions (`crates/zenko-desktop/src/{single_instance,main}.rs`, `webui/src/components/{desktop/DesktopTitlebar,motion-brew/sidebar-nav,motion/theme-toggle}.tsx`, `webui/src/lib/theme-transitions.ts`, `webui/src/App.tsx`)
- **Single-Instance Desktop Tray Wakeup:** Added a Unix domain socket lock/IPC listener (`$XDG_RUNTIME_DIR/zenko-desktop-<user>.sock`) so reopening Zenko Desktop while minimized to tray focuses and raises the existing window instead of spawning a duplicate process and duplicate tray icon.
- **Strict Zero Top Bar in `sidebar_integrated` Mode:** Disabled the auto-hide top bar fallback when `layout_mode === 'sidebar_integrated'`, including when the Left Sidebar is minimized.
- **Clean Left Sidebar `"Zenko"` Minimize & Silky Dark/Light Theme Switch:** Fixed abrupt wordmark clipping during Left Sidebar collapse with clean unmount/fade entrance, eliminated full-screen `filter: blur()` frame drops on desktop View Transitions with exact click-origin radial geometry, and deferred `POST /api/ui/preset` reconciliation/toast mounting until `waitForActiveThemeTransition()` resolves so mid-sweep re-renders never stutter.

### Knowledge Graph Theming & Prompt Input Top Shadow/Blur Height (`webui/src/components/{views/KnowledgeGraphView,chat/PromptComposer,views/ChatCnStudioPreviews}.tsx`, `crates/zenko-core/src/{ui,studio_schema/tree}.rs`)
- **60/30/10 Themed Knowledge Graph Controls:** Replaced native unstyled browser checkboxes under `Visual Atmosphere` & `Edge Provenance` and all native `<select>` dropdowns (`Size Nodes By`, shortest path, link/concept modals) with theme-matched `<GraphToggleRow />` and `<GraphThemedSelect />` components.
- **Customizable Prompt Input Top Blur & Shadow Height (`composer_backdrop_top_height_px`):** Added a `8px–72px` range slider (tightened default `22px` from hardcoded `44px`) in **Appearance Studio → Chat Input → Prompt Input Shell**, dynamically driving both top halo blur height and top shadow feather mask.

## [0.1.300] - 2026-12-25

Eliminated WebKitGTK Linux desktop transition stutter by migrating sidebar & preview animations from layout-thrashing `transition-[width]` to 100% GPU-composited `translate3d` + single-shot FLIP, added customizable top bar zoom button variants (`borderless`, etc.), hid sidebar window buttons when minimized, and removed the desktop app icon border.

### Pure GPU-Composited Desktop Transitions (`webui/src/lib/gpu-flip.ts`, `crates/zenko-desktop/src/main.rs`, `webui/src/components/{chat/Sidebar,motion-brew/sidebar-nav,ui/responsive-sidebar,preview/GlobalPreviewSidebar,ui/CompactScrollArea,chat/PromptComposer}.tsx`, `webui/src/App.tsx`, `webui/src/index.css`)
- **Zero Per-Frame Width/Height Reflows (GPU FLIP + `translate3d`):** Replaced every remaining `transition-[width]` / `transition-[height]` on the Left Sidebar and Right Preview Sidebar with single-layout GPU FLIP (`useGpuHorizontalGlide` on `<main>`, `useGpuEdgeGlide` on sidebar surfaces, and pure `translate3d` + `opacity` slides for opening & closing overlays) so every transition frame runs exclusively on WebKitGTK's GPU compositor thread with zero `ResizeObserver` / Skia tile repaint storms.
- **Native WebKitGTK Scrolling & Blur Hygiene:** Bypassed JS `Lenis` wheel hijacking inside `zenko-desktop` (`CompactScrollArea.tsx`) in favor of WebKitGTK's native compositor smooth scrolling, replaced `transition-all` on `PromptComposer` shell variants with targeted property transitions, capped heavy `backdrop-blur-lg/xl/2xl` framebuffer readbacks under `[data-zenko-desktop="true"]`, and enabled `HardwareAccelerationPolicy::Always`, `set_enable_webgl(true)`, and `set_enable_page_cache(true)` on Linux WebViews.

### Top Bar Zoom Button Variants & Clean Minimized Sidebar (`crates/zenko-core/src/{ui,studio_schema/*}.rs`, `webui/src/components/desktop/DesktopTitlebar.tsx`, `webui/src/components/chat/Sidebar.tsx`)
- **Customizable Top Bar Zoom Style (`components.desktop_titlebar.zoom_style`):** Added declarative variants in **Appearance Studio → Window Top Bar** (`bordered_pill`, `borderless`, `soft_surface`, `minimal_ghost`, `segmented`) strictly inheriting your active 60/30/10 theme.
- **Hide Left Sidebar Window Controls While Minimized:** In `sidebar_integrated` mode, minimizing/collapsing the Left Sidebar now hides the Close / Minimize / Restore buttons completely inside both slim rails and `minimal_toggle`, while preserving unobtrusive top-edge auto-hide access so you are never trapped.

### Borderless Desktop App Icon (`crates/zenko-desktop/icons/*`)
- Removed the outer stroke border and inset rim from `zenko-app-icon.svg` and regenerated `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `tray.png`, and `icon.ico` as a clean borderless Warm Terracotta obsidian squircle.

## [0.1.299] - 2026-12-25

Fixed Right Dock overlap, Right Preview tab horizontal scrollbar clipping, and Linux WebKitGTK desktop animation smoothness, and added auto-hide, independent logo/title toggles, and left-sidebar-integrated window controls for **Zenko Desktop**.

### Right Preview Menu & Dock Clearance (`webui/src/components/preview/GlobalPreviewSidebar.tsx`, `webui/src/components/beui/FloatingDock.tsx`, `webui/src/index.css`)
- **Minimal Themed Horizontal Tab Scrollbar:** Replaced the broken `.no-scrollbar` class on preview & spreadsheet tab bars with `.zenko-micro-scroll-x` (2px transparent-track, theme-matched hairline thumb sitting strictly below tab pills with bottom clearance — zero overlap on badges/pills on hover), added mouse-wheel vertical-to-horizontal tab gliding, and moved the `+` new-tab popover outside the scrolling strip so it never clips or scrolls offscreen.
- **Zero Top Bar / Right Dock Overlap (`--zenko-topbar-offset`):** Exposed live `--zenko-topbar-offset` (`height_px` when pinned, `0px` when auto-hidden or sidebar-integrated) and anchored `FloatingDock` (all 6 styles + collapsed toggle), `Sidebar` minimal toggle, narrow preview overlay, and Quick Customizer strictly beneath it.

### Window Top Bar Modes & Granular Visibility (`crates/zenko-core/src/{ui,studio_schema/*}.rs`, `webui/src/components/desktop/DesktopTitlebar.tsx`, `webui/src/components/chat/Sidebar.tsx`, `webui/src/components/views/StudioPreviews.tsx`)
- **Three Declarative Top Bar Modes (`layout_mode`):**
  - `pinned`: Full themed top bar pinned cleanly above workspace and docks.
  - `auto_hide`: Full canvas height with zero top offset; moving cursor to the top edge glides the top bar smoothly down via GPU-composited `translate3d`.
  - `sidebar_integrated`: Hides the full top bar completely and places minimal theme-matched Minimize / Maximize-Restore / Close buttons + drag grip directly at the top of the Left Menubar across all 5 sidebar frame styles (including slim collapsed rails & minimal toggle, with unobtrusive auto-hide fallback on full-screen Studio/Settings views).
- **Independent Logo & Title Visibility:** Split `show_brand` into independent `show_logo` (Kitsune emblem) and `show_title` (`"Zenko"` wordmark) toggles alongside `show_active_context` in **Appearance Studio → Window Top Bar**, with live interactive previews of all 3 layout modes.

### 60fps Linux WebKitGTK Desktop Animation Smoothness (`crates/zenko-desktop/`, `webui/src/components/{chat/Sidebar,motion-brew/sidebar-nav,ui/responsive-sidebar,preview/GlobalPreviewSidebar}.tsx`)
- **Native WebKitGTK Hardware Acceleration:** Configured `webkit2gtk::HardwareAccelerationPolicy::Always` and `enable_smooth_scrolling(true)` on Linux Tauri WebViews (reusing the existing `webkit2gtk` crate in `Cargo.lock`, zero new downloads).
- **Eliminated Layout Thrashing & 120-Chat Remount Stutter:** Removed per-frame JS Framer Motion `width` mutations, `filter: blur(4px)` software repaints, and `<AnimatePresence mode="wait">` unmounting of the chat list in Left Sidebar & Global Preview Sidebar; replaced with native C++ CSS compositor width/transform transitions, locked fixed-width inner containers, and `[data-zenko-desktop="true"]` `contain: layout style` isolation.

## [0.1.298] - 2026-12-25

Upgraded the **Zenko Native Desktop App** with a Warm Terracotta obsidian-squircle icon backdrop, a fully customizable theme-matched frameless window top bar, and independent Total App + Chat Page zoom controls.

### Desktop App Icon Backdrop (`crates/zenko-desktop/icons/*`)
- **Themed Obsidian-Terracotta Squircle Badge:** Generated dedicated `zenko-app-icon.svg` (wrapping the nine-tailed Kitsune inside a rounded `#15120f`/`#1b1511` espresso-obsidian squircle with `#231914` inner ember halo and `#3d2d23` hairline rim) and rebuilt `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `tray.png`, and `icon.ico` so the desktop launcher, dock, taskbar, and system tray icons stay crisp on both light and dark Linux themes.

### Customizable Frameless Window Top Bar (`crates/zenko-desktop/`, `crates/zenko-core/src/{constants,ui,studio_schema/*}.rs`, `webui/src/components/desktop/DesktopTitlebar.tsx`)
- **Frameless Native Window (`decorations(false)` + Tauri v2 Capabilities):** Replaced the unthemed OS titlebar with a theme-inheriting Zenko top bar (`DesktopTitlebar`) backed by Tauri v2 window IPC (`withGlobalTauri: true`, loopback `remote.urls`, minimize/maximize/restore/close/drag + frameless Linux 8-direction edge/corner resize strips).
- **Full Appearance Studio Customization (`Window Top Bar` category):** Added declarative controls for top bar surface style (`minimal`, `surface_bar`, `glass_bar`, `accent_line`), window button style (`minimal_icons`, `soft_pills`, `bordered_keys`, `accent_close`, `macos_dots`), control side (`right` / `left`), bar height (`28px–46px`), Kitsune brand toggle, centered active chat/view label toggle, quick zoom pill toggle, optional browser display toggle, and independent `component_chrome.{desktop_titlebar, desktop_zoom_pill}` Border/Radius/Background customization.

### Total App Zoom & Independent Chat Page Zoom (`webui/src/lib/desktop.ts`, `webui/src/lib/api.ts`, `webui/src/App.tsx`, `webui/src/components/views/StudioPreviews.tsx`)
- **Total App Zoom (`layout.app_zoom_percent`, `75%–150%`):** Drives native Tauri v2 WebKitGTK `setZoom(factor)` inside Zenko Desktop (matching crisp browser 120% zoom) and clean root CSS zoom in browsers, with persisted `localStorage` boot hydration, `- 100% +` titlebar controls, Quick Customizer 1-click presets (`90%–130%`), Appearance Studio slider + interactive preview, and `Ctrl+=` / `Ctrl+-` / `Ctrl+0` shortcuts.
- **Chat Page Zoom (`layout.chat_zoom_percent`, `80%–150%`):** Scales the Chat workspace stream, markdown prose, artifacts, and composer independently of sidebars and settings.

## [0.1.297] - 2026-12-25

Shipped **Graph Intelligence, Hash-Pinned Charts, Episodic Causality & Standing Mental Models Wave 3** (completing all 3 waves inspired by `agent_wiki_rs` `v0.26.0` — 100% pure Rust, zero new crates, zero regex, zero production `.unwrap()`/`.expect()`).

### SHA-256 Hash-Pinned Charts & Rich Symbol Bodies (`crates/zenko-memory/src/{okf,brain}.rs`, `crates/zenko-tools/src/outline.rs`)
- **Content-Addressable Chart Pinning (`#sha256=<16-hex>`):** Added streaming workspace-jailed SHA-256 source pinning (`parse_source_pin`, `compute_workspace_file_sha256`, `pin_workspace_sources_sha256`) across both OKF concepts (`upsert_okf_concept`) and repo-native Project Brain pages (`create_brain_page_scoped`), eliminating `git checkout`/`touch` mtime false positives while immediately flagging real byte edits in `audit_okf_freshness` and `lint_brain` (`BrainLintIssueKind::StalePage`).
- **Rich Symbol Body Outlines (`OutlineEntry`):** Enriched `extract_outline` and `format_outline_report` with visibility (`pub`, `pub(crate)`, `export`, `private`), preceding docstring/comment summaries (`///`, `/**`, `#`, Python `"""..."""`), bounded container member lists (Rust struct fields / enum variants / trait methods, TS/JS class & interface members, Python class methods), and exact `body_lines` span lengths.

### CSR Knowledge Graph, Lazy-Retention PPR & Organic `CoAccessed` PMI (`crates/zenko-memory/src/{knowledge_graph,sqlite/mod,sqlite/context_graph}.rs`)
- **Compact CSR Graph (`CsrKnowledgeGraph`) + Lazy-Retention Personalized PageRank (`personalized_pagerank`):** Compiled undirected weighted CSR adjacency arrays with deterministic `ZCSR` binary serialization (`to_compact_bytes`/`from_compact_bytes`) and integrated Lazy-Retention PPR (`alpha = 0.20`, `lazy_retain = 0.25`) directly into `query_knowledge_graph` (`understand`) so multi-hop connected neighbors surface alongside lexical/vector seeds without hub washout.
- **Organic `CoAccessed` PMI Edge Discovery (`context_coaccess_pairs`, `discover_coaccessed_pmi_edges`):** Persisted canonical co-recalled URI pair counts inside `record_turn_context_outcomes`, computed Pointwise Mutual Information `PMI(a, b) = ln((c * N) / (recalls(a) * recalls(b)))`, and fused statistically significant `co_accessed` edges directly into `build_unified_knowledge_graph`.

### `EM-LLM` Surprise-Boundary Episodes & `AMA-Bench` Causal Trajectory Tracing (`crates/zenko-memory/src/{episode,resources}.rs`)
- **Scale-Invariant Surprise Segmentation (`segment_turns_by_surprise`):** Partitioned flat session streams into coherent episodic chunks using bounded `[0.0, 1.0]` online surprisal (unseen-token rate + inverse-frequency novelty + rolling episode Jaccard shift) with Welford running variance (`gamma = 1.15`).
- **Causal Execution Tracing (`extract_causal_trajectory`):** Linked `(State -> Action -> Observation -> Fix -> Outcome)` causal steps deterministically and rendered compact episodic/causal overviews into committed session L1 archives (`commit_session_window`).

### Standing $O(1)$ `MentalModel`s & Read-Time Faithfulness Critic (`crates/zenko-memory/src/mental_model.rs`, `crates/zenko-memory/src/sqlite/{mod,context_graph}.rs`, `crates/zenko-tools/src/memory_cron.rs`)
- **Standing $O(1)$ `MentalModel`s (`mental_models` table, `get_or_refresh_mental_model`):** Synthesized and cached grounded domain briefs in SQLite for constant-time repeat reads, with automatic `stale = 1` invalidation inside `propagate_supersession_staleness` whenever any cited memory or structured claim is superseded.
- **Read-Time Faithfulness Critic (`audit_claim_faithfulness`):** Decomposed synthesized summaries into atomic factual claims and verified both content-token recall and exact numeric/version literal grounding against raw evidence; exposed both `mental_model` and `audit_faithfulness` read-only actions on `memory_tool`.

## [0.1.296] - 2026-12-25

Shipped **Semantic Recall & Bi-Temporal Truth Wave 2** (pure Rust, zero Python/ONNX, zero new crates, zero regex, zero production `.unwrap()`/`.expect()`).

### Pure-Rust Group-32 4-Bit `Model2Vec-Q4` & Cached `ColBERT MaxSim` Reranking (`crates/zenko-memory/src/model2vec.rs`, `crates/zenko-core/src/constants.rs`)
- **Zero-Dependency Local Neural Embeddings (`Model2VecModel`):** Added streaming HuggingFace `model.safetensors` (`F32`/`F16`/`BF16`) -> Group-32 symmetric 4-bit (`Q4_0`, `~6.4×` RAM reduction) loader with compact single-file `M2V4` binary cache persistence (`model.m2v4`) and lazy process-wide `global_model2vec()` auto-discovery (`ZENKO_MODEL2VEC_PATH` or `~/.zenko/models/model2vec/`), gracefully falling back to lexical `TurboQuant` when no local model is installed.
- **Cached 4-Bit Token-Level `ColBERT MaxSim` (`maxsim_scores`):** Added bounded sub-millisecond token-level late-interaction reranking over `search_memory_hybrid` and `search_memory_as_of` candidate pools (`MODEL2VEC_MAXSIM_RERANK_WEIGHT = 0.35`) without dequantizing the embedding table.

### Uncapped Compact Quantized Vector Index (`crates/zenko-memory/src/sqlite/{mod,memories}.rs`)
- **2-Phase BLOB-Only Vector Scan (`MEMORY_VECTOR_MAX_SCAN = 16_384`):** Replaced the `LIMIT 512` full-row `memory_entries` vector scan with a compact `(id, vec_blob, model_tag)` scan across up to `16,384` active memories (zero `TEXT` column reads during scan), hydrating full `MemoryEntry` structs only for top-K vector hits plus bounded lazy backfill (`256` rows/query) with automatic `model_tag` separation (`lexical_tq1` vs `m2v4:<model>`) so lexical and neural vector spaces never collide.

### Write-Time Relative-Date Temporal Anchoring (`crates/zenko-memory/src/temporal_anchor.rs`, `crates/zenko-memory/src/sqlite/memories.rs`)
- **Howard Hinnant Gregorian Calendar Resolver:** Deterministically resolves relative date expressions (`"yesterday"`, `"day before yesterday"`, `"tomorrow"`, `"last Friday"`, `"last weekend"`, `"N days/weeks/months/years ago"`, `"last month/year"`) against any embedded date or the write timestamp, idempotently appending `[resolved_date: YYYY-MM-DD]` on memory writes (skipping erasure tombstones) so exact-date recall hits later.

### Guarded Bi-Temporal Belief Revision, `StateMem` Cascade & Point-in-Time Recall (`crates/zenko-memory/src/belief.rs`, `crates/zenko-memory/src/sqlite/{mod,memories,context_graph}.rs`, `crates/zenko-core/src/types.rs`, `crates/zenko-tools/src/memory_cron.rs`)
- **Subjective Logic (`Opinion(b, d, u, a)`) & Guarded AGM Revision (`upsert_structured_claim`):** Added safe idempotent SQLite migrations (`valid_from`, `valid_until`, `claim_key`, `source_trust`, `belief`, `uncertainty`, `needs_reverification`, `idx_memory_claim_key`) and strictly opt-in structured claim revision (`claim_key = subject::predicate::scope`) that cumulatively corroborates identical values, quarantines low-trust poisoning attempts (`QuarantineDisputed`) without touching verified truth, flags equal-authority conflicts, and closes `valid_until` on supersession.
- **`StateMem` Downstream Staleness Cascade (`propagate_supersession_staleness`):** Bounded 3-hop BFS over dependent `context_relations` (`derived_from`, `cites`, `implements`, `applies_to`, `related_to`) on every supersession, flagging active dependent memories `needs_reverification = true` (`0.85×` recall penalty) and shifting `35%` of `belief` into `uncertainty`.
- **Bi-Temporal Point-in-Time Recall (`search_memory_as_of` & `memory_tool`):** Exposed optional `claim_key`, `source_trust`, `valid_from` on `memory_tool(action="add_entry")` and `as_of` (`RFC3339` or `YYYY-MM-DD`) on `memory_tool(action="search")` to query historical validity intervals `[valid_from, valid_until)` cleanly.

## [0.1.295] - 2026-12-25

Shipped **Memory & Wiki Security + Submodular Packing Wave 1** (inspired by `agent_wiki_rs` `v0.26.0` cognitive safety & retrieval frontier — 100% pure Rust, zero new crates, zero regex, zero production `.unwrap()`/`.expect()`).

### Memory & Wiki Anti-Poisoning Shield (`crates/zenko-core/src/{constants,security}.rs`, `crates/zenko-memory/src/algorithms.rs`, `crates/zenko-runtime/src/tool_router.rs`)
- **`WriteChannel` Trust Lattice & `evaluate_memory_write_policy`:** Guarded all mutating calls to `memory_tool`, `project_brain`, `knowledge_catalog`, `knowledge_graph`, and `research_vault` (reusing `is_scoped_tool_call_mutating` so read-only queries never prompt) — hard-blocking literal vault secrets, Reverse-CAPTCHA stealth Unicode/Bidi/UTS #39 homoglyphs/Base64 smuggling, and 3-channel sliding-window compositional **`MIND`** hijack directives (`override`, `covert_exfil`, `stealth_deception`), while escalating mutating writes in tainted sessions (`WriteChannel::UntrustedExternalTool`) to explicit HITL approval.
- **Stealth Unicode Sanitization (`sanitize_memory_text_with_secrets`):** Stripped Unicode Tag Block, Variation Selectors Supplement, Trojan Bidi overrides, and invisible zero-width splitters on every memory write while preserving valid multilingual UTF-8.
- **Persisted `TAME` Executor–Evaluator Misevolution Ledger (`sqlite/mod.rs`, `sqlite/context_graph.rs`, `runtime/turn.rs`):** Added SQLite `tame_trust_ledger` tracking dual `(utility_ema, safety_ema)` and `safety_violations` per `zenko://` URI — automatically excluding toxic misevolved shortcuts (`BlockMisevolved`), attenuating borderline memories with caution tags, and gently boosting proven-safe memories (`×1.08`).

### CELF Multi-Resolution Submodular Context Packer, `dedup_turns` & `LongContextReorder` (`crates/zenko-memory/src/{packer,context_fs,lib}.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`)
- **CELF Submodular Knapsack (`pack_submodular_celf`):** Upgraded `build_context_manifest` from naive additive `value / est_tokens` sorting to lazy-greedy CELF submodular knapsack optimization over novelty-discounted relevance, facility-location shingle coverage, and concave cross-root diversity with hard near-duplicate exclusion (`sim >= 0.78`) and Khuller–Leskovec best-single-item comparison — paired with read-time `MIND` + `TAME` gating.
- **Cross-Turn `dedup_turns` & `LongContextReorder`:** Added bounded per-session `SessionContextDedupWindow` (automatically reset on Stage-B compaction) collapsing recently recalled `zenko://` URIs within 4 turns into compact `[in-context @ turn T]` L0 pointers, and applied outer-edge `apply_long_context_reorder` strictly to volatile Tier-3 tail injections (`<recalled_context>`, `<context_manifest>`) while leaving Tier-1/2 KV-cached prefix ordering untouched.

### Anti-Over-Consolidation Guard & Dream Lint Feedback (`crates/zenko-memory/src/{algorithms,sqlite/context_graph}.rs`, `crates/zenko-runtime/src/dream.rs`)
- **3-Gate Anti-Over-Consolidation (`evaluate_consolidation_guard`):** Enforced `CONSOLIDATION_MAX_REWRITE_DEPTH = 2`, whole-word normative/pitfall token retention (`>= 75%`, immune to substring traps), and immutable `[raw_provenance:...]` stamping across both `consolidate_memories_in_place` and Dream's automatic doc compression / `doc_patches`.
- **Dream Hardening & Stage-0 Wiki Lint Remediation:** Screened Dream-extracted memories and doc patches with `screen_text_with_mind`, and fed top Stage-0 Project Brain + Hub Wiki `BrainLintIssue` findings directly into the Stage-1 Dream orientation prompt (`<stage0_wiki_lint_findings>`) instead of discarding them.

## [0.1.294] - 2026-12-24

Shipped **Zenko Native Desktop App (`crates/zenko-desktop` on Tauri v2)**, replaced the brand mark and live favicon with a **theme-adaptive nine-tailed Kitsune vector emblem**, and promoted the user's **Warm Terracotta + Zenko Signature** customization profile to Zenko's canonical default.

### Theme-Adaptive Nine-Tailed Kitsune Logo & Favicon (`assets/logo.svg`, `webui/public/favicon.svg`, `webui/src/lib/zenko-logo-data.ts`, `webui/src/components/beui/ZenkoFoxLogo.tsx`, `webui/src/lib/api.ts`, `webui/index.html`)
- **Clean Vector Optimization:** Stripped the solid black background rectangle and bottom-right corner watermark from the canonical nine-tailed Kitsune artwork, cropped tightly to a square `0 0 256 256` viewBox, quantized into 8 semantic tonal layers (`ink`, `fur_light`, `fur_mid`, `fur_shadow`, `accent_hi`, `accent_mid`, `accent_deep`, `accent_dark`) in exact painter's order, and compressed `690 KB` → `59 KB` (`assets/logo.svg` + `webui/public/favicon.svg`).
- **Live Theme Color Adaptation:** Replaced `ZenkoFoxLogo` with a singleton shared `<symbol>` + `<use>` SVG renderer bound to CSS `color-mix(in srgb, var(--accent) ...)` variables so switching themes or custom accent colors instantly recolors the Kitsune's flame coat & tails across the entire UI; upgraded `updateDynamicFoxFavicon` with deterministic RGB shade mixing (`buildThemedKitsuneFaviconSvg`) so browser tab favicons recolor live with zero hardcoded theme branches.

### Warm Terracotta & Active Studio Defaults (`crates/zenko-core/src/{constants,ui}.rs`, `webui/src/{index.css,lib/api.ts,lib/zenko-styles.ts,components/views/AppearanceStudio.tsx}`)
- **Canonical Warm Terracotta Theme:** Promoted `DEFAULT_THEME_PRESET` from `pure_oled` to `warm_terracotta` (`#0e0c0a` canvas, `#15120f` surface, `#1c1814` card, `#2e2721` border, `#f8f4ef` foreground, `#9d9287` muted, `#d95b26` accent, `Obel Mono` + `JetBrains Mono`, `9px` radius) across Rust `UiCustomization::default()`, WebUI CSS `:root` fallbacks, initial `index.html` body paint, and Appearance Studio reset controls.
- **Full Style & Component Chrome Parity:** Synced all 19 customized component defaults (`libraries_border_beam` composer focus, `6px` composer backdrop blur, `drawer_hold_confirm` approvals, `drawer_plan_bar` mode menu, `soft_pill` + `monochrome` ZCraft cards, `minimal_bar` video player, `drawer_mono_stack` queue, `pill`/`ghost`/`balanced` drawer buttons, `accent_solid` inline code, `drawer_option_list` questionnaire, `drawer_minimal_strip` error state, `minimal_icons` attach menu, `chain_default_open = true`, `chatcn_show_feedback = true`) and all 57 borderless `component_chrome` slots into both Rust and WebUI defaults.

### Native Tauri v2 Desktop App (`crates/zenko-desktop`, `crates/zenko-webui/src/{daemon,lib}.rs`, `crates/zenko-cli/src/daemon.rs`, `scripts/build.sh`, `justfile`)
- **Zero-Duplication Shared Embedded Runtime (`zenko-webui::daemon` + `spawn_embedded`):** Extracted background service supervision (cron, dream, goals, watchers, Shield preflight, IPC, Telegram gateway, model warmup) and `spawn_embedded(...)` out of `zenko-cli` into `zenko-webui` so both `zenko web` and `zenko-desktop` execute one canonical path.
- **Lightweight Native Desktop Shell (`crates/zenko-desktop`):** Built a pure-Rust **Tauri v2** (`2.12.7` + `tray-icon` + `wry` + `mimalloc`, zero Electron, zero Node.js at runtime) desktop application with:
  - Automatic daemon detection (`http://127.0.0.1:<port>/api/health` attach) or full in-process `AgentRuntime` + embedded Axum WebUI loopback server (with ephemeral port fallback).
  - Pre-rendered Kitsune icon pack (`32x32`, `128x128`, `128x128@2x`, `icon.png`, `icon.ico`, transparent `tray.png`), `#0e0c0a` zero-flash dark window init, external link handoff to OS browser, native System Tray (`Show Zenko`, `Hide to Tray`, `Reload Workspace`, `Open in Browser`, `Quit Zenko`), close-to-tray 24/7 background persistence, and headless `--check` self-verification.
  - Added `just desktop`, `just desktop-build`, `just desktop-release`, and `just desktop-install` (installs `~/.local/bin/zenko-desktop`, `~/.local/share/applications/zenko.desktop`, and hicolor Kitsune app icons).

## [0.1.293] - 2026-12-24

Fixed all 7 real-world schema, SQL, forecasting, and chart layout bugs uncovered during live 3-scenario end-to-end Zenko ZData agent dogfooding (`01MAMCT6MNANYAMYT9PKQ54G45`, `01MAMCYCJHAEXYMG4ZAG4E7F7G`, `01MAMD1TT3A8X8RQMFE2DQAQEV`, `01MAMDVQ3J13823CS1E1P8Y530`).

### Live-Agent ZData Hardening & Visual Polish (`crates/zenko-zdata/src/{sql,bi_bridge,lib}.rs`, `crates/zenko-tools/src/zdata_tool.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-zcraft/src/charts.rs`, `crates/zenko-zstudio/src/layout.rs`)
- **Schema Completeness (`zdata_tool.rs`):** Expanded `mode` enum to include `funnel` & `cohort` (alongside `mask|hash|redact|drop_column`), expanded `format` enum to include all BI/visual targets (`pdf|pptx|docx|png|webp|svg|gif|mp4|webm`), declared ergonomic `y_column` & `event_column` aliases in `ToolSpec`, and enabled `tables` in `query_sql` to accept both `{ alias: "path" }` object maps and `[{ alias, path, sheet|table }]` arrays — cutting live batch errors to `0/6`.
- **Single-File SQL `rowid` Support (`sql.rs`):** Mounted single-file `query_sql` inputs directly as real SQLite table `"data"` (enabling native `rowid` in window functions/dedup queries) with a zero-RAM `TEMP VIEW` for the filename stem.
- **Seasonal Forecast & Soundtrack Propagation (`bi_bridge.rs`, `zdata_tool.rs`, `constants.rs`):** Wired `season_length` and `chart_type` through `VisualizeSpec` & `BiReportSpec` so `forecast_chart` and `build_report(include_forecast: true)` honor explicit seasonal periods, added `has_audio: bool` to `VisualizeReceipt` (verified with an MP4 + `warm_ambient` audio muxing test), and clarified built-in pure-Rust soundtrack synthesis in `ZDATA_ENVIRONMENT_POLICY`.
- **Zero-Overlap Dense Chart Axes & Smart KPI Selection (`charts.rs`, `layout.rs`, `bi_bridge.rs`):** Added pixel-exact greedy collision avoidance for X-axis category/date labels across both ZCraft PDF charts and ZStudio PNG/SVG/MP4 charts (guaranteeing zero overlap on dense 28+ week timelines while preserving start/end ticks), and filtered primary-key/`*_id` columns out of auto-selected PPTX KPI cards and default Y-axis series.

## [0.1.292] - 2026-12-24

Shipped **Zenko ZData Wave 3 — 1-Click Pure-Rust Productivity Trifecta BI Bridge (`visualize` -> ZStudio & `build_report` -> ZCraft) + WebUI Artifact & Live Animation Surfacing**, completing all 18 actions of Zenko ZData (zero new external crates, zero Python/pandas/matplotlib, zero regex, zero production `.unwrap()`/`.expect()`/`panic!`).

### 1-Click ZData → ZStudio & ZData → ZCraft BI Bridge (`crates/zenko-zdata/src/bi_bridge.rs`, `crates/zenko-tools/src/zdata_tool.rs`, `crates/zenko-core/src/{constants,types,registry}.rs`, `crates/zenko-runtime/src/tool_eval.rs`)
- **`visualize` (ZData → ZStudio, action #17):** Compiles any supported dataset directly into publication-grade 60/30/10 ZStudio visual cards (`column`, `bar`, `line`, `area`, `pie`, `kpi_dashboard`, `forecast_chart`, or `auto`) across `png`, `webp`, `svg`, and vector `pdf` — or 2-scene animated data stories (`gif`, `mp4`, `webm` with optional built-in `soundtrack`) featuring KPI sparkline strips, smart GroupBy aggregation, Holt-Winters forecast overlays, multimodal `vision_attached` self-QA, and `hub:zdata/` vault mirroring.
- **`build_report` (ZData → ZCraft, action #18):** Automatically profiles a dataset, computes Pearson correlations, runs MAD anomaly detection, runs optional Holt-Winters forecasting, compiles a primary chart, and emits a complete multi-section Executive BI Report in **`pdf`** (with TOC + vector charts + tables), **`pptx`** (widescreen 16:9 deck with KPI metrics, native editable DrawingML chart, speaker notes & fade transitions), **`docx`**, **`xlsx`** (multi-sheet workbook with embedded chart + `Raw Data`), or **`md`** — mirrored directly into `hub:zdata/`.
- **WebUI Artifact Cards & Live Media Generation Animations (`webui/src/lib/{zcraft-links,media-generation}.ts`, `webui/src/components/chat/{ZCraftArtifactCard,AgentResponseFlow,ChatCnToolRenderer}.tsx`):** Wired `zdata` file outputs (`visualize`, `build_report`, `convert`, `redact_pii`, `query_sql`, `transform`, `forecast`, `cluster`) into interactive chat preview/download cards and live media generation animations during `zdata(action="visualize")` renders.
- **Catalog & Eval Benchmark:** 56-tool catalog audit hits `Top-1 = 37/38 (97.4%)`, `Recall@3 = 38/38 (100.0%)`, `MRR = 0.987`, `sibling_collisions = 0`, `black_hole_tools = 0`, `schema_issues = 0`.

## [0.1.291] - 2026-12-24

Shipped **Zenko ZData Wave 2 — Pure-Rust Statistical Modeling, Anomaly Detection, OLS Regression, A/B Hypothesis Testing, Holt-Winters Forecasting, K-Means++ Clustering & Cohort/Funnel Analytics** (7 new actions on `zdata`, zero new external crates, zero Python/scipy/sklearn, zero regex, zero production `.unwrap()`/`.expect()`/`panic!`).

### Pure-Rust Statistical & Forecasting Engines (`crates/zenko-zdata/src/stats/{mod,correlate,anomalies,regression,hypothesis,forecast,cluster,cohort}.rs`, `crates/zenko-tools/src/zdata_tool.rs`, `crates/zenko-core/src/{constants,types,registry}.rs`, `crates/zenko-runtime/src/tool_eval.rs`)
- **Special Functions & Linear Algebra Core (`stats/mod.rs`):** Pure-Rust Abramowitz-Stegun normal CDF, Acklam inverse normal CDF, Lanczos `ln_gamma`, Lentz continued-fraction regularized incomplete beta $I_x(a, b)$ for exact Student-t & Fisher-F p-values, Cornish-Fisher + bisection Student-t critical values, fractional average-rank computation, deterministic SplitMix64 PRNG, and numerically stable Householder QR least-squares solver (`householder_qr_ols` + upper-triangular Gram inverse).
- **Correlation Matrix (`correlate`, `stats/correlate.rs`):** Pairwise Pearson $r$ & Spearman $\rho$ (fractional tie-adjusted ranks) across selected or all numeric columns with exact two-tailed p-values and ranked strongest positive/negative pairs.
- **Anomaly Detection (`detect_anomalies`, `stats/anomalies.rs`):** Robust MAD Modified Z-score (with automatic fallback when $\text{MAD} = 0$), Tukey IQR fences, and trailing-window Rolling Z-score for non-stationary time-series spike/drop detection with labeled top anomalies.
- **OLS Multiple Linear Regression (`regress`, `stats/regression.rs`):** Householder QR regression outputting intercept + per-feature coefficients, standard errors, exact t-stats & two-tailed p-values, standardized betas, $R^2$, Adj-$R^2$, RMSE, MAE, F-test, residual quantiles, and out-of-sample `predict_rows` with exact 95% prediction intervals.
- **A/B & Hypothesis Testing (`ab_test`, `stats/hypothesis.rs`):** Welch's unequal-variance t-test (Welch-Satterthwaite df + Cohen's $d$), Two-Proportion Z-test (pooled p-value + unpooled CI + Cohen's $h$ + 80%-power sample sizing), and tie-corrected Mann-Whitney U test (rank-biserial $r$). Works on both DataFrame columns (`auto` binary vs continuous dispatch) and zero-file direct conversion counts.
- **Time-Series Forecasting (`forecast`, `stats/forecast.rs`):** Simple, Holt Damped Trend, and Holt-Winters Additive/Multiplicative Exponential Smoothing with sample-ACF seasonality auto-detection, deterministic coarse-to-fine SSE grid search, BIC model selection (`auto`), automatic daily/weekly/monthly ISO date extrapolation, 80%/95% horizon-widening prediction intervals, and optional export to `.csv`/`.xlsx`/`.json`.
- **Deterministic K-Means++ Clustering (`cluster`, `stats/cluster.rs`):** Z-score standardized features, SplitMix64 K-Means++ seeding, Lloyd convergence, subsampled Silhouette scoring with automatic Silhouette-optimal $K$ selection (when `k` is omitted), unscaled cluster profiles, and optional `cluster_id`-labeled dataset export to `hub:zdata/`.
- **Cohort Retention & Conversion Funnels (`cohort_funnel`, `stats/cohort.rs`):** Strict sequential conversion funnel analysis (with user deduplication & worst drop-off step identification) plus day/week/month period-over-period user cohort retention matrices.
- **Catalog & Eval Verification:** All 16 `zdata` actions wired with read-only/mutating scoping for Plan Mode & subagents; 56-tool catalog benchmark achieves `Top-1 = 36/37 (97.3%)`, `Recall@3 = 37/37 (100.0%)`, `MRR = 0.986`, `sibling_collisions = 0`, `black_hole_tools = 0`, `schema_issues = 0`.

## [0.1.290] - 2026-12-24

Shipped **Zenko ZData Wave 1 (`crates/zenko-zdata` + deferred `zdata` tool)** — a 100% pure-Rust local data science, multi-file ANSI SQL analytics, Welford statistical profiling, zero-regex PII redaction, and declarative ETL engine completing Zenko's pure-Rust Productivity Trifecta (**ZCraft + ZStudio + ZData** with zero new external crates, zero Python/pandas, zero regex, and zero production `.unwrap()`/`.expect()`/`panic!`).

### Pure-Rust Local Data Science & Multi-File SQL Engine (`crates/zenko-zdata`, `crates/zenko-tools/src/zdata_tool.rs`, `crates/zenko-core/src/{constants,types,registry}.rs`, `crates/zenko-webui/src/api/zcraft.rs`, `crates/zenko-runtime/src/tool_eval.rs`)
- **Columnar `DataFrame` IR & Zero-Regex Multi-Format I/O (`crates/zenko-zdata/src/{constants,error,frame}.rs`):** Added bounded-RAM columnar `DataFrame` (`MAX_DATA_FILE_BYTES = 64 MiB`, `MAX_DATA_ROWS = 250_000`, `MAX_DATA_COLS = 512`) with deterministic RFC-4180 CSV/TSV byte-state-machine parsing (auto-delimiter `,`/`\t`/`;`/`|`, UTF-8 BOM, currency/date/timestamp/numeric type inference), recursive dot-flattening JSON/NDJSON/wrapper-object ingestion, native `.xlsx` reading/writing/sheet-listing via `zenko-zcraft`, GitHub-Flavored Markdown pipe-table I/O, and strict read-only SQLite 3 loading/exporting.
- **Single-Pass Welford Statistical Profiler & Data Quality Auditor (`crates/zenko-zdata/src/profile.rs`):** Computes min/max/sum/mean/stddev/skewness/kurtosis, linear-interpolated `p01..p99` quantiles, IQR, 10-bin histograms, categorical cardinality/uniqueness/top-K/Shannon entropy, duplicate row count, primary-key candidates, PII hints, and automated data quality warnings.
- **Zero-Regex Deterministic PII Scanner & Redactor (`crates/zenko-zdata/src/pii.rs`):** Byte-state-machine scanner detecting emails, Luhn mod-10 checksum-validated credit cards, US SSNs, phone numbers, IPv4 addresses, and API keys/secrets with four non-destructive redaction modes (`mask`, deterministic SHA-256 `hash`, `redact` placeholders, and `drop_column`).
- **Multi-File In-Memory ANSI SQL Analytics (`crates/zenko-zdata/src/sql.rs`):** Mounts heterogeneous datasets (CSV + JSON + XLSX + Markdown + SQLite) in one bounded-cache (`16 MiB`) `:memory:` SQLite 3 session supporting CTEs, Window Functions, `JOIN`, `GROUP BY`, `HAVING`, and zero-RAM single-file `data` alias view — guarded by a zero-regex SQL lexical scanner (blocking `DROP`/`DELETE`/`INSERT`/`ATTACH`/`PRAGMA`/multi-statement `;`), `PRAGMA query_only = ON`, and a `5_000_000`-step `progress_handler` circuit breaker.
- **Declarative ETL Pipeline & Dataset Diff Engine (`crates/zenko-zdata/src/transform.rs`):** Added 14 ordered non-destructive `TransformOp`s (`select`, `drop`, `rename`, `cast`, `fill_null` [`value|mean|median|mode|ffill|bfill`], `drop_nulls`, `dedup`, `filter` [12 operators], `sort`, `limit`, `sample` [SplitMix64 Fisher-Yates], `derive` [15 math/string/date ops], `pivot` [`sum|mean|count|min|max`], `redact_pii`) plus key-based/row-index `diff_datasets` with schema drift and numeric deltas.
- **Deferred `zdata` Tool & `hub:zdata/` Vault (`crates/zenko-tools/src/zdata_tool.rs`, `zenko-core`, `zenko-webui`, `zenko-runtime`):** Registered 9 actions (`profile`, `preview`, `query_sql`, `transform`, `scan_pii`, `redact_pii`, `diff_datasets`, `convert`, `list_tables`), read-only/mutating scoping for Plan Mode & subagent roles, `hub:zdata/` vault mirroring & WebUI preview/download root, and `tool_eval` discovery benchmarks (`Top-1 = 35/36 = 97.2%`, `Recall@3 = 36/36 = 100.0%`, `MRR = 0.986`).
- **Catalog Health Polish (`crates/zenko-tools/src/zstudio_tool.rs`):** Tightened `zstudio`'s `ToolSpec.description` to clear a `BlackHoleTool` catalog health alert (`sibling_collisions=0`, `black_hole_tools=0`, `schema_issues=0` across all 56 built-in tools).

## [0.1.289] - 2026-12-24

Fixed `tool_search` `toolset: "all"` over-activation so semantic queries, explicit `names`, and bare `toolset: "all"` calls remain strictly bounded within `limit` instead of dumping all 46 deferred tools into the prompt.

### Tool Search Scope & Limit Enforcement (`crates/zenko-tools/src/{lib,context_tools}.rs`)
- **Declarative 5-Arm Scope Dispatch (`select_deferred_by_scope_with_overrides`):** Replaced the unconditional `if activate_all { true }` branch with an explicit `match (!names.is_empty(), trimmed_query, toolset, activate_all)`:
  - `query + toolset: "all"` now runs Goldilocks hybrid retrieval across all permitted domains strictly bounded by `limit`.
  - `query + toolset: Some(ts)` scopes Goldilocks hybrid retrieval strictly to domain `ts` (`search_deferred_goldilocks_in_toolset`).
  - `names + toolset: "all"` narrows strictly to the requested tool names.
  - Bare `toolset: "all"` (no `query`, no `names`) sorts deterministically and truncates to `limit`.
- **Schema Clarification (`context_tools.rs`):** Updated `tool_search`'s `toolset` property description to clarify it acts as a domain filter (`all` searches across all permitted domains within `limit`).

## [0.1.288] - 2026-12-24

Fixed five real-world schema and serialization bugs uncovered during live end-to-end Zenko agent verification across ZStudio ArtCraft Waves 1–4.

### Live-Agent Dogfooding Fixes (`crates/zenko-zstudio/src/{scene,layout,project,vfx,timeline,photo_ops,nle,constants,lib}.rs`, `crates/zenko-tools/src/zstudio_tool.rs`, `crates/zenko-core/src/constants.rs`)
- **Fixed `BoxStyle` Flatten Collision on `MaskedGroup` & `Repeater` (`scene.rs`, `layout.rs`, `project.rs`):** Removed the redundant `radius` fields from `SceneNode::MaskedGroup` and `SceneNode::Repeater` so both read `style.radius` directly — eliminating duplicate `"radius"` keys that previously broke `.zstudio.json` deserialization on `inspect`/`patch`/`undo`/`redo`. Added `skip_serializing_if = "Option::is_none"` on `BoxStyle` fields for cleaner, smaller `.zstudio.json` files.
- **Ergonomic Serde Aliases for LLMs/SLMs (`vfx.rs`, `timeline.rs`, `photo_ops.rs`, `project.rs`, `zstudio_tool.rs`):** Added `#[serde(alias = "pingpong")]` on `LoopMode::PingPong`, `target`/`id` aliases on `MotionTrack::target_id` and `ProjectPatchOp` targets, `x`/`y`/`rotation` aliases on `MotionProperty`, `radius`/`width` aliases and sensible defaults on `PhotoOp::{RoundedCorners, Border}`, automatic `"kind"` → `"op"` normalization on `edit_image` and `patch_project`, and automatic flattening of nested `props`/`fields`/`patch` maps inside `set_node`.
- **Small Inline Video Overlay Badges & Soundtrack Visibility (`constants.rs`, `nle.rs`, `zstudio_tool.rs`):** Lowered `MIN_CANVAS_DIM` from `32` to `16` px, defaulted inline `NleOverlay::canvas` background to transparent (`#00000000`) and padding to `0.0` when omitted, and promoted built-in zero-dependency `soundtrack` synthesis + `repeater` child-centering directly into `ToolSpec.description` and `ZSTUDIO_ENVIRONMENT_POLICY`.

## [0.1.287] - 2026-12-24

Shipped **Zenko ZStudio ArtCraft Wave 4 — Patchable `.zstudio.json` Project Command Bus (`patch_project`) + Nonlinear Video Editor (`edit_video`) & OpenTimelineIO (`.otio`) Export** (inspired by `storytold/filmcraft` & `storytold/*craft`, zero new external crates, zero regex).

### Patchable `.zstudio.json` Projects, Nonlinear Video Editor & OpenTimelineIO Export (`crates/zenko-zstudio/src/{project,nle,lib}.rs`, `crates/zenko-core/src/{types,constants}.rs`, `crates/zenko-tools/src/zstudio_tool.rs`, `webui/src/{lib/{media-generation,zcraft-links}.ts,components/chat/ZCraftArtifactCard.tsx}`)
- **Patchable `.zstudio.json` Project Command Bus (`project.rs`, `zstudio_tool.rs`):** Added `patch_project` (action #21, aliases `project`/`studio_project`/`edit_project`/`undo_project`/`redo_project`) storing iterative Canvas and Motion projects under `hub:zstudio/projects/<slug>.zstudio.json` with transactional all-or-nothing multi-op patching (`set_theme`, `set_title`, `set_dimensions`, `set_fps`, `set_background`, `set_node`, `replace_node`, `add_layer`, `remove_node`, `add_scene`, `remove_scene`, `update_scene`, `reorder_scenes`, `add_track`, `remove_tracks`, `add_caption`, `clear_captions`), bounded 16-snapshot `undo`/`redo` history, compact `inspect` node-ID inventory, `list`, and single-shot `render: true` export.
- **Nonlinear Video Editor (`nle.rs`, `zstudio_tool.rs`):** Added `edit_video` (action #22, aliases `video_edit`/`nle`/`trim_video`/`stitch_video`/`grade_video`/`export_otio`) supporting multi-clip trimming, splitting, stitching with transitions (`cut`, `crossfade`, `fade_black`, `wipe_left`, `wipe_up`, `slide_left`, `iris`), speed ramping (`0.25x..=4.0x` with chained pitch-safe `atempo`), crop/rotate/flip/aspect-safe letterbox reflow, per-clip & master color grading (all 6 ZStudio presets + exposure/contrast/saturation/gamma + `.cube` 3D LUTs), timed PNG/WebP or inline ZStudio vector `overlays`, and built-in pure-Rust `soundtrack`/`bgm_path`/`sfx_events` audio mixing. Ships with BOTH a zero-shell-injection structured FFmpeg filtergraph DAG backend and a 100% pure-Rust GIF/WebP/PNG clip NLE engine fallback.
- **OpenTimelineIO (`Timeline.1` `.otio`) Export (`nle.rs`, `zstudio_tool.rs`):** Added `export_nle_to_otio_json` and `export_motion_to_otio_json` generating industry-standard `Timeline.1` `.otio` timelines (`Track.1`, `Clip.2`, `RationalTime.1`, `Transition.1`, `LinearTimeWarp.1`, `Marker.2` captions) via `export_otio: true` on `create_video`, `edit_video`, and `patch_project` (or standalone `format: "otio"`), ready to open directly in DaVinci Resolve, Premiere Pro, Kdenlive, or Blender VSE.
- **WebUI Surfacing (`media-generation.ts`, `zcraft-links.ts`, `ZCraftArtifactCard.tsx`):** Wired `patch_project` and `edit_video` into live media generation animations, action aliases, vault card labels (`Updated Studio Project`, `Edited Video`), and inline video/image surfacing.

## [0.1.286] - 2026-12-24

Shipped **Zenko ZStudio ArtCraft Wave 3 — After-Effects VFX & Procedural Motion Powerups (`vfx.rs`: Stateless Procedural Particles, Animated Clip-Mask Track Mattes, `LoopMode` & Declarative `MotionExpression`s)** (inspired by `storytold/effectcraft`, zero new external crates, zero regex).

### Procedural Particle Emitter, Animated Track Mattes, Loop Modes & Motion Expressions (`crates/zenko-zstudio/src/{vfx,scene,layout,render_raster,render_svg,vector_ops,timeline,lib}.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/zstudio_tool.rs`)
- **Stateless, Frame-Seekable Procedural Particles (`vfx.rs`, `scene.rs`, `layout.rs`, `timeline.rs`):** Added `SceneNode::Particles` with 8 analytical zero-state presets (`confetti`, `snow`, `sparks`, `stars`, `bokeh`, `bubbles`, `float_text`, `embers`) and 7 shapes (`dot`, `star`, `confetti`, `ring`, `diamond`, `sparkle`, `glyph`). Because every particle's position, spin, scale, and fade is solved analytically from `(seed, index, time_sec)`, multi-core parallel frame rendering and arbitrary timestamp seeking produce bit-identical results with zero simulation drift, and `time_sec` auto-binds to `global_sec` in multi-scene timelines.
- **Animated Track Mattes & Clip Masks (`vfx.rs`, `scene.rs`, `layout.rs`, `render_raster.rs`, `render_svg.rs`, `vector_ops.rs`):** Added `SceneNode::MaskedGroup` + `DrawCmd::PushClip`/`DrawCmd::PopClip` supporting arbitrary SVG `mask_path` polygons/curves or 6 built-in reveal presets (`wipe_left`, `wipe_right`, `wipe_up`, `wipe_down`, `circle_iris`, `rounded_rect`) driven by `MotionProperty::Progress` across PNG/WebP (`vello_cpu` clip layers), standalone SVG (`<clipPath>` + `<g>`), and direct Vector PDF (`krilla` `push_clip_path`). Hardened `StudioRasterSession`'s static-prefix dirty-layer cache so `shared_prefix` always splits at a balanced clip depth (`clip_depth == 0`) with verified $\le 1$ LSB pixel parity.
- **Zero-Regex `LoopMode` & Declarative `MotionExpression`s (`vfx.rs`, `timeline.rs`, `constants.rs`, `zstudio_tool.rs`):** Extended `MotionTrack` with After-Effects-style `loop_mode` (`clamp`, `cycle`, `pingpong`, `continue`) and 5 declarative zero-regex procedural expressions (`wiggle` multi-octave fBm, `sine`, damped `bounce`, BPM/beat-grid `beat_pulse`, and `linear_rate`), plus recursive track/visualizer/particle traversal into `MaskedGroup` and `Repeater` children.

## [0.1.285] - 2026-12-24

Shipped **Zenko ZStudio ArtCraft Wave 2 — Pro Vector Engine (`vector_ops.rs`: Planar Path Booleans, Offset Path, `Repeater`, `TextOnPath` & Direct Vector PDF Export)** (inspired by `storytold/vectorcraft`, zero new external crates, zero regex).

### Pro Vector Pathfinder, Symmetry Repeaters, Curved Typography & Vector PDF (`crates/zenko-zstudio/src/{vector_ops,scene,layout,render_raster,render_svg,timeline,constants,lib}.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/zstudio_tool.rs`, `webui/src/lib/media-generation.ts`)
- **Planar-Arrangement Path Booleans & Offset Path (`vector_ops.rs`):** Implemented exact multi-path boolean ops (`PathBooleanOp`: `unite`, `subtract`, `intersect`, `exclude`) via de Casteljau adaptive curve flattening, pairwise edge-intersection subdivision, midpoint-normal winding-number classification, and closed contour stitching — plus miter-limited bevel **Offset Path** expansion/contraction (`offset_bez_path`) and Ramer-Douglas-Peucker **Path Simplification** (`simplify_bez_path`).
- **3 New Declarative Vector `SceneNode`s (`scene.rs`, `layout.rs`, `render_raster.rs`, `render_svg.rs`, `timeline.rs`):**
  - `path_boolean`: Composes arbitrary compound vector shapes, cutouts, crescents, and icons with optional `offset_px` and `simplify_px`.
  - `repeater`: Declarative `radial`, `grid`, `mirror_x`, `mirror_y`, and `mirror_xy` symmetry/tiling transforming any child node with optional rotation, progressive `scale_step`, and `opacity_step`.
  - `text_on_path`: Arc-length parameterized (`PathSampler`) curved, circular, and arched typography rendered pixel-consistently across PNG, WebP, SVG, Video, and PDF via `DrawCmd::RotatedText`.
- **Direct Pure-Rust Vector PDF Export (`vector_ops.rs`, `constants.rs`, `zstudio_tool.rs`, `media-generation.ts`):** Added `StudioImageFormat::Pdf` (`format: "pdf"`) reusing workspace `krilla` + embedded TrueType fonts, cubic Bezier vector paths, linear/radial gradients, and rotated glyphs so ZStudio posters, badges, diagrams, and HTML compiles export directly as crisp print-ready Vector PDFs (opening cleanly in the Global Preview Sidebar).

## [0.1.284] - 2026-12-24

Shipped **Zenko ZStudio ArtCraft Wave 1 — Pure-Rust Photo & Pixel Pipeline (`edit_image`) + Static-Layer Dirty-Prefix Frame Caching** (inspired by `storytold/photocraft` & `storytold/filmcraft`, zero new external crates, zero regex).

### Non-Destructive Photo Pipeline & Static-Layer Caching (`crates/zenko-zstudio/src/{photo_ops,render_raster,lib}.rs`, `crates/zenko-core/src/{types,constants}.rs`, `crates/zenko-tools/src/zstudio_tool.rs`, `webui/src/{lib/{zcraft-links,media-generation}.ts,components/chat/ZCraftArtifactCard.tsx}`)
- **Pure-Rust Photo & Pixel Engine (`photo_ops.rs`):** Added `RgbaImage` native PNG/WebP/GIF decoder & PNG/WebP encoder (plus optional host `ffmpeg` fallback for JPEG/TIFF), **16 Photoshop/W3C blend modes** (`normal`, `multiply`, `screen`, `overlay`, `soft_light`, `hard_light`, `color_dodge`, `color_burn`, `darken`, `lighten`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`), **Fritsch-Carlson monotone cubic spline Curves** (256-entry LUT), **Levels & Auto-Levels** (cumulative histogram percentiles), **Oklab perceptual adjustments** (`exposure`, `brightness`, `contrast`, `saturation`, `vibrance`, `temperature`, `tint`, `gamma`, `hue_deg`), **3-way Lift/Gamma/Gain color grading + 6 built-in presets** (`obsidian_cinema`, `vermilion_warm`, `arctic_cool`, `matte_film`, `high_contrast_bw`, `golden_hour`), zero-regex Adobe **`.cube` 3D LUT tetrahedral interpolation**, $O(W\times H)$ 3-pass separable Box-Gaussian **Blur**, detail-preserving **Unsharp Mask / Smart Sharpen**, **Vignette**, seeded **Film Grain**, **60/30/10 Duotone**, anti-aliased **SDF Rounded Corners**, **Border**, Oklab **Chroma-Key** background removal, **Area-Average Resize**, **Crop**, **Auto-Trim**, **Rotate**, **Flip**, and multi-layer **`overlay`** compositing.
- **Static-Prefix Dirty-Layer Caching (`render_raster.rs`):** Added deterministic FNV-1a display-list fingerprinting (`StudioRasterSession`) caching both full hold frames and unchanged static command prefixes, compositing only moving dynamic layers via premultiplied `composite_premul_source_over` with verified $\le 1$ LSB pixel parity against fresh renders.
- **Tool, Policy & WebUI Surfacing (`types.rs`, `constants.rs`, `zstudio_tool.rs`, WebUI):** Added `edit_image` (action #20, aliases `photo_edit`/`filter_image`/`grade_image`/`retouch`) with jailed overlay/LUT resolution, before/after histogram telemetry, vault mirroring, multimodal preview attachment, and inline WebUI animation/surfacing.

## [0.1.283] - 2026-12-24

Fixed the video player Play/Pause icon collision bug where playing and paused states showed the exact same play-triangle button in the default `itshover` icon pack.

### Video Player Play/Pause & Icon Pack Fix (`webui/src/lib/{icon-packs.ts,themed-lucide.tsx}`, `webui/src/components/{beui/ZenkoIcon.tsx,ui/ZenkoVideoPlayer.tsx}`)
- **Fixed `itshover` Stop/Play/Pause Glyphs (`icon-packs.ts`):** Corrected the mis-mapped `itshover.stop` glyph (which previously contained a play triangle instead of a stop square) and added dedicated `itshover.play` (triangle) and `itshover.pause` (dual vertical bars) glyphs.
- **Dedicated `pause` Icon Slot (`themed-lucide.tsx`, `ZenkoIcon.tsx`, `ZenkoVideoPlayer.tsx`):** Decoupled `Pause` from the `'stop'` slot (`createThemedIcon('pause', PauseRaw)`), added explicit pixel-pack `play` and `pause` SVGs, and keyed the `ZenkoVideoPlayer` Play/Pause icon cleanly so every icon pack renders distinct Play (`▶`), Pause (`||`), and Stop (`■`) controls.

## [0.1.282] - 2026-12-24

Separated Image/SVG vs Video customization controls in Appearance Studio, fixed broken media frame chrome (borders, corner radius, background), replaced native browser video controls with a custom 60/30/10 theme-bound `ZenkoVideoPlayer`, resolved hover-button overlap and silent video audio (session `01MAKMQJAWKYZ3HX0THQWNWMRT`), and extended live media generation animations & chat surfacing to Python/shell/`write_file` renders.

### Separate Image/SVG & Video Customization, Frame Chrome & Custom Video Player (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/{lib/{types,api,themed-lucide,media-generation}.ts,components/{ui/ZenkoVideoPlayer.tsx,beui-kit/components/agents/image-generation.tsx,chat/{MediaGenerationSurface,AgentResponseFlow,ChatCnToolRenderer}.tsx,preview/{GlobalPreviewContext,GlobalPreviewSidebar}.tsx,ui/chatcn/markdown.tsx,views/ChatCnRichPreviews.tsx}}`)
- **Separate Image/SVG & Video Studio Controls (`ui.rs`, `studio_schema/{mod,tree}.rs`, `ChatCnRichPreviews.tsx`):** Split `Media Generation Animations` into two independent Customization Studio panels under Chat Page → Markdown & Rich Content: **Image & SVG Generation** (`chatcn_image_generation`) and **Video & Motion Generation** (`chatcn_video_generation`), each with its own toggle, animation variants, canvas size, resolution badge visibility, interactive pointer setting, prompt caption toggle, dedicated live preview, and independent surface chrome (`component_chrome.chatcn_image_generation` & `component_chrome.chatcn_video_generation`).
- **Fixed Borders, Corner Radius & Background Chrome (`image-generation.tsx`, `MediaGenerationSurface.tsx`):** Moved `chromeClass` directly onto the inner media frame (`frameClassName` / `role="img"` frame) instead of the outer caption wrapper, and switched all active rendering overlays and `<img>` elements to `bg-transparent` so customized borders, corner radii, custom backgrounds, opacity, and frosted glass blur render accurately.
- **Custom 60/30/10 `ZenkoVideoPlayer` (`ZenkoVideoPlayer.tsx`, `themed-lucide.tsx`, `MediaGenerationSurface.tsx`, `GlobalPreviewSidebar.tsx`):** Replaced browser-native cyan/blue `<video controls>` in both Chat Page and Global Preview Sidebar with a pure theme-bound player (`--bg`, `--surface`, `--fg`, `--muted`, `--border`, `--accent`), **unmuted by default** (`defaultMuted={false}`), featuring Play/Pause, accent seek bar, tabular timecode, mute/unmute + expandable volume slider, fullscreen toggle, and 3 customizable styles (`floating_pill`, `minimal_bar`, `cinema_dock`).
- **Zero Hover Overlap & Hover-Only Resolution Badges (`image-generation.tsx`, `MediaGenerationSurface.tsx`):** Repositioned hover actions (`Open in Preview Sidebar`, `Open in desktop app`, `Download`) to `top-2.5 right-2.5` (completely clear of bottom video controls) and moved the resolution/FPS pill to `top-2.5 left-2.5` defaulting to `hover_only` (customizable as `hover_only`, `always`, or `hidden`).
- **Live Animations & Chat Surfacing for Python / Shell / `write_file` Renders (`media-generation.ts`, `AgentResponseFlow.tsx`, `ChatCnToolRenderer.tsx`):** Extended deterministic zero-regex media classification and path extraction (`normalizeRenderedMediaPath`, `extractMediaFilePathFromCommand`) so `write_file`, `shell_exec` (Python/PIL/matplotlib/SVG/FFmpeg/ImageMagick), and `script_block` media renders animate while running and surface inline directly in the chat page (ignoring read-only probes like `ffprobe`/`ls` and non-zero exit failures).

### Session `01MAKMQJAWKYZ3HX0THQWNWMRT` Root-Cause Fixes & ZStudio Procedural Soundtracks (`crates/zenko-zstudio/src/{audio_dsp,lib}.rs`, `crates/zenko-tools/src/{zstudio_tool,lib}.rs`, `crates/zenko-core/src/constants.rs`)
- **Pure-Rust Procedural Soundtracks & Loudness Fix (`audio_dsp.rs`, `zstudio_tool.rs`):** Added 6 built-in zero-dependency procedural audio beds (`SoundtrackKind`: `warm_ambient`, `lofi_pad`, `purr_lullaby`, `pulse_synth`, `cinematic_swell`, `soft_rain` via `soundtrack` param), fixed `mix_voice_bgm_and_sfx` so standalone BGM/soundtracks without voiceover play at full `-16 LUFS` instead of double-attenuated `-34 LUFS`, and wired `voiceover`/`narration`/`soundtrack`/`auto_sfx`/`bgm_path`/`sfx_events` into `render_html` browser-captured videos so videos actually carry audible AAC/PCM audio tracks.
- **`tool_search` Scope Narrowing & Compact `ZSTUDIO_ENVIRONMENT_POLICY` (`tools/lib.rs`, `constants.rs`):** Fixed `select_deferred_by_scope_with_overrides` so passing explicit `names` together with a `toolset` (e.g. `names=["zstudio"], toolset="core_fs"`) narrows strictly to `names` instead of OR-dumping every tool in `toolset`, and added built-in audio params + compact `SceneNode`/`layers` syntax guidance to `ZSTUDIO_ENVIRONMENT_POLICY` to eliminate wasted source-grepping turns.

## [0.1.281] - 2026-12-24

Fixed Turn-1 zero-tool false-positive stripping (session `01MAJ70DF9FXCWMDXHCQVFNC62`) where explicit `zstudio` / media / document prompts were stripped of all tools, and strengthened `tool_search` visual media retrieval.

### Turn-1 Tool Availability & ZStudio Discovery (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-runtime/src/{orchestrator/triage.rs,runtime/turn.rs,tool_eval.rs}`, `crates/zenko-tools/src/lib.rs`)
- **Strict Positive Phatic-Greeting Allowlist (`constants.rs`, `triage.rs`):** Replaced the fragile open-ended `CHAT_FAST_PATH_ACTION_CUES` denylist with a closed positive allowlist (`CHAT_FAST_PATH_PHATIC_WORDS`, `CHAT_FAST_PATH_MAX_WORDS = 6`, `CHAT_FAST_PATH_MAX_CHARS = 48`) rejecting digits, non-ASCII, and structural markers. Imperative requests, media verbs (`make`, `render`, `generate`, `draw`), and tool names (`zstudio`, `zcraft`, MCP tools) now always keep all eager tools and `<deferred_tools>` attached on Turn 1.
- **Dynamic Registered-Tool Guard (`zenko-tools/src/lib.rs`, `turn.rs`):** Added `ToolRegistry::prompt_mentions_registered_tool` (checking all live registered tools and canonical aliases with zero hardcoding) as defense-in-depth on `fresh_chat_fast_path`.
- **ZStudio Retrieval Cluster & Eval Coverage (`constants.rs`, `tool_eval.rs`, `registry.rs`):** Added media extensions (`webp`, `gif`, `apng`, `mp4`, `webm`, `srt`, `vtt`, `wav`) to `TOOL_FORMAT_PRESERVE_EXTENSIONS`, added ZStudio concept cluster #35 (`TOOL_CONCEPT_CLUSTERS`), added ZStudio queries to `FULL_CATALOG_DISCOVERY_CASES`, deduplicated `TOOL_ZCRAFT` in `explorer`/`architect`, and added `TOOL_ZSTUDIO` to `critic`.

## [0.1.280] - 2026-12-23

Shipped **Progressive Media Generation Animations (`@beui/image-generation` + 5 Image/SVG & 5 Cinema Video Variants + Full Customization Studio Controls)** across ZStudio renders, external/MCP image & video tools, direct image/video models, and Markdown images.

### Progressive Image, SVG & Video Render Animations (`webui/src/components/beui-kit/components/agents/image-generation.tsx`, `webui/src/lib/media-generation.ts`, `webui/src/components/chat/{MediaGenerationSurface,AgentResponseFlow,ChatStream,ChatCnToolRenderer}.tsx`, `webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`)
- **Official `@beui/image-generation` Integration (`beui-kit/components/agents/image-generation.tsx`):** Added the official beUI interactive Canvas 2D magnetic dither-field component (`ImageGeneration`, `BeuiDitherField`, `BeuiDitherMark`) cleanly adapted to Zenko's 60/30/10 CSS theme tokens (`--bg`, `--surface`, `--fg`, `--muted`, `--border`, `--accent`), `IconSwap`, blur-to-sharp reveal, and `prefers-reduced-motion`.
- **5 Image/SVG & 5 Cinema Video Animation Variants (`MediaGenerationSurface.tsx`):** Built a unified zero-layout-shift progressive rendering surface with declarative dispatch across **5 Image/SVG variants** (`beui_dither`, `diffusion_veil`, `laser_scanline`, `pixel_matrix`, `aurora_shimmer`) and **5 dedicated Video/Motion variants** (`beui_cinema_dither` with sprocket rails/SMPTE timecode/scrubber, `filmstrip_frames`, `timeline_waveform`, `shutter_aperture`, and `scan_reel`).
- **Live Chat, Tool Trace, Model & Markdown Wiring (`media-generation.ts`, `AgentResponseFlow.tsx`, `ChatStream.tsx`, `ChatCnToolRenderer.tsx`, `markdown.tsx`, `zcraft-links.ts`):** Automatically detects and animates running `zstudio` renders (images, SVGs, diagrams, HTML cards, animations, videos), third-party/MCP image & video tools (`generate_image`, `generate_video`, `imagen`, `flux`, `dall_e`, `sora`, `veo`, etc.), direct image/video generation chat models while streaming, and progressive Markdown `<img>` loads (including safe inert base64 raster `data:image/*` on `src`), seamlessly transitioning into interactive inline media previews with Global Preview Sidebar, desktop open, and download actions.
- **Customization Studio Controls & Live Sandbox (`ui.rs`, `studio_schema/{mod,tree}.rs`, `ChatCnRichPreviews.tsx`):** Added the `Media Generation Animations` (`chatcn_media_generation`) panel under Chat Page → Markdown & Rich Content with toggles, 5 image/SVG style cards, 5 video style cards, canvas size (`compact`/`balanced`/`fluid`), interactive pointer toggle, prompt/resolution toggle, independent surface chrome, and a live interactive Image/Video + stage switcher preview (`Generating` / `Refining` / `Complete` / `Error`).

## [0.1.279] - 2026-12-23

Shipped **Zenko ZStudio Hybrid HTML + CSS + Tailwind Rendering Engine (`render_html`)** combining a zero-regex pure-Rust HTML/CSS/Tailwind compiler with an automatic headless `zenko-browser` escape hatch for advanced web graphics (`<canvas>`, `<script>`, `backdrop-filter`, 3D CSS, `@keyframes`) and zero new external crates.

### Hybrid HTML/CSS/Tailwind Compiler & Headless Browser Escape Hatch (`crates/zenko-zstudio/src/{html_compile,render_raster,lib}.rs`, `crates/zenko-core/src/{types,constants}.rs`, `crates/zenko-tools/src/{zstudio_tool,lib}.rs`, `webui/src/{lib/zcraft-links.ts,components/chat/ZCraftArtifactCard.tsx}`)
- **Zero-Regex Pure-Rust HTML + `<style>` CSS + Tailwind Compiler (`html_compile.rs`):** Built a recursive-descent HTML DOM tokenizer/parser, `<style>` CSS rule + `:root`/`var(--token)` resolver, and declarative Tailwind utility compiler (Flexbox, Grid, spacing, typography, radii, borders, shadows, gradients, opacity, arbitrary `[...]` values) compiling directly into ZStudio's native `SceneNode` IR for crisp SVG, PNG, and WebP rendering in milliseconds without launching any browser. Supports inline `<svg>` passthrough (`SceneNode::SvgEmbed`), `<pre>` syntax-highlighted `CodeBlock`, and semantic `data-*` upgrades (`data-fit-text`, `data-device`, `data-counter-to`, `data-visualizer`, `data-qr`, `data-progress`).
- **HyperFrames-Style `<section data-scene>` Multi-Scene Timelines (`compile_html_to_motion`):** Compiles HTML `<section data-scene data-duration="..." data-transition="..." data-entrance="..." data-caption="...">` blocks directly into multi-scene `StudioMotionSpec` timelines for GIF, APNG, Animated WebP, Animated SVG, and MP4/WebM export with Brand Kits, Kokoro TTS voiceover sync, BGM sidechain ducking, procedural SFX, and multi-aspect `variants` reflow.
- **Automatic Headless `zenko-browser` Escape Hatch (`zstudio_tool.rs`, `render_raster.rs`, `tools/lib.rs`):** Added `engine: auto|pure_rust|browser` with declarative `detect_browser_required_features` routing (`<canvas>`, `<script>`, `backdrop-filter`, CSS 3D, `@keyframes`, `clip-path`, `mix-blend-mode`). When browser rendering is selected or auto-detected, serves wrapped HTML over an ephemeral `127.0.0.1:0` loopback server with a deterministic `window.__zenkoSeek(tSec, frame, fps)` virtual-clock hook (WAAPI, GSAP, `window.renderFrame`), captures frames via an isolated headless `zstudio` tab in `zenko-browser`, bilinear-rescales & converts straight RGBA8 -> premultiplied `Pixmap` (`rgba8_to_premul_pixmap`, `encode_rgba8_to_webp`), and encodes through ZStudio's WebP/GIF/APNG/MP4 + audio DSP pipeline (falling back seamlessly to pure Rust in `auto` mode if the browser is disabled or loopback is blocked).
- **WebUI Artifact Card Integration (`zcraft-links.ts`, `ZCraftArtifactCard.tsx`):** Registered `render_html` (plus aliases `html`, `html_to_image`, `html_to_video`, `html_to_svg`) as output artifacts with clickable preview cards (`Rendered HTML`).

## [0.1.278] - 2026-12-23

Shipped **Zenko ZStudio Upgrade Wave 3 (Platform Safe-Zone QA + `Fix:` Directives, Surgical Snapshots, Pure-Rust SSIM Visual Diff Heatmaps, Reusable 60/30/10 Brand Kits, 8 Curated Motion Recipes, Multi-Aspect Social Reflow, Reference Video Pacing Extraction & SSRF-Safe Website-to-Video)** with zero new external crates.

### Agentic QA, Brand Kits, Recipes, Multi-Aspect Reflow & Capture/Diff (`crates/zenko-zstudio/src/{qa_diff,brand_recipes,storyboard,lib}.rs`, `crates/zenko-core/src/{types,constants}.rs`, `crates/zenko-tools/src/zstudio_tool.rs`, `webui/src/{lib/zcraft-links.ts,components/chat/ZCraftArtifactCard.tsx}`)
- **Platform Safe-Zone QA & Actionable `Fix:` Directives (`qa_diff.rs`, `storyboard.rs`):** Added `SafeZoneProfile` (`auto`, `youtube_16x9`, `tiktok_9x16`, `reels_9x16`, `youtube_shorts_9x16`, `square_1x1`) auditing resolved text against platform UI overlay zones and emitting explicit `Fix:` directives inside `MotionQaReport` alongside `render_storyboard`.
- **Surgical Frame Snapshots & Pure-Rust SSIM Visual Diff (`qa_diff.rs`, `zstudio_tool.rs`):** Added `snapshot_frames` (renders arbitrary `at_sec` timestamps + optional `[x, y, w, h]` pixel crop to PNGs with multimodal preview attachment) and `compare_renders` (pure-Rust 8x8 block-luminance SSIM, PSNR, MAE, changed-pixel %, and vermilion-highlighted diff heatmap PNG).
- **Reference Video/GIF Pacing & 60/30/10 Palette Extraction (`analyze_reference`):** Built 16-bin RGB Chi-Square shot-boundary detection and 4-bit quantized chroma/luminance 60/30/10 palette extraction on `.gif`, `.png`, and (when host `ffmpeg` is available) `.mp4`/`.webm` references.
- **Reusable Brand Kits, 8 Curated Motion Recipes, Multi-Aspect Reflow & Website-to-Video (`brand_recipes.rs`, `zstudio_tool.rs`, `zcraft-links.ts`, `ZCraftArtifactCard.tsx`):** Added `brand_kit` (`op: list|get|save|extract` under `hub:zstudio/brand_kits/` with zero-regex HTML/CSS color/meta extraction), 8 multi-scene recipes (`product_launch`, `feature_demo`, `changelog_reel`, `explainer_voiceover`, `data_story`, `code_walkthrough`, `comparison_battle`, `social_hook`) via `list_recipes`/`render_recipe`, single-call multi-aspect reflow (`variants: ["hd_720p", "portrait_reel", "square"]`), and SSRF-hardened `website_to_video` (blocking loopback/private hosts + 512 KiB HTML cap).

## [0.1.277] - 2026-12-23

Shipped **Zenko ZStudio Upgrade Wave 2 (Pure-Rust Studio Audio DSP, Radix-2 FFT Audio Visualizers, Sidechain BGM Ducking, Beat Grid Detection, Procedural SFX & Word-Level Karaoke/TikTok Captions + SRT/VTT I/O)** with zero new external crates.

### Pure-Rust Audio DSP, FFT Visualizers, SFX & Karaoke Captions (`crates/zenko-zstudio/src/{audio_dsp,captions,scene,layout,timeline,encode_video,lib}.rs`, `crates/zenko-core/src/{types,constants}.rs`, `crates/zenko-tools/src/zstudio_tool.rs`)
- **Cooley-Tukey Radix-2 FFT & `SceneNode::AudioVisualizer` (`audio_dsp.rs`, `scene.rs`, `layout.rs`, `timeline.rs`):** Built a zero-dependency Radix-2 FFT with Hann windowing (`fft_radix2_magnitudes`, `extract_frame_spectrum`, `extract_frame_waveform`) driving live `bars`, `waveform`, and `radial_ring` visualizers synchronized per frame to Kokoro TTS / BGM audio (with deterministic Simplex-noise breathing fallback when silent).
- **ITU-R BS.1770 LUFS Normalizer, Sidechain BGM Ducking & Procedural SFX (`audio_dsp.rs`, `zstudio_tool.rs`):** Added K-weighted LUFS/peak metering (`-16 LUFS` voice, `-18 dBFS` BGM floor), smooth 40ms/250ms envelope-follower sidechain ducking (`bgm_path`, `bgm_duck_db: -12 dB`), and 6 zero-asset procedural SFX synths (`whoosh`, `pop`, `click`, `chime`, `sub_drop`, `riser`) wired into `auto_sfx` and `sfx_events`.
- **Spectral-Flux Beat/Onset Analyzer (`analyze_audio`, `snap_to_beats`):** Added pure-Rust `analyze_wav_audio` (half-wave spectral flux, adaptive peak picking, autocorrelation BPM estimation, silence detection) exposed via read-only `zstudio` action `analyze_audio`, plus `snap_scenes_to_beats` cut snapping.
- **Word-Level Karaoke / TikTok Captions & `.srt`/`.vtt` I/O (`captions.rs`, `timeline.rs`, `zstudio_tool.rs`):** Added zero-regex `parse_srt`, `parse_vtt`, `serialize_srt`, vocal-energy word alignment (`align_cue_to_words`), social pagination (`create_tiktok_caption_pages`), `CaptionStyle::{LowerThird, KaraokePill, KineticSlam}`, `srt_path` import, and `export_srt` sibling output.

## [0.1.276] - 2026-12-23

Shipped **Zenko ZStudio Upgrade Wave 1 (Pro Motion Graphics, Auto-Fit Typography, SVG Path Morphing, Device Mockups, Spotlight Callout, Geometric Transitions & Shutter-Angle Motion Blur)** inspired by Remotion and HyperFrames, 100% pure Rust with zero new external crates.

### Motion Graphics, Typography, Mockups & Transitions (`crates/zenko-zstudio/src/{constants,motion,svg_path,text_shape,scene,layout,diagram,render_raster,timeline,storyboard,lib}.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/zstudio_tool.rs`)
- **Perceptual `Oklab` Color Interpolation & 2D/3D Simplex Noise (`motion.rs`):** Added exact Björn Ottosson `Oklab` color interpolation (`interpolate_rgba_oklab`) for vibrant midpoint-accurate color animations, deterministic pure-Rust 2D/3D Simplex noise + multi-octave fBM (`noise_2d`, `noise_3d`, `fbm_2d`), and Remotion-style `<Loop>` / `<Freeze>` track timing combinators (`eval_track_local_time`).
- **Deterministic Binary-Search `fit_text` & SVG Shape Morphing (`text_shape.rs`, `svg_path.rs`):** Added `fit_text_size_px` (10-step binary search over real glyph metrics via `fit_text: true` + `min_font_size`) eliminating text clipping across aspect ratios, plus uniform arc-length contour resampling (`interpolate_bez_path`, `interpolate_svg_path_d`) powering `SceneNode::Path { morph_to, morph_progress }` and `MotionProperty::Morph`.
- **Rich Visual Primitives (`scene.rs`, `layout.rs`):** Added `SceneNode::AnimatedCounter` (formatted eased rolling KPI counters with prefix/suffix/decimals/thousands separator + auto-fit), `SceneNode::DeviceMockup` (`macos_window`, `browser_frame`, `iphone_pro`, `ipad`, `terminal_pro` inheriting 60/30/10 theme tokens), and `SceneNode::SpotlightCallout` (portable 4-strip dimmed surround cutout + glowing accent focus ring + smart floating callout pill).
- **Geometric Mask Transitions & Shutter-Angle Motion Blur (`render_raster.rs`, `timeline.rs`, `storyboard.rs`):** Added pixel-composited `wipe_left`, `wipe_up`, `clock_wipe`, `iris`, `flip`, and `blur_dissolve` (O(W*H) separable box blur) transitions, 7 new `MotionProperty` variants (`scale`, `morph`, `color`, `noise_drift_x`, `noise_drift_y`, `spotlight_x`, `spotlight_y`), and deterministic sub-frame shutter-angle temporal motion blur (`motion_blur_samples`, `shutter_angle_deg`).

## [0.1.275] - 2026-12-23

Shipped **Zenko ZStudio Phase 3 (Pure-Rust H.264 MP4 Encoder, Kokoro TTS Voiceover Sync, ZCraft Deck-to-Video Bridge, HTTP Range Streaming & Native WebUI Video Player)** with zero new external crates.

### Pure-Rust Video Encoding, Voiceover Sync, Deck-to-Video & WebUI Player (`crates/zenko-zstudio/src/{constants,encode_video,deck_video,lib}.rs`, `crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/{Cargo.toml,src/zstudio_tool.rs}`, `crates/zenko-zcraft/src/constants.rs`, `crates/zenko-webui/src/api/zcraft.rs`, `webui/src/{lib/zcraft-links.ts,components/{chat/{ZCraftFileIcon,ZCraftArtifactCard}.tsx,preview/{types.ts,GlobalPreviewSidebar.tsx}}}`)
- **100% Pure-Rust H.264 Baseline MP4 Encoder + Optional `ffmpeg` Accelerator (`encode_video.rs`):** Built a zero-external-dependency H.264 Baseline (`SPS`/`PPS` + `I_PCM` intra macroblocks + `P_Skip` temporal deduplication for static frames) encoder paired with a fast-start ISO-BMFF `.mp4` muxer (`moov` before `mdat`, `avcC`, `stss`, `stsz`, `stco`) verified bit-clean by `ffmpeg -v error -f null -`. Supports `encoder: auto|pure_rust|ffmpeg` (`auto` uses host `ffmpeg` for compact H.264+AAC / VP9+Opus when present and falls back transparently to pure Rust), plus PCM16 mono WAV duration & multi-scene track stitching (`wav_duration_sec`, `concat_scene_wav_tracks`).
- **ZCraft-to-ZStudio Deck/PDF/Markdown Video Bridge (`deck_video.rs`):** Added `compile_pptx_to_motion_spec`, `compile_pdf_to_motion_spec`, and `compile_markdown_to_motion_spec` with bounded chunked page rasterization, automatic speech-rate slide pacing (`estimate_speech_duration_sec`), speaker-note lower-third caption cue splitting (`split_text_to_caption_cues`), and smooth inter-slide transitions.
- **Local Kokoro TTS Voiceover Sync (`zstudio_tool.rs`, `zenko-core`):** Wired `create_video` and `deck_to_video` actions into `zstudio` with optional local Kokoro TTS narration (`voiceover: true` / `narration` / `voice` / `speech_rate`), automatically syncing each scene's duration to its synthesized speech duration + 0.35s tail and gracefully falling back to silent + burned captions if local Kokoro weights are not yet installed.
- **RFC 9110 HTTP `Range` Media Streaming & Native Preview Sidebar `<video>` Player (`api/zcraft.rs`, `GlobalPreviewSidebar.tsx`, `ZCraftFileIcon.tsx`, `zcraft-links.ts`):** Added `mp4`/`m4v`/`webm`/`mov`/`wav`/`mp3`/`apng` MIME descriptors, `Accept-Ranges: bytes` + `206 Partial Content` / `416` byte-range serving and `inline=true` safe-media disposition (strictly excluding SVG/HTML) on `/api/zcraft/file`, video output-card icons & labels, and a native 60/30/10 `<video controls playsInline preload="metadata">` player inside the Global Preview Sidebar.

## [0.1.274] - 2026-12-23

Shipped **Zenko ZStudio Phase 2 (Deterministic Motion Engine, Parallel Pure-Rust Animations & 3x3 Storyboard Visual QA Gate)** with zero new external crates.

### Motion Engine, Animations & Storyboard QA (`crates/zenko-zstudio/src/{constants,motion,timeline,encode_anim,storyboard,lib}.rs`, `crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/zstudio_tool.rs`, `webui/src/{lib/zcraft-links.ts,components/chat/ZCraftArtifactCard.tsx}`)
- **Deterministic Physics & Frame Clock (`motion.rs`):** Added discrete integer `FrameClock` (`t = frame / fps`), seeded SplitMix64 `StudioRng` (eliminating `Math.random()` flicker), O(1) closed-form analytical spring solver (`eval_spring` across underdamped, critically damped, and overdamped regimes with `Snappy`/`Gentle`/`Bouncy`/`Stiff` presets), exact CSS `cubic-bezier(x1,y1,x2,y2)` Newton-Raphson solver, and Remotion-style `interpolate_clamped`.
- **Multi-Scene Timeline, Transitions & Parallel Frame Rasterizer (`timeline.rs`):** Added declarative `StudioMotionSpec` supporting multi-scene templates/diagrams/custom trees, transitions (`cut`, `crossfade`, `slide_left`, `slide_up`, `zoom_in`), entrance choreography (`fade_up`, `spring_pop`, `slide_in`, `stagger_children`, `draw_on` starting at 0.22 alpha so poster thumbnails are never dead black), per-node property tracks (`opacity`, `translate_x`, `translate_y`, `rotation_deg`, `trim_end`, `progress`, `typewriter`), timed lower-third captions, and bounded 4-worker parallel `std::thread::scope` rasterization reusing `StudioRasterSession` buffers.
- **4 Pure-Rust Animation Encoders (`encode_anim.rs`):** Added native encoders for infinite-loop **GIF** (`gif`), lossless true-color **APNG** (`png`), Extended RIFF **Animated WebP** (`VP8X` + `ANIM` + `ANMF` wrapping `image-webp` lossless `VP8L` payloads), and CSS `@keyframes` **Animated SVG**.
- **HyperFrames-Inspired Storyboard Contact Sheet & QA Gate (`storyboard.rs`, `zstudio_tool.rs`):** Added `render_storyboard` (3x3 keyframe contact sheet PNG with timestamps + multimodal preview attachment) and `MotionQaReport` (0–100 score checking Single-Focus track density, scene pacing, layout overflow/clipping, WCAG contrast, and blank-frame RGB variance) alongside `create_animation` in `zstudio`.

## [0.1.273] - 2026-12-23

Shipped **Zenko ZStudio Phase 1 (`zenko-zstudio`)** — a 100% pure-Rust, browserless visual media, SVG, and deterministic diagram engine with zero external runtimes and zero new crate downloads.

### Pure-Rust ZStudio Core Graphics, SVG & Diagram Engine (`crates/zenko-zstudio/src/{constants,error,scene,layout,diagram,templates,render_raster,render_svg,svg_path,text_shape,lib}.rs`, `crates/zenko-core/src/{constants,types,registry}.rs`, `crates/zenko-tools/src/{zstudio_tool,lib}.rs`, `crates/zenko-webui/src/api/zcraft.rs`, `webui/src/{lib/zcraft-links.ts,components/chat/{ZCraftArtifactCard,AgentResponseFlow}.tsx}`)
- **Unified Declarative Scene Graph & Deterministic Layout Solver (`scene.rs`, `layout.rs`):** Added typed `StudioCanvasSpec` + `SceneNode` IR (`row`, `column`, `grid`, `stack`, `card`, `spacer`, `text`, `badge`, `stat_tile`, `progress_bar`, `code_block`, `terminal`, `rect`, `circle`, `ellipse`, `line`, `path`, `chart`, `qr_code`, `svg_embed`, `image`) inheriting Zenko's 60/30/10 themes (`obsidian_vermilion` default) and `FontBundle`, compiling to a single backend-agnostic `ResolvedScene` display list with built-in overflow, text-clipping, and WCAG contrast auditing (`LayoutAudit`).
- **Direct SIMD `vello_cpu` Rasterizer + OpenType Shaping + Clean SVG 1.1/2.0 (`render_raster.rs`, `render_svg.rs`, `text_shape.rs`, `svg_path.rs`):** Rendered `ResolvedScene` directly to PNG & WebP via `vello_cpu 0.4` + `rustybuzz` HarfBuzz shaping (gradients, `fill_blurred_rounded_rect` drop shadows, dashed strokes, syntax-highlighted code windows, native charts, QR codes, embedded PNG/WebP) and to standalone XML-escaped SVG, plus a zero-regex SVG path `d` parser with elliptical-arc conversion and parametric Bezier trimming (`trim_bez_path`).
- **Deterministic Sugiyama Multi-Diagram Engine (`diagram.rs`):** Built cycle-safe Sugiyama layered graph layout (iterative DFS cycle removal, longest-path ranking, 4-pass barycenter crossing reduction, cluster bounding boxes, cubic Bezier edge routing) supporting `flowchart`, `architecture`, `sequence`, `state`, `erd`, and `mindmap` diagrams across SVG, PNG, and WebP.
- **8 Built-In 60/30/10 Templates & Full Tool/WebUI Integration (`templates.rs`, `zstudio_tool.rs`, `AgentResponseFlow.tsx`):** Added `og_card`, `code_showcase`, `terminal_card`, `kpi_dashboard`, `architecture_poster`, `quote_card`, `comparison_card`, and `changelog_card`; wired deferred tool `zstudio` with dedicated `hub:zstudio/` vault mirroring, progressive `ZSTUDIO_ENVIRONMENT_POLICY` disclosure, multimodal PNG/WebP self-verification metadata, and clickable output cards opening in the Global Preview Sidebar.

## [0.1.272] - 2026-12-23

Fixed the multi-page preview deadlock where pages 3+ stayed stuck loading indefinitely across PDF, PPTX, DOCX, and XLSX Print previews in the Global Preview Sidebar.

### Global Preview Sidebar Multi-Page Loading Fix (`webui/src/components/preview/GlobalPreviewSidebar.tsx`)
- **Resolved HTML `<img loading="lazy">` + `display: none` Deadlock (`PreviewPageFrame`):** Removed the conflicting `loading="lazy"` + `hidden` (`display: none`) combination that prevented browsers from ever starting network requests for pages beyond the eager threshold (pages 3+ stayed stuck on the loading spinner forever because `display: none` images have zero layout geometry). Replaced it with an explicit scroll-container `IntersectionObserver` (`scrollRoot`, `PREVIEW_EAGER_PAGES = 4`, `PREVIEW_PRELOAD_ROOT_MARGIN = '1000px 0px'`), a non-`display: none` opacity fade overlay (`absolute inset-0 h-full opacity-0` -> `h-auto opacity-100`), and synchronous memory-cache recovery (`img.complete && img.naturalWidth > 0`) on tab switches.

## [0.1.271] - 2026-12-23

Shipped **ZCraft Audit Wave 3 (Centralized Constants, Zero-Regex Cleanup, Preview Sidebar Reliability & Performance Hardening)** across `zenko-zcraft`, `zenko-webui`, and the WebUI preview/chat stack.

### Constants, Performance & UI Reliability (`crates/zenko-zcraft/src/{constants,fonts,visual_diff,pdf/{layout,workbench},sheets/formula,lib}.rs`, `crates/zenko-webui/src/api/zcraft.rs`, `webui/src/{lib/zcraft-links.ts,components/preview/{GlobalPreviewContext,GlobalPreviewSidebar}.tsx,components/chat/AgentResponseFlow.tsx}`)
- **Centralized MIME & Theme Palette Constants (`constants.rs`, `pdf/layout.rs`, `pdf/workbench.rs`, `visual_diff.rs`, `api/zcraft.rs`):** Added `DOCUMENT_MIME_TYPES` + `lookup_document_mime(ext)` and `"svg" -> "image/svg+xml"` in `constants.rs`, routed `GET /api/zcraft/file` through `lookup_document_mime` (fixing inline `.svg`/`.png`/`.jpg`/`.webp`/`.gif` previews under `nosniff`), and replaced residual hardcoded RGB accent/QR colors in `pdf/layout.rs`, `pdf/workbench.rs`, and `visual_diff.rs` with centralized `resolve_theme(None).accent` and `QR_INK_DARK`/`QR_QUIET_LIGHT`.
- **Latin-1 + Typographic Font Metrics & Sparse Formula Fast-Path (`fonts.rs`, `sheets/formula.rs`):** Expanded `FontMetrics` to cache all 256 Latin-1 codepoints plus common typographic punctuation (`·`, `–`, `—`, `•`, `…`, `‘`, `’`, `“`, `”`, `€`, `™`, arrows, math operators) with a unified `char_advance_units` helper across width measurement, code wrapping, and long-token breaking; added an absent-cell fast-path in `sheets/formula.rs::collect_values` to skip memo/stack overhead on sparse ranges; and added `range_only=true` on `GET /api/zcraft/inspect` so spreadsheet tab switches skip re-rendering full workbook Markdown.
- **Zero-Regex Chat Trace & Safe Action/Card Surfacing (`AgentResponseFlow.tsx`, `zcraft-links.ts`):** Eliminated all 6 remaining regexes in `AgentResponseFlow.tsx` in favor of deterministic string helpers, normalized aliased ZCraft actions via `normalizeZCraftAction`, unwrapped nested `{ tool: "invoke_tool", args: { tool: "zcraft" } }` steps inside `batch_tools`, skipped surfacing cards for rolled-back atomic `batch` transactions, centralized all `/api/zcraft/*` endpoints & `PREVIEW_MAX_PAGE`/`MAX_RAW_PREVIEW_BYTES`/`KNOWN_QUICK_OPEN_FILE_EXTS`, fixed Windows drive-letter `C:\...` parsing in `extractUrlScheme`, and hardened `openLocalZCraftPath` against non-JSON errors.
- **Global Preview Sidebar Reliability & Memory Hygiene (`GlobalPreviewContext.tsx`, `GlobalPreviewSidebar.tsx`):** Fixed React StrictMode pure-updater state mutation in `closeTab` and tab ID/activeId sync in `navigateWebsiteTab`; added `AbortController` cancellation, streamed `1 MiB` raw-file truncation (`readResponseTextCapped`), race-safe `range_only=true` sheet-tab merging (preserving the sheet strip), `KNOWN_QUICK_OPEN_FILE_EXTS`-aware `+` quick-open (fixing `report.pdf`/`README.md` misclassified as URLs) with fresh Hub/workspace reloads, `memo`-wrapped `PreviewPageFrame` with format-accurate aspect ratios, page `<= 2` eager loading, and explicit Retry / View Source cards on failure, `PREVIEW_MAX_PAGE` (50) + sheet row truncation banners, accurate clipboard-failure status feedback, and `activeTabIdRef` guards across async open/copy/QA actions.

## [0.1.270] - 2026-12-23

Shipped **ZCraft Audit Wave 2 (PDF/DOCX/PPTX/XLSX Engine Correctness, Formula/NumFmt Semantics & Fidelity Fixes)** across `zenko-zcraft`.

### Engine Correctness & Fidelity (`crates/zenko-zcraft/src/{constants,charts,fonts,ingest,presets,visual_diff,pdf/{ops,workbench,layout},word/{create,merge},slides/{model,surgical,svg_compile},sheets/{create,formula,model,numfmt,surgical,transform},lib}.rs`)
- **PDF Structural Integrity (`pdf/ops.rs`, `pdf/workbench.rs`):** Fixed `merge_pdf_bytes` to preserve exact input page order (`Vec` instead of `BTreeMap` ObjectId sorting) and materialize inherited `/MediaBox`, `/CropBox`, `/Resources`, and `/Rotate` onto flattened pages; inherited ancestor `/Resources` in watermark/stamp overlays plus isolated existing content streams inside `q ... Q` so non-identity CTMs never flip overlays; fixed `unlock_pdf_bytes` to handle PDF 1.5+/2.0 encrypted `/ObjStm` while avoiding double parses on plain PDFs; and fixed `add_pdf_form_fields_bytes` to preserve inline `/AcroForm` dicts, dereference indirect `/Fields`, and ensure `/Helv` is registered in `/AcroForm/DR/Font`.
- **DOCX & PPTX Fidelity (`word/{create,merge}.rs`, `slides/{surgical,svg_compile}.rs`):** Switched DOCX QR rendering to high-contrast `QR_INK_DARK`/`QR_QUIET_LIGHT` constants (fixing invisible white-on-white QRs under `obsidian_vermilion`), added hierarchical 32-PDF chunked merging in `mail_merge_docx_bytes` (unblocking 33–100 record `merged_pdf` runs), fixed `apply_slide_notes_update` to target each slide's actual part/linked notes instead of `slide_index + 1` on reordered decks, computed non-colliding `p:sldId` values in `register_added_slides`, and replaced `in_defs: bool` with a nested `defs_depth` counter in `svg_compile.rs` so `<defs><style>...</style><clipPath>` never leaks hidden clip shapes.
- **XLSX, Formula & NumFmt Semantics (`sheets/{surgical,transform,model,create,numfmt,formula}.rs`):** Allocated non-colliding `sheetN.xml` paths and `sheetId`s when adding sheets, guarded `pivot_xlsx_bytes` style indices against third-party workbooks with `< 10` `cellXfs` entries and matched cross-tab row totals to `PivotAgg`, preserved full IEEE-754 `<v>` precision (`format_number_xml`), fixed `is_date_time_format` so currency/unit formats (`#,##0 USD`, `0.00 ms`) render as numbers instead of dates, fixed `formula.rs` so `IFERROR`/`ISERROR` catch runtime `#REF!`/`#NAME?`/`#VALUE!` errors, fixed Excel left-associative `^` (`2^3^2 == 64`), and fixed `COUNTIF`/`SUMIF` numeric criteria so text headers never match `">10"`.
- **Charts, Jupyter Ingestion, Fonts, Visual Diff & Presets (`charts.rs`, `ingest.rs`, `fonts.rs`, `visual_diff.rs`, `presets.rs`):** Removed duplicate `<c:autoTitleDeleted/>` on untitled OOXML charts, fixed Jupyter `.ipynb` `text/plain` output extraction (`get("data").and_then(|d| d.get("text/plain"))`), prioritized `ZENKO_ZCRAFT_FONT_DIR` over system font dirs in `fonts.rs`, prevented `visual_diff` from returning `identical: true` on partially compared >8-page PDFs, aligned `PdfCreateSpec`/`DocxCreateSpec`/`PptxCreateSpec::default()` with `page_numbers: true`/`slide_numbers: true`, and made `FieldBag::lookup` honor explicit `null` overrides without leaking sample data.

## [0.1.269] - 2026-12-23

Shipped **ZCraft Audit Wave 1 (P0 Panics, Security/Jail Hardening, Zip-Bomb Bounds & Preview Cache Stability)** across `zenko-zcraft`, `zenko-tools`, `zenko-webui`, and the Global Preview Sidebar.

### Panics, Bounds & Security Hardening (`crates/zenko-zcraft/src/{constants,ooxml,ooxml_schema,archive,batch,charts,dump,math,template,pdf/{ops,workbench},sheets/formula,lib}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-webui/src/{api/zcraft,lib}.rs`, `webui/src/components/preview/{types,GlobalPreviewSidebar}.tsx`)
- **Fixed 3 Rust Production Panics:** Guarded `Rgb8::from_hex` against non-ASCII 6-byte UTF-8 slicing (`constants.rs`), clamped `frac_w` safely when search matches land in the final 5% of a line (`pdf/workbench.rs`), and clamped line-chart category label positions safely on narrow charts (`charts.rs`).
- **Real Decompressed Zip-Bomb & DoS Bounds (`ooxml.rs`, `archive.rs`, `batch.rs`, `pdf/ops.rs`, `sheets/formula.rs`, `dump.rs`, `math.rs`, `template.rs`):** Enforced actual decompressed byte & expansion-ratio caps on both `STORED`/`DEFLATE` entries and `BoundedZipReader` streaming readers, rejected empty/drive-letter ZIP paths, bounded nested archive count (`MAX_NESTED_ARCHIVES = 16`), made `batch.rs` fail closed with `OoxmlFaultKind::CorruptContainer` when output archives fail container validation (plus `MAX_BATCH_OPS = 64`), added cycle/depth guards on PDF AcroForm `/Kids`, LaTeX/OMML parsers, and Excel formula parsing + lookup range grids (`MAX_FORMULA_RANGE_CELLS = 100_000`), guarded sparse `dump_xlsx` against `XFD1048576` dense OOM, and bounded `template.rs` iterations & output bytes against exponential `{{#each}}` bombs.
- **Preview Cache RAII Drop Guards, True LRU & Per-Page Dedup (`api/zcraft.rs`):** Added `PdfFlightGuard`, `PageFlightGuard`, and `WarmupFlightGuard` so aborted HTTP preview requests can never permanently wedge `in_flight_pdfs`/`in_flight_pages`/`in_flight_warmups`, added per-page single-flight rasterization dedup to prevent eager-load CPU stampedes, upgraded `PreviewCacheState` to true LRU with a `48 MiB` PDF byte budget and overwrite eviction, and switched `api_zcraft_inspect` to single-open FD stat+read (`read_jailed_bytes_with_key`).
- **Path-Jail, Symlink, Opener & Iframe Hardening (`api/zcraft.rs`, `zcraft_tool.rs`, `types.ts`, `GlobalPreviewSidebar.tsx`):** Replaced naive `..` substring checks with `Path::components()` `Component::ParentDir` validation (unblocking valid filenames like `Q4..final.pdf`), validated subdir components before `create_dir_all` and blocked leaf-symlink overwrites across copy/quick-op/template/vault writers, jailed Markdown/template image paths *after* `variables` & preset compilation, restricted `api_zcraft_open` file mode to non-executable document/media extensions with non-zombie child reaping + fail-closed production loopback checks, and prevented same-origin/loopback iframe sandbox escapes.

## [0.1.268] - 2026-12-23

Shipped Track 4 (**ZCraft Final Polish & Zero-Copy Hardening**): exact-byte PDF stream deduplication, high-fidelity DOCX preview reconstruction, zero-copy `Bytes` preview caching, single-read inspection + O(1)-RAM large-XLSX streaming previews, rolling multi-page window warmup, and collapsible PPTX speaker notes in the Global Preview Sidebar — with zero new Cargo crates.

### ZCraft Zero-Copy Hardening & High-Fidelity Previews (`crates/zenko-zcraft/src/{pdf/ops,word/{inspect,surgical},slides/inspect,lib}.rs`, `crates/zenko-webui/src/{api/zcraft,lib}.rs`, `webui/src/components/preview/GlobalPreviewSidebar.tsx`)
- **PDF Stream Object Deduplication & Unused-Object GC (`pdf/ops.rs`):** Upgraded `compress_pdf_bytes` with a bounded fixed-point (up to 3 passes) exact-byte stream deduplicator (`deduplicate_identical_pdf_streams`) using zero-dep 64-bit FNV-1a bucketing + canonical dictionary & raw payload equality verification to deduplicate identical embedded fonts, raster XObjects, ICC profiles, and CMaps across merged/edited PDFs, rewire all references across objects & trailer, and prune unreachable objects (`streams_deduplicated`, `objects_pruned` on `PdfCompressReceipt`).
- **High-Fidelity DOCX Previews (`word/inspect.rs`, `word/surgical.rs`):** Added declarative theme detection (`detect_docx_theme_id` matching against `DOCUMENT_THEMES` with zero hardcoded hex constants) and a stack-based `<w:tbl>` / paragraph state machine reconstructing `ZCraftBlock::Card`, `ZCraftBlock::Columns` (including nested cards and embedded images/QR codes), `ZCraftBlock::Callout`, `ZCraftBlock::CodeBlock`, and `OrderedList`/`BulletList`, plus deduplicating the redundant leading cover title heading during `docx_to_pdf_bytes`.
- **Zero-Copy `Bytes` Preview Cache & Rolling Multi-Page Warmup (`api/zcraft.rs`):** Replaced per-hit `Vec<u8>` PNG cloning in `PreviewCacheState` with refcounted `axum::body::Bytes` (`CachedPreviewPng`) for zero-copy cache hits, and generalized background 4-core parallel warmup (`compute_rolling_warmup_window`) to rolling 8-page windows up to 50 pages triggered cleanly on lookahead hits (`page >= window_end - 2`).
- **Single-Read DOCX Inspect & O(1)-RAM Large-XLSX Streaming Preview (`api/zcraft.rs`):** Eliminated cold double disk reads in `GET /api/zcraft/inspect` by passing a shared `Arc<Vec<u8>>` into `get_or_build_preview_pdf`, and routed `.xlsx` workbooks `>= 2 MiB` through `stream_xlsx_rows_bytes` (`inspect_xlsx_streamed_json`) so massive spreadsheets preview their top 40 rows in constant O(1) RAM.
- **Collapsible PPTX Speaker Notes (`slides/inspect.rs`, `GlobalPreviewSidebar.tsx`):** Surfaced slide speaker notes on `SlideMetaSummary` (`notes?: string`) and added a minimal 60/30/10 Row-2 `Notes` toggle (`<ZenkoTooltip>`, zero native `title=`) with an animated collapsible speaker-notes footer beneath each PPTX slide frame.

## [0.1.267] - 2026-12-23

Fixed multi-page DOCX preview truncation in the Global Preview Sidebar plus four additional root-cause bugs uncovered in session `01MAH5VNN9D3DGCR781QRCP18Z` (`batch_tools` ZCraft card surfacing, Markdown table link stripping, Standard-14 watermark QA false positives, and `zcraft` schema discovery).

### DOCX Preview & Session `01MAH5VNN9D3DGCR781QRCP18Z` Fixes (`crates/zenko-webui/src/{api/zcraft,lib}.rs`, `crates/zenko-zcraft/src/{pdf/validate,qa,lib}.rs`, `crates/zenko-core/src/constants.rs`, `webui/src/{lib/elements.ts,components/ui/chatcn/markdown.tsx,components/chat/AgentResponseFlow.tsx}`)
- **Exact Multi-Page DOCX Count in Preview (`api/zcraft.rs`):** Replaced the inaccurate `paragraph_count / 24` estimate in `GET /api/zcraft/inspect` with exact rendered PDF page counts cached in `PreviewCacheState` (`CachedPreviewPdf { bytes, total_pages }`) and added `x-zcraft-total-pages` on `/api/zcraft/preview` — so multi-page DOCX files (e.g. 5-page documents with explicit `page_break` blocks) now render every page continuously in the Preview Sidebar while warming the PDF cache for instant rendering.
- **Surface `batch_tools` ZCraft Output Cards (`AgentResponseFlow.tsx`):** Added deterministic zero-regex `batch_tools` expansion (`expandNormalizedZCraftCandidates` + `parseBatchResultSections`) so files created/edited inside `batch_tools` calls surface as clickable `ZCraftDocumentCard`s directly below the reply (fixing why zero file cards appeared when `create_docx`/`create_pdf`/`create_pptx`/`create_xlsx` ran in a batch).
- **Preserve Clickable Links Inside Markdown Tables (`elements.ts`, `markdown.tsx`):** Added `reactNodeContainsLink` so `MarkdownTable` no longer flattens tables containing hyperlinks (`[Word (.docx)](hub:zcraft/...)`, `[PDF](...)`, `https://...`) into dead plain text under `aui_data_table` / data-table variants.
- **Standard-14 Font Handling on PDF Watermark QA (`pdf/validate.rs`, `qa.rs`):** Added declarative `PDF_STANDARD_14_FONTS` (`is_pdf_standard_14_font`) so standard PDF 1.7 `watermark_pdf` / `stamp_pdf` overlays using built-in `Helvetica-Bold` pass standard `verify` QA (`100/100`), while `strict_pdf_a: true` continues strictly rejecting any unembedded font per ISO 19005-2.
- **Complete `zcraft` Schema Discovery Without Source Grepping (`constants.rs`):** Added `output`, `template`, `data`, `blocks`, `slides`, `sheets`, `pages`, `theme` to `TOOL_ARG_PREVIEW_PRIORITY_KEYS` and documented the exact `blocks` `kind` and `slides` `layout` enums inside `ZCRAFT_ENVIRONMENT_POLICY` so agents never burn turns grepping source code to call `zcraft`.

## [0.1.266] - 2026-12-23

Promoted the right-side preview pane into a truly **Global Multi-Format Preview Sidebar** across the entire Zenko WebUI (PDF, PPTX, DOCX, interactive Spreadsheets, Markdown, Code/HTML, Images, and live `https://` Websites) and added a dedicated **Preview Sidebar** customization category in Appearance Studio.

### Global Multi-Format Preview Sidebar & Studio Customization (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `crates/zenko-webui/src/lib.rs`, `webui/src/{App.tsx,lib/{types,api}.ts,components/preview/{types,GlobalPreviewContext,GlobalPreviewSidebar}.tsx,components/chat/{ZCraftFileIcon,ZCraftPreviewContext}.tsx,components/ui/chatcn/markdown.tsx,components/views/{AutomationView,StudioPreviews,AppearanceStudio}.tsx}`)
- **Global App-Root Preview Architecture (`GlobalPreviewContext.tsx`, `GlobalPreviewSidebar.tsx`, `App.tsx`):** Moved the multi-tab preview provider and animated right split sidebar to the application root so open tabs persist cleanly across Chat, Zenko Hub, Memory, Dashboard, Knowledge Graph, and Telemetry, with declarative viewers for **Documents** (`.pdf`/`.pptx`/`.docx`), **Interactive Spreadsheets** (`.xlsx`/`.ods`/`.csv` with live sheet-tab switching + print-page toggle), **Markdown** (`.md`), **Code & HTML** (`.rs`/`.ts`/`.py`/`.json`/`.html`), **Images**, and sandboxed **`https://` Websites** (editable URL bar, reload, copy URL, open in tab), plus a **`+` quick-open tab popover** for pasting URLs or picking Hub/workspace files.
- **Global Entrypoints (`markdown.tsx`, `AutomationView.tsx`, `ZCraftPreviewContext.tsx`):** Added an inline 1-click website side-preview icon next to external `https://` links in Chat Markdown, routed non-download local file links straight into the Global Preview Sidebar, added 1-click **Preview** buttons to Zenko Hub files, and bridged `ZCraftArtifactCard` seamlessly into the global provider (removing the superseded `ZCraftPreviewPane.tsx`).
- **Dedicated Appearance Studio Category (`preview_sidebar`):** Added `PreviewSidebarSlotConfig` (`components.preview_sidebar`) and live interactive Studio preview under **Preview Sidebar** exposing **Panel Shell Style** (`attached_split`, `floating_sheet`, `frosted_glass`, `minimal_canvas`), **Default Split Width** (`compact`/`balanced`/`wide`), **Open & Close Transition** (`smooth_glide`/`spring_snap`/`crisp_fade`/`instant`), **Tab Bar Style** (`pill_tabs`/`underline_tabs`/`minimal_text`/`compact_chips`), **Slide / Page Counter Badge**, **Quick-Open (`+`) Button**, **Auto-Hide Right Dock**, **Inline Website Preview Icon**, **Local Link Routing**, and independent Border/Radius/Background chrome controls for the shell, tab strip, and action toolbar.

## [0.1.265] - 2026-12-23

Massively accelerated ZCraft document & slide live preview rendering by replacing slow default PNG encoding with a zero-copy fast `Filter::Sub` PNG encoder, adding bounded single-flight PDF & PNG caches with 4-core parallel background page-window warmup, and tuning adaptive Retina preview DPI per format.

### High-Speed ZCraft Live Preview Engine (`crates/zenko-zcraft/src/pdf/{render,mod}.rs`, `crates/zenko-zcraft/src/lib.rs`, `crates/zenko-webui/src/{lib,api/zcraft}.rs`, `webui/src/{lib/zcraft-links.ts,components/chat/ZCraftPreviewPane.tsx}`)
- **Zero-Copy Fast PNG Encoder (`pdf/render.rs`):** Replaced `vello_common::Pixmap::into_png()` (default slow compression + extra full-frame RGB copy) with a pure-Rust single-scanline `Filter::Sub` + `flate2::Compression::fast()` RGB24 PNG encoder + compile-time CRC32 table (zero new crates, zero `unsafe`, verified against strict third-party PNG decoding via `krilla::image::Image::from_png`) and exported zero-copy `render_pdf_arc_pages_to_png`.
- **Single-Flight PDF/PNG LRU Cache & Parallel Warmup (`api/zcraft.rs`):** Eliminated N× full PPTX/DOCX/XLSX → PDF re-conversions per deck by caching converted `Arc<Vec<u8>>` PDFs (`<= 8` docs) and rendered PNGs (`<= 24 MiB` FIFO cap) keyed by `(path, mtime_ns, len)`. Concurrent slide requests coalesce via lock-free `tokio::sync::watch` channels; page 1 returns immediately while pages `2..=min(total, 8)` warm in parallel across up to 4 CPU cores, serving subsequent slides and tab switches in `< 1 ms` (`x-zcraft-cache: hit`).
- **Adaptive Preview DPI & Eager Slide Hydration (`zcraft-links.ts`, `ZCraftPreviewPane.tsx`):** Tuned declarative `PREVIEW_DPI_BY_EXT` (`100 DPI` / `1333×750` for 16:9 widescreen slides — cutting rasterized pixels by `>2×` vs `144 DPI` while preserving 2× Retina sharpness inside the split pane — and `112 DPI` for portrait PDF/DOCX/XLSX) and switched pages `1..=6` to eager async decoding so scrolling through decks is instant.

## [0.1.264] - 2026-12-23

Polished the ZCraft document output card & right-side preview panel with globally themed `<ZenkoTooltip>` hover hints, a minimal Claude-Artifacts-style multi-tab continuous-scroll preview layout, and smooth split-width + dock transitions.

### Themed Tooltips, Minimal Multi-Tab Preview & Smooth Transitions (`webui/src/{App.tsx,components/ui/chatcn/markdown.tsx,components/chat/{ZCraftArtifactCard,ZCraftPreviewContext,ZCraftPreviewPane}.tsx}`)
- **Themed Hover Tooltips (`ZCraftArtifactCard.tsx`, `ZCraftPreviewPane.tsx`, `markdown.tsx`):** Replaced every raw browser `title="..."` attribute with Zenko's portal-rendered `<ZenkoTooltip>` so all document card, preview toolbar, and file-link tooltips strictly inherit the active theme, font, border, corner radius, and Hover Hints customization.
- **Minimal Multi-Tab Continuous-Scroll Preview (`ZCraftPreviewPane.tsx`, `ZCraftPreviewContext.tsx`, `App.tsx`):** Removed duplicated filename rows, separate directory bars, and the bottom pagination strip in favor of a clean 2-row Claude-Artifacts chrome — Row 1: switchable open document tabs (`[icon] filename ×`) + Expand/Split & Close buttons; Row 2: `[👁 | </>]` Visual/Source mode switcher + quiet format label on the left, and Folder, Open, Download, & compact `[Copy | ▾]` actions menu (Copy path, Run QA, Save copy to…) on the right. Stacks all slides/pages in a smooth lazy-loaded vertical scroll feed with subtle floating `Slide 1 / 5` / `Page 1 / N` corner pills.
- **Smooth Split-Width & Dock Glide (`ZCraftPreviewPane.tsx`, `App.tsx`):** Animated the desktop split preview pane's `width` (`0 ↔ 46% ↔ 100%`) and inner slide in lockstep with the chat canvas (`0.34s`, `cubic-bezier(0.22, 1, 0.36, 1)`) while gliding `<FloatingDock>` smoothly out and back via `<AnimatePresence>`.

## [0.1.263] - 2026-12-23

Redesigned the Chat ZCraft document output card into an ultra-minimal ChatGPT-style file card with Studio customization (card styles + colored vs non-colored format icons) and added a Claude-Code-style right-side split live preview panel that auto-hides the floating right dock.

### Minimal Output Card, Right Split Preview & Customization (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/{App.tsx,lib/{types,api}.ts,components/chat/{ZCraftFileIcon,ZCraftPreviewContext,ZCraftArtifactCard,ZCraftPreviewPane}.tsx,components/views/ChatCnRichPreviews.tsx}`)
- **Minimal ChatGPT-Style Output Card (`ZCraftArtifactCard.tsx`, `ZCraftFileIcon.tsx`):** Stripped format badges, verbose telemetry pills, directory boxes, and bulky button rows from the inline output card — leaving a crisp single-row card with a clickable left format icon (opens file natively in desktop app), clean filename + format label (click to open right-side live preview), and a single right Download icon button.
- **Claude-Code-Style Right Split Live Preview Panel (`ZCraftPreviewPane.tsx`, `ZCraftPreviewContext.tsx`, `App.tsx`):** Clicking any ZCraft file card opens a smooth right-side split preview panel while automatically hiding `<FloatingDock>` (reappearing cleanly on close / `Esc`). Houses high-DPI pure-Rust page/slide rendering with `ArrowLeft`/`ArrowRight` navigation plus all power controls moved off the chat card: clickable local directory bar (`~/zenko_hub/...`) + copy path, desktop **Open**, **QA** audit, **Save copy**, and **Download**.
- **Customization Studio Support (`chatcn_zcraft_card`):** Added declarative Rust & TS schema controls under **Chat Page → Markdown & Rich Content → Document Output Card** for **Card Style** (`chatgpt_minimal`, `soft_pill`, `hairline_row`, `accent_rail`), **Document Icons** (`colored`, `monochrome`, `theme_accent`, `soft_tile`), and surface chrome overrides with live multi-format interactive previews in Appearance Studio.

## [0.1.262] - 2026-12-23

Fixed unclickable local/vault document download links in Chat Markdown, auto-surfaced interactive ZCraft output cards directly below assistant replies, and added clickable local directory + native loopback desktop open actions.

### Clickable File Links, Local Dir & Surfaced Output Cards (`crates/zenko-webui/src/{lib,api/zcraft}.rs`, `crates/zenko-core/src/constants.rs`, `webui/src/{lib/zcraft-links.ts,components/ui/chatcn/markdown.tsx,components/chat/ZCraftArtifactCard.tsx,components/chat/AgentResponseFlow.tsx}`)
- **Clickable Inline Markdown File Links (`zcraft-links.ts`, `markdown.tsx`):** Added a safe declarative `urlTransform` (`zenkoMarkdownUrlTransform`) and zero-regex local/vault file classifier (`resolveLocalFileLink`) so `file://`, `hub:`, `sandbox:`, `computer://`, and local document links in assistant Markdown rewrite cleanly to downloadable `/api/zcraft/file?path=...` links instead of falling back to dead non-clickable `<span>` elements (while keeping `javascript:`/`vbscript:`/`data:` XSS strictly blocked).
- **Auto-Surfaced ZCraft Output Cards in Chat (`AgentResponseFlow.tsx`, `ZCraftArtifactCard.tsx`):** Automatically promotes deduplicated ZCraft output artifacts (both direct and `invoke_tool`-wrapped calls, latest edit wins) out of the collapsed `Worked for` drawer right below the assistant's reply with a clickable file name, clickable local directory pill (`~/zenko_hub/zcraft`), one-click copy path, native **Open**, live pure-Rust **Preview**, **QA**, **Save copy**, and **Download** actions in strict 60/30/10 styling.
- **Jailed Metadata & Loopback-Only Local Open API (`GET /api/zcraft/meta`, `POST /api/zcraft/open`):** Added URI/percent-decoding path normalization (`file://`, `sandbox:`, `hub:`, workspace + ZCraft vault fallback strictly canonicalized inside workspace/hub jail), `ConnectInfo<SocketAddr>` wiring on `axum::serve`, and a loopback-only native OS opener (`xdg-open` / `open -R` / `explorer`, zero shell interpolation) that rejects proxied/LAN requests (`403 FORBIDDEN`) and path traversal (`403 FORBIDDEN`).

## [0.1.261] - 2026-12-23

Shipped the **Zenko ZCraft Declarative 60/30/10 Template System** for **PDF, DOCX, and PPTX** — giving users and Zenko's orchestrator 12 executive-grade built-in templates styled with Zenko's canonical 60/30/10 visual identity by default (`vermilion_print` for PDF/DOCX, `obsidian_vermilion` for PPTX), dynamic theme switching across all registered `DOCUMENT_THEMES`, custom corporate `.docx`/`.pptx` discovery in `hub:zcraft/templates/`, CLI support, and an interactive WebUI template picker in Zenko Hub (zero hardcoded lists, zero `if/else` ladders, zero regex, zero new crates).

### Declarative Template Catalog & Recommender (`crates/zenko-zcraft/src/{constants,presets,lib}.rs`)
- **Single Declarative Catalog (`ZCRAFT_TEMPLATE_CATALOG`):** Added 12 function-pointer-dispatched templates spanning 7 shared PDF & DOCX blueprints (`invoice`, `resume`, `executive_report`, `proposal`, `contract_nda`, `technical_spec`, `meeting_brief`) and 5 executive PPTX decks (`pitch_deck`, `quarterly_review`, `architecture_deck`, `project_roadmap`, `sales_deck`), exercising ZCraft's multi-column flex layouts, accented cards, KPI grids, native charts, smart editable diagrams, LaTeX/OMML equations, and ISO QR codes.
- **Deterministic Token-Intersection Recommender (`recommend_templates`, `list_templates`, `list_zcraft_themes`):** Added a pure set-intersection scoring algorithm matching user/agent intent queries against declarative template IDs, labels, categories, and keyword tables, plus zero-panic `FieldBag` JSON merging with realistic sample fallbacks and `compile_{pdf,docx,pptx}_from_template`.
- **Canonical 60/30/10 Defaults + User Theme Choice:** Standardized `DEFAULT_PRINT_THEME_ID` (`vermilion_print`) and `DEFAULT_DECK_THEME_ID` (`obsidian_vermilion`) as defaults while allowing users and the orchestrator to override with any registered `DOCUMENT_THEMES` palette (`vermilion_print`, `obsidian_vermilion`, `executive_slate`, `minimal_mono`).

### Orchestrator, Tool, CLI & WebUI Integration (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`, `crates/zenko-webui/src/{lib,api/zcraft}.rs`, `webui/src/components/{hub/ZCraftTemplatesGallery,views/AutomationView}.tsx`)
- **Orchestrator & `zcraft` Tool (`action: "list_templates"` + `template`/`data` on `create_pdf`/`create_docx`/`create_pptx`):** Added `HUB_SUBDIR_ZCRAFT_TEMPLATES` (`hub:zcraft/templates/`), `ZCraftAction::ListTemplates` (read-only), orchestrator guidance in `ZCRAFT_ENVIRONMENT_POLICY`, built-in preset compilation, and automatic discovery/filling of user-supplied `.docx` and `.pptx` corporate templates from `hub:zcraft/templates/`.
- **CLI Commands (`zenko zcraft templates` & `--template-preset` / `--data-json`):** Added `zenko zcraft templates [--format pdf|docx|pptx] [--query "..."]` and `--template-preset <ID>` + `--data-json <JSON>` flags on `create-pdf`, `create-docx`, and `create-pptx`.
- **WebUI Hub Template Picker (`GET /api/zcraft/templates`, `POST /api/zcraft/from-template`, `ZCraftTemplatesGallery.tsx`):** Added dynamic API endpoints and a strict 60/30/10 collapsible template gallery inside Zenko Hub with format filters, intent search, dynamic Theme dropdown, optional JSON data customizer, custom `hub:zcraft/templates/` listing, and one-click generation opening directly in `ZCraftWorkbenchDrawer`.

## [0.1.260] - 2026-12-23

Shipped **ZCraft Advanced Productivity Wave (Track 3)** — adding a bidirectional pure-Rust `LaTeX ↔ OMML` equation engine, natively-editable smart PowerPoint diagram layouts, a constant-RAM streaming large-Excel reader, and an outbound JSON-RPC 2.0 MCP stdio server (`zenko zcraft mcp`) with zero new crates and zero production panics/regex across all 55 ZCraft files.

### ZCraft Track 3 Features (`crates/zenko-zcraft/src/{math,sheets/stream,ooxml,ir,constants,pdf/layout,word/*,slides/*}.rs`, `crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,main,zcraft_cmd,zcraft_mcp}.rs`)
- **Bidirectional Pure-Rust `LaTeX ↔ OMML` Math Engine (`math.rs`, `ir.rs`, `word/{create,inspect,surgical}.rs`, `pdf/layout.rs`):** Added a zero-regex recursive-descent LaTeX AST parser compiling `\frac`, `\sqrt`, subscripts/superscripts, `\sum`/`\prod`/`\int`, delimiters, Greek letters, and math operators into ECMA-376 Office Math (`<m:oMath>` / `<m:oMathPara>`) for Word DOCX (supporting both display `$$...$$` / `ZCraftBlock::Equation` and currency-safe inline `$...$` equations), reverse `<m:oMath>` → LaTeX round-tripping in `inspect_docx_bytes` / `docx_to_markdown`, and stacked-fraction / Unicode mathematical typography in `krilla` PDFs (including `PDF/UA-1`).
- **Smart Editable PPTX Diagrams (`slides/{model,create}.rs`):** Added `SlideLayoutKind::Diagram` (`SlideDiagramKind::{Timeline, Process, Funnel, Matrix2x2}`) compiling structured items (`title`, `metric`, `detail`) directly into natively-editable 60/30/10 DrawingML shapes & connectors with TrueType overflow solving, zero-overlap auditing, `<p:timing>` entrance animations, and pure-Rust PDF/PNG previewing.
- **O(1)-RAM Streaming Large-Excel Reader (`sheets/stream.rs`, `ooxml.rs`, `action: "stream_xlsx"`, `zenko zcraft stream-xlsx`):** Added incremental `flate2::read::DeflateDecoder` streaming (`OoxmlArchiveView::open_entry_reader`) with 64 KiB read buffers, early-exit windowing (`offset_row`, `max_rows`), case-insensitive streaming substring filters, and a 256 MiB decompressed zip-bomb guard — scanning 10,000+–100,000+ row worksheets without allocating a full sheet DOM.
- **Outbound ZCraft MCP Stdio Server (`zcraft_mcp.rs`, `zenko zcraft mcp`):** Added a pure-Rust JSON-RPC 2.0 MCP stdio server (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`) exposing Zenko ZCraft's workspace/hub-jailed `zcraft` tool directly to Claude Desktop, Cursor, VS Code, and other MCP hosts.

## [0.1.259] - 2026-12-22

Shipped **ZCraft Zero-Crate Feature Wave (Track 2)** — adding ISO Tagged/Archival PDF (`PDF/UA-1`, `PDF/A-2b`, `PDF/A-3b`, `PDF/A-2b + PDF/UA-1`), pure-Rust pixel-level visual diffing with Vermilion heatmaps, native ISO/IEC 18004 QR Code vector & PNG encoding, declarative multi-column & card flex layouts across PDF/DOCX, embedded Word media rendering in DOCX→PDF previews, and lossless corporate `.pptx` SlideMaster & Theme cloning (zero new crates).

### ZCraft Track 2 Features (`crates/zenko-zcraft/src/{qr,visual_diff,ir,constants,pdf/layout,word/*,slides/*}.rs`, `crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Native Tagged & Archival PDF (`pdf/layout.rs`, `constants.rs`):** Wired `krilla 0.8.2` `Archival::{A2_B, A3_B}`, `Accessibility::UA1`, full semantic `TagTree` (`Hn`, `P`, `BlockQuote`, `Code`, `Figure`, `Div`, tagged `Link` annotations), PDF 1.7-compliant `Artifact` markers (`Background` with BBox, `PaginationOther`, `Watermark`, `Layout`), UTC `creation_date`, and automatic `Outline` fallback via `conformance: standard|pdf_a2b|pdf_a3b|pdf_ua1|pdf_a2b_ua1`.
- **Pure-Rust Visual Pixel-Diff & Vermilion Heatmap (`visual_diff.rs`, `action: "visual_diff"`, `zenko zcraft visual-diff`):** Added `visual_diff_pdf_bytes` and `visual_diff_documents_bytes` (PDF/DOCX/XLSX/PPTX) powered by `hayro::vello_cpu::Pixmap` computing exact similarity percentages, 16×16 tile BFS connected-component `diff_bboxes`, and a Zenko Vermilion (`#ea5829`) overlay heatmap PNG auto-attached for multimodal agent QA.
- **Pure-Rust ISO/IEC 18004 QR Codes (`qr.rs`, `ZCraftBlock::QrCode`):** Added zero-dependency Byte-mode QR encoding (Versions 1–10 EC Level M, GF(256) Reed-Solomon, 8-mask penalty optimizer), batched `krilla` vector PDF paths, and `Pixmap` PNG embedding for DOCX.
- **Declarative Flex Layout Blocks (`ir.rs`, `pdf/layout.rs`, `word/create.rs`, `zcraft_tool.rs`):** Added `ZCraftBlock::Card` (shaded container with optional 10% accent rail) and `ZCraftBlock::Columns` (proportional multi-column layout for resumes, invoices, and comparison grids) with recursive path jailing for nested `Image` blocks.
- **DOCX Embedded Media in PDF/Previews (`word/{inspect,surgical}.rs`, `pdf/layout.rs`):** Added `inspect_docx_with_media` extracting `<w:drawing>` relationships (`word/media/*`) into `mem://` payloads rendered natively by `krilla` during `docx_to_pdf_bytes` and WebUI previews.
- **Corporate `.pptx` SlideMaster & Theme Cloning (`slides/{model,create}.rs`, `template_path`, `--template`):** Clones `ppt/slideMasters/*`, `ppt/slideLayouts/*`, `ppt/theme/*`, master/layout-referenced `ppt/media/*`, and detected aspect ratios byte-for-byte with valid ECMA-376 `[Content_Types].xml` and OPC relationships.

## [0.1.258] - 2026-12-22

Shipped **ZCraft Performance & Low-RAM Turbo Pass** — eliminating repeated system font reloads, quadratic TrueType re-parsing during text wrapping, read-only ZIP payload heap copies, full-document `.clone()` spikes, and serial multi-page PDF rasterization (zero new crates).

### ZCraft Performance & Memory Optimizations (`crates/zenko-zcraft/src/{fonts,ooxml,ooxml_schema,pdf/render,pdf/ops,pdf/workbench,slides/*,word/*,sheets/*,ingest,archive,dump,batch}.rs`)
- **Process-Wide Font Cache & O(1) ASCII Glyph Metrics (`fonts.rs`):** Added `OnceLock<RwLock<...>>` caching for `FontBundle::load_system()` (keyed dynamically by `ZENKO_ZCRAFT_FONT_DIR`), precomputed `[f32; 128]` ASCII horizontal-advance tables on font load (zero per-word `Face::parse`), and rewrote `wrap_text` / `wrap_code` to linear O(N) width accumulation with zero intermediate `format!` allocations.
- **Zero-Copy Read-Only OOXML View (`ooxml.rs`, `ooxml_schema.rs`, 14 read-only callers):** Added `OoxmlRead` trait + borrowed `OoxmlArchiveView<'a>` indexing ZIP central directories directly over `&'a [u8]` slices (eliminating heap clones of unused compressed media entries across `inspect_*`, `validate_*`, `read_xlsx_range_bytes`, `pptx_to_pdf_with_mode`, `ingest`, `archive`, `dump`, and `batch`), unified `validate_docx_bytes` into a single ZIP parse, and pre-allocated exact capacities in `OoxmlArchive::to_bytes()`.
- **Zero Full-Document Buffer Clones (`pdf/{ops,workbench}.rs`, `slides/{create,surgical}.rs`):** Removed 14 redundant `bytes.clone()` / `out_bytes.clone()` allocations across PDF and PPTX receipts.
- **Bounded Parallel Multi-Page Rasterization (`pdf/render.rs`):** Added zero-dependency `std::thread::scope` parallelism (`<= 4` workers) for multi-page `hayro` PNG renders while keeping single-page previews zero-overhead and preserving deterministic page ordering.

## [0.1.257] - 2026-12-21

Completed the **ZCraft Engineering Safety & Stress Audit** plus full stripped release verification — zero production `.unwrap()`/`.expect()`/`panic!`/`unreachable!`/regex across all 51 ZCraft Rust files, 5,000-row Excel & multi-author Word stress coverage, and corrupt/truncated input fuzz resilience.

### ZCraft Safety Audit, Stress Suite & Release Verification (`crates/zenko-zcraft/src/{sheets/formula.rs,lib.rs}`)
- **Zero-Panic Production Audit (51 Files):** Audited every file in `crates/zenko-zcraft/src/`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-webui/src/api/zcraft.rs`, and `crates/zenko-cli/src/zcraft_cmd.rs`; eliminated the final `unreachable!()` in `sheets/formula.rs::parse_let_call` using direct pattern matching — verified **0** `.unwrap()`, `.expect()`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, or `Regex::new` in production code.
- **Scale Stress & Fuzz-Resilience Test Suite (`step3_zcraft_stress_and_corrupt_input_resilience`):** Added end-to-end tests covering 5,000-row Excel `transform_xlsx` (filter + sort + deduplicate) -> live `=SUMIFS` `pivot_xlsx` (0 formula errors, valid OPC schema), multi-author Word tracked-changes selective accept/reject + comment cleanup, and zero-panic resilience against empty/garbage/truncated ZIP, PDF, PNG, JPEG, GIF, WebP, and out-of-range page selectors.
- **Stripped Release Build & Release-Mode Benchmark:** Verified `zenko-zcraft` (28/28), `zenko-tools zcraft_tool` (17/17), `zenko-webui` (4/4), and stripped `target/release/zenko zcraft bench --json`.

## [0.1.256] - 2026-12-21

Shipped the **WebUI ZCraft Document Workbench** inside Zenko Hub — a clean 60/30/10 local document viewer & action studio with multi-page PNG page flipping, live Markdown/Excel sheet inspection, QA scoring, and one-click pure-Rust PDF/Office actions.

### WebUI ZCraft Workbench & Expanded API (`crates/zenko-webui/src/{api/zcraft.rs,lib.rs}`, `crates/zenko-zcraft/src/constants.rs`, `webui/src/components/{hub/ZCraftWorkbenchDrawer.tsx,views/AutomationView.tsx}`)
- **Jailed Live Document Inspection (`GET /api/zcraft/inspect`):** Inspects any workspace/hub document (PDF, DOCX, XLSX, PPTX, ODS, ODT, RTF, LaTeX, CSV, Markdown, HTML, EPUB, IPYNB, EML, Images) returning format telemetry, page/sheet/slide count, live extracted Markdown snippet (24k char cap), and formatted Excel sheet ranges (`read_xlsx_range_bytes`) with strict path-jail enforcement.
- **Expanded One-Click Quick Actions (`POST /api/zcraft/quick-op`):** Extended centralized `PDF_QUICK_OPS` with `bates_stamp` (custom prefix + Bates/page footer), `protect_pdf` (PDF 2.0 AES-256 encryption), `redact_pdf` (destructive literal PII scrub), `notes_pages` (PowerPoint Speaker Notes PDF), and `handouts_4` (4-slides-per-page Letter handout grid PDF), all writing safely into `hub:zcraft/`.
- **60/30/10 ZCraft Workbench Drawer (`ZCraftWorkbenchDrawer.tsx`, `AutomationView.tsx`):** Upgraded Zenko Hub with a focused Workbench opened from any supported Hub file featuring: multi-page PNG page flipper (`110`/`150` DPI), live Markdown viewer with one-click Copy, multi-sheet Excel grid switcher, live QA score badge (`/api/zcraft/qa`), **Save Copy To…** destination picker (`/api/zcraft/destinations` + `/api/zcraft/copy`), declarative format-aware action bar with inline parameter inputs (zero `window.prompt`), and one-click **Open Output** switching.

## [0.1.255] - 2026-12-21

Shipped **Native Pure-Rust Raster Image Embedding** for Zenko ZCraft Word (`.docx`) and PowerPoint (`.pptx`) plus live `PPTX -> PDF/PNG` embedded picture rendering — zero extra crates, zero LibreOffice, and full workspace/hub path-jail enforcement.

### Pure-Rust ZCraft Media Engine (`crates/zenko-zcraft/src/{media,constants,ir}.rs`, `word/create.rs`, `slides/{model,create,inspect,surgical}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/zcraft_cmd.rs`)
- **Zero-Dependency Raster Image Header & Fit Engine (`media.rs`):** Detects PNG (`IHDR`), JPEG (`SOF0–SOF15`), GIF, and WebP (`VP8X`, `VP8 `, `VP8L`) magic bytes & exact pixel dimensions directly in pure Rust (`MAX_EMBED_IMAGE_BYTES` 16 MiB cap), with 96-DPI aspect-ratio fitting (`fit_image_no_upscale_pt` for Word, `fit_image_contain_pt` for slide picture frames) and `krilla::image::Image` decoding.
- **Native Word `<w:drawing>` Image Embedding (`word/create.rs`, `ir.rs`):** Added zero-regex standalone Markdown image parsing (`![Caption](path)` -> `ZCraftBlock::Image`) so Markdown and block specs embed real `word/media/imageN.<ext>` assets with ECMA-376 `<w:drawing><wp:inline><pic:pic><a:blip r:embed="..."/>`, centered captions, `[Content_Types].xml` media defaults, and `document.xml.rels` image relationships (passing `audit_ooxml_schema`).
- **Native PowerPoint `<p:pic>` Slides & Pure-Rust PDF/PNG Rendering (`slides/{model,create,inspect,surgical}.rs`):** Added `SlideLayoutKind::Image` + `SlideSpec.{image, image_caption}` (full-frame centered or 62/38 split with bullets) embedding `ppt/media/imageN.<ext>` in both `create_pptx` and `edit_pptx` (`add_slides`); parses `<p:pic>` back in `inspect.rs` and draws every embedded slide picture onto `krilla` surfaces so full slides, Notes Pages, 2/3/4/6-up Handouts, and `preview` PNGs render slide images cleanly.
- **Strict Image Path Jailing (`zcraft_tool.rs`):** Added zero-regex `jail_markdown_image_paths` inside `resolve_markdown_and_blocks` and jailed `SlideSpec.image` across `create_pptx` and `edit_pptx` (blocking traversal escapes while leaving remote `http(s)://` URIs untouched), plus `media_embed_docx_pptx` benchmark coverage.

## [0.1.254] - 2026-12-21

Shipped **Zenko ZCraft Wave 7** (`deckcraft`-inspired) — completing the 4-Wave ArtCraft pure-Rust suite with lossless slide organization (`organize_pptx`), Notes Pages & 2/3/4/6-up Handout Grid PDF exports (`notes_pages`, `handouts_2|3|4|6`), rich inline DrawingML slide runs, and native ECMA-376 `<p:timing>` entrance animations (zero new crates).

### Pure-Rust DeckCraft Slides Engine (`crates/zenko-zcraft/src/slides/{model,create,surgical}.rs`, `crates/zenko-core`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`, `webui/`)
- **Lossless Slide Organizer (`organize_pptx`):** Reorders slides (`slide_order: [4, 1, 2]`), duplicates slides (cloning `slideN.xml`, `_rels/slideN.xml.rels`, and linked `notesSlideN.xml` cleanly into fresh parts), and deletes slides while preserving SlideMasters, SlideLayouts, Themes, Charts, Media, and untouched slides byte-for-byte.
- **Speaker Notes Pages & Handout Grid PDF Exports (`pptx_to_pdf_with_mode`, `convert --export-mode`):** Renders `.pptx` decks into crisp portrait Letter PDFs using affine `krilla::geom::Transform` scaling across 6 layouts: `slides` (default full-canvas), `notes_pages` (framed slide thumbnail + wrapped speaker notes or ruled writing lines), `handouts_2` (1×2), `handouts_3` (3 slides + ruled writing lines), `handouts_4` (2×2), and `handouts_6` (2×3).
- **Rich Inline Slide Runs & Native `<p:timing>` Entrance Animations (`slides/create.rs`):** Reuses `parse_inline_spans` to render real inline `**bold**`, `*italic*`, `~~strike~~`, monospace accent `` `code` ``, and underlined links inside DrawingML slide textboxes; adds `SlideAnimationKind` (`appear | fade | fly_in | wipe`) and `animate_by_paragraph: true` step builds emitting ECMA-376 `<p:timing>` click-effect timelines, plus CLI `organize-pptx`, `create-pptx --animation`, `convert --export-mode`, and `wave7_deckcraft_slides` bench.

## [0.1.253] - 2026-12-21

Shipped **Zenko ZCraft Wave 6** (`wordcraft`-inspired) — a 100% pure-Rust **Word Engine** upgrade adding tracked-changes accept/reject & comment resolution (`review_docx`), bulk CSV/JSON mail merge (`mail_merge`), rich inline DOCX runs with external hyperlinks, native Word TOC fields & `word/footnotes.xml`, plus native `.odt`, `.rtf`, and `.tex`/`.latex` Markdown ingestion (zero new crates).

### Pure-Rust WordCraft Engine (`crates/zenko-zcraft/src/word/{review,merge,create}.rs`, `crates/zenko-zcraft/src/ingest.rs`, `crates/zenko-core`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`, `webui/`)
- **Tracked Changes Review & Comment Management (`word/review.rs`, `review_docx`):** Pure-Rust stack-based byte-span XML rewriter supporting `list`, `accept_all`, `reject_all`, `accept_by_author`, and `reject_by_author` over `<w:ins>`/`<w:del>` (converting `<w:delText>` back to `<w:t>` when rejecting deletions) plus full or ID-targeted margin comment resolution (`remove_comments` / `resolve_comment_ids`) preserving untouched OOXML parts byte-for-byte.
- **Bulk CSV/JSON Mail Merge (`word/merge.rs`, `mail_merge`):** Combines any `.docx` template with 1–100 JSON or CSV recipient records (`records` / `records_csv`) to emit a `.zip` of personalized `.docx` files (`zip_docx`), a `.zip` of `.pdf` files (`zip_pdf`), or 1 combined multi-letter PDF (`merged_pdf`) with deterministic slug filenames (`filename_field`).
- **Rich Inline Word Runs, Native TOC & Footnotes (`word/create.rs`):** Reuses `parse_inline_spans` across paragraphs, lists, task items, callouts, and table cells to emit true `<w:b/>`, `<w:i/>`, `<w:strike/>`, shaded monospace code runs, clickable `<w:hyperlink>` external relationships, optional native Word `TOC \o "1-3" \h \z \u` fields (`toc: true` + `word/settings.xml` `updateFields`), and `word/footnotes.xml` (`[^1]` footnotes).
- **Native `.odt`, `.rtf` & `.tex`/`.latex` Ingestion (`ingest.rs`):** Added zero-regex pure-Rust `OdtConverter` (`content.xml` XML FSM), `RtfConverter` (group-stack control-word FSM stripping font/color/stylesheet headers), and `LatexConverter` (structural command/environment scanner), plus CLI subcommands (`review-docx`, `mail-merge`, `create-docx --toc`) and `wave6_wordcraft_word` bench.

## [0.1.252] - 2026-12-21

Shipped **Zenko ZCraft Wave 5** (`gridcraft`-inspired) — upgrading Zenko's pure-Rust Excel engine to **90+ Excel functions**, full Excel `numfmt` currency/percentage/date rendering, deterministic `read_range`, `transform_xlsx` (filter/sort/deduplicate), live `=SUMIFS`/`=COUNTIFS` `pivot_xlsx` cross-tab generation, and native LibreOffice `.ods` spreadsheet ingestion (zero new crates).

### Pure-Rust GridCraft Excel Engine (`crates/zenko-zcraft/src/sheets/{numfmt,transform,formula,model,inspect,surgical}.rs`, `crates/zenko-zcraft/src/ingest.rs`, `crates/zenko-core`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`, `webui/`)
- **Excel `numfmt` Formatter & O(1) Serial Calendar (`sheets/numfmt.rs`):** Parses built-in ECMA-376 `numFmtId` codes (0–49) and custom `xl/styles.xml` `<numFmts>` to render currency (`$#,##0.00`), percentages (`0.0%`), thousands grouping (`#,##0`), negative parens (`($#,##0.00)`), and 1900 serial dates (`yyyy-mm-dd`, `mm/dd/yyyy`, `d-mmm-yy` via Howard Hinnant O(1) civil calendar math) across `xlsx_to_markdown`, `xlsx_to_csv`, `xlsx_to_pdf_bytes`, `read_range`, and Excel's `TEXT()` formula.
- **90+ Pure-Rust Excel Formula Functions (`sheets/formula.rs`):** Expanded recursive-descent evaluator with lexically scoped `LET(...)` variables, wildcard (`*`/`?`) criteria matching, multi-criteria aggregation (`SUMIFS`, `COUNTIFS`, `AVERAGEIFS`, `MAXIFS`, `MINIFS`), array/stats (`SUMPRODUCT`, `IFNA`, `SWITCH`, `CHOOSE`, `RANK`/`RANK.EQ`, `PERCENTILE`/`PERCENTILE.INC`, `LARGE`, `SMALL`, `STDEV.P`, `VAR`/`VAR.P`), math (`INT`, `TRUNC`, `CEILING`, `FLOOR`, `MROUND`, `QUOTIENT`, `SIGN`, `LN`, `LOG`, `LOG10`, `EXP`, `PI`, `EVEN`, `ODD`), Excel serial dates (`DATE`, `YEAR`, `MONTH`, `DAY`, `DAYS`, `EDATE`, `EOMONTH`, `WEEKDAY`, `DATEVALUE`, `TODAY`), text (`TEXTJOIN`, `SUBSTITUTE`, `REPLACE`, `FIND`, `SEARCH`, `VALUE`, `TEXT`, `REPT`, `PROPER`, `CLEAN`, `EXACT`), and info/logic (`ISTEXT`, `ISNONTEXT`, `ISLOGICAL`, `ISNA`, `XOR`, `NA`, `N`).
- **Targeted Range Slicing, Transforms & Live Pivots (`sheets/transform.rs`):** Added `read_range` (`Sales!A1:F25` formatted slices + formulas), `transform_xlsx` (11 filter ops, multi-key numeric-aware sort, column/full deduplication, row limit preserving untouched sheets/charts byte-for-byte), and `pivot_xlsx` (GroupBy `row_field` × optional `col_field` cross-tab with `sum|avg|count|min|max` and live cross-sheet `=SUMIFS`/`=COUNTIFS`/`=AVERAGEIFS`/`=MAXIFS`/`=MINIFS` + `=SUM` totals).
- **Native `.ods` Ingestion (`ingest.rs`):** Added pure-Rust `OdsConverter` (`content.xml` XML FSM handling `table:number-columns-repeated` & `table:number-rows-repeated`) for `to_markdown`, `inspect`, and `convert`, plus CLI commands (`read-range`, `transform-xlsx`, `pivot-xlsx`) and `wave5_gridcraft_excel` bench.

## [0.1.251] - 2026-12-21

Shipped **Zenko ZCraft Wave 4** (`pdfcraft`-inspired) — a 100% pure-Rust **PDF Workbench** adding coordinate-grounded search, review annotations & auto-highlighting, PDF 2.0 AES-256 encryption/decryption, interactive AcroForm field authoring, bookmark CRUD, logical `/PageLabels`, and Arlington-style structural auditing (zero new crates).

### Pure-Rust PDF Workbench (`crates/zenko-zcraft/src/pdf/{workbench,validate,spatial}.rs`, `crates/zenko-core`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`, `webui/`)
- **Coordinate-Grounded Search & Auto-Highlight Annotations (`search_pdf`, `list_annotations`, `annotate_pdf`):** Searches PDFs via 2D content-stream span coordinates returning `{ page, snippet, bbox, pdf_rect }`; reads all existing `/Annots` comments/highlights/links; adds native `/Highlight`, `/Underline`, `/StrikeOut` (with exact ISO 32000 `/QuadPoints` via automatic `find_text` search), sticky `/Text` notes, and `/FreeText` callouts.
- **PDF 2.0 AES-256 Password Protection & Decryption (`protect_pdf`, `unlock_pdf`):** Encrypts PDFs natively using `lopdf`'s built-in `EncryptionVersion::V5` (`Aes256CryptFilter`) with OS CSPRNG 32-byte keys and granular print/copy/modify/annotate permissions; decrypts password-protected PDFs via `LoadOptions::with_password` back to standard unencrypted PDFs.
- **AcroForm Field Authoring, Bookmarks & Logical `/PageLabels` (`add_form_fields`, `list_bookmarks`, `set_bookmarks`, `set_page_labels`):** Creates fillable `/Tx` text inputs, `/Btn` checkboxes, and `/Ch` dropdown menus directly on any PDF (round-trippable with `list_forms`/`fill_form`); reads and rewrites `/Outlines` bookmark trees and ISO 32000 `/PageLabels` number trees (`roman_lower`, `decimal`, prefixes like `A-`).
- **Arlington-Style Deep PDF Audit (`validate_pdf_bytes`):** Audits `/Catalog` -> `/Pages` -> `/Page` `/Parent` back-pointers, `/MediaBox` geometry, `/Annots` `/Subtype` + `/Rect`, and `/Outlines` targets for dangling references (`arlington_checks_passed`, `dangling_refs`, `annotation_count`, `bookmark_count`), plus new CLI commands & `wave4_pdfcraft_workbench` bench.

## [0.1.250] - 2026-12-21

Shipped **Zenko ZCraft Wave 3** — an OpenPDF-inspired, 100% pure-Rust **PDF Manipulation & Privacy Toolkit** (`organize_pdf`, `compress_pdf`, destructive `redact_pdf`, `images_to_pdf`, `stamp_pdf`, `sanitize_pdf`) plus one-click **WebUI ZCraft Vault Quick Actions** inside Zenko Hub (zero Ghostscript, zero qpdf, zero new crates).

### Pure-Rust OpenPDF Toolkit (`crates/zenko-zcraft/src/pdf/ops.rs`, `crates/zenko-core`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Page Organizer (`organize_pdf`):** Deterministic 1-based page reordering (`page_order: [3, 1, 2]`), selective page deletion (`delete_pages`), and cumulative clockwise rotation (`0|90|180|270` via `/Rotate`) with unreachable object pruning and ID renumbering.
- **Stream Optimizer (`compress_pdf`):** Flate-compresses uncompressed PDF content/font/metadata streams via `flate2`, prunes unreachable objects, optionally strips metadata (`strip_metadata`), and reports exact `before_bytes -> after_bytes` and `savings_pct`.
- **True Destructive Redaction (`redact_pdf`):** Scrubs literal matched strings/PII directly out of decoded PDF content-stream text operators (`Tj`, `TJ`, `'`, `"`) AND the `/Info` dictionary (supporting ASCII case-insensitive matching) so copy/paste and binary inspection cannot recover redacted text.
- **Image Packager (`images_to_pdf`), Bates Stamper (`stamp_pdf`) & Metadata Sanitizer (`sanitize_pdf`):** Packages 1–64 PNG/JPEG/GIF/WebP images with optional captions into a multi-page `krilla` PDF (`fit_to_page` or original size); stamps Bates sequence IDs (`EXH-0001`), running headers, footers (`{{page}}`/`{{total}}`/`{{bates}}`), and `Page N / M` onto existing PDFs; and strips sensitive `/Info` keys, XMP `/Metadata`, and active script hooks (`/JavaScript`, `/OpenAction`, `/AA`).
- **CLI & Benchmarks:** Added `zenko zcraft organize-pdf`, `compress-pdf`, `redact-pdf`, `images-to-pdf`, `stamp-pdf`, and `sanitize-pdf`, plus `wave3_openpdf_toolkit` timing in `zenko zcraft bench`.

### WebUI ZCraft Vault Quick Actions (`crates/zenko-webui/src/api/zcraft.rs`, `crates/zenko-webui/src/lib.rs`, `webui/src/components/views/AutomationView.tsx`, `webui/src/components/chat/ZCraftArtifactCard.tsx`)
- **Jailed Quick-Op Endpoint (`POST /api/zcraft/quick-op`):** Executes `compress`, `rotate_90`, `sanitize`, `to_markdown`, and `to_pdf` purely in Rust over strictly jailed workspace/hub files, saving outputs straight into `hub:zcraft/` with Axum integration coverage.
- **One-Click Zenko Hub Controls:** Added clean 60/30/10 action buttons (**Compress**, **Rotate 90°**, **Sanitize**, **To PDF**, **To MD**) on matching Zenko Hub files plus updated `ZCraftArtifactCard` labels for all 6 new PDF actions.

## [0.1.249] - 2026-12-21

Shipped **Zenko ZCraft Wave 2** — an APITemplate-inspired, publication-grade pure-Rust **Rich Inline PDF Engine, 2-Pass Auto TOC + Native PDF Bookmarks, Vector Task Checkboxes, Layout Controls & Data-Driven Document Templates** (zero Chromium, zero HTML-to-PDF browser bloat, zero new crates).

### Publication-Grade Rich PDF & Data Templates (`crates/zenko-zcraft/src/pdf/{inline,layout}.rs`, `ir.rs`, `word/create.rs`, `slides/create.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Zero-Regex Mixed-Font Inline Rich Text (`pdf/inline.rs`):** TrueType-measured word-wrapping across mixed `**bold**`, `*italic*`, `***bold italic***`, `` `inline code` `` (tinted monospace pill with hairline border), `~~strikethrough~~`, `[^id]` superscript footnotes (with bottom footnote definitions), and clickable `[label](https://...)` / `mailto:` PDF URI link annotations (blocking unsafe URI schemes and preserving `snake_case` identifiers) across paragraphs, lists, callouts, and table cells.
- **True 2-Pass Auto TOC & Native PDF Outline/Bookmarks (`toc: true`):** Computes exact body pagination in Pass 1, renders a styled Table of Contents with dot leaders, right-aligned page numbers, and clickable internal `XyzDestination` jump links in Pass 2, and embeds a hierarchical `/Outlines` bookmark tree (`H1 -> H2 -> H3`) directly in the PDF Catalog via `krilla::outline::Outline`.
- **GFM Vector Checkboxes, Cover Page & Layout Controls:** Added first-class `ZCraftBlock::TaskList` (`- [x]` / `- [ ]` rendered as crisp vector accent checkboxes in PDF, `☑`/`☐` in DOCX, and `✓`/`○` in PPTX), dedicated typographic `cover_page: true`, asymmetric `margins` (`{ top, right, bottom, left }`), `orientation: "portrait" | "landscape"`, `a3` / `a3_landscape` page presets, and custom `footer_text` with `{{page}}` / `{{total}}` substitution.
- **Data-Driven Document Templates (`variables`):** Wired Zenko's zero-regex stack template engine (`{{var}}`, `{{#if}}`, `{{#each}}`) directly into `create_pdf`, `create_docx`, and `create_pptx` (both tool parameters and `--vars-json` CLI flags) + added `wave2_publication_pdf` benchmark to `zenko zcraft bench`.

## [0.1.248] - 2026-12-21

Shipped **Zenko ZCraft Wave 1** — a pure-Rust, Marker-inspired **Spatial PDF Layout Engine** (`xy_cut`, repeating header/footer stripping, font-size heading inference, coordinate-cluster GFM table reconstruction, scanned-page VLM escalation detection, and heading-aware grounded RAG chunks) with zero ML weights, zero Python, and zero new crates.

### Marker-Inspired Pure-Rust Spatial PDF Engine (`crates/zenko-zcraft/src/pdf/spatial.rs`, `ingest.rs`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **2D Matrix Span Extractor & Recursive XY-Cut (`extract_pdf_spatial`, `xy_cut_regions`):** Parses PDF content streams (`q`/`Q`/`cm`/`BT`/`ET`/`Tm`/`Td`/`TD`/`T*`/`Tf`/`Tj`/`TJ`) into exact `(x, y, w, h, font_size)` spans and applies projection-profile Recursive XY-Cut with prose-vs-table discrimination so multi-column PDFs read strictly column-by-column without breaking tabular grids.
- **Statistical Artifact Stripper & Font-Size Heading Histogram:** Detects digit-normalized repeating headers, footers, and page numbers (`Page N / M`) across top/bottom 11% page bands and strips them cleanly; computes document-wide weighted modal body font size to infer `#` / `##` / `###` Markdown heading levels deterministically.
- **Coordinate-Cluster Table Reconstructor & Scanned-Page Detector:** Clusters aligned multi-column X-intervals across consecutive rows into clean GFM Markdown tables; detects image-only scanned pages (supporting both inline and indirect `/Resources` XObjects + inline `BI` images) and garbled CMap streams via `needs_vision_ocr_pages` so agents selectively invoke `zcraft preview` for Vision LLM OCR.
- **Grounded RAG Chunks & Tool/CLI Integration (`output_mode: markdown | chunks | json`):** Emits heading-aware `PdfRagChunk` payloads carrying `heading_path`, `page_start..page_end`, `bbox`, `token_est`, and `markdown`; attached `spatial_telemetry` to PDF `inspect`, upgraded `convert` (`.pdf -> .md`), added `--output-mode` / `--no-strip-artifacts` / `--chunk-max-chars` on `zenko zcraft to-markdown`, and added `spatial_pdf_xycut_rag` to `zenko zcraft bench`.

## [0.1.247] - 2026-12-21

Hardened **Zenko ZCraft Upgrades A–D** with strict zero-hardcoding centralization, declarative tables, typed state machines, and upgraded algorithms.

### Algorithmic & Declarative Cleanup (`crates/zenko-zcraft/src/{constants,charts,ooxml_schema,ingest,slides/{svg_compile,inspect,surgical},sheets/create}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`)
- **Centralized Constants, Tables & `Rgb8` Hex Algebra (`constants.rs`):** Moved ECMA-376 XML namespace URIs, OPC relationship types, and MIME content-types into `ooxml_ns`; centralized `BATCH_MODE_NAMES`, `SLIDE_TRANSITION_NAMES`, `OOXML_REQUIRED_DEFAULT_EXTS`, `OOXML_MEDIA_EXTENSIONS`, `INGEST_EXTENDED_EXTENSIONS`, `INGEST_CONVERTIBLE_TO_MD_EXTENSIONS`, `CHART_SI_SUFFIXES`, 26 `SVG_NAMED_COLORS`, and `EXIF_IFD0_TAGS`; deduplicated `Rgb8::to_hex`, `to_argb_hex`, and `from_hex` across all modules and eliminated duplicated extension/enum lists in `zcraft_tool.rs`.
- **Heckbert 1-2-5 Nice-Number Chart Axis Scaling (`charts.rs`):** Replaced naive `raw * 1.1` chart ceiling with Heckbert's `1-2-5` nice-number algorithm (`nice_axis_ceil`) + declarative SI suffix lookup (`CHART_SI_SUFFIXES`) and replaced loose boolean flags with typed `ChartSeriesSlot` / `ChartTextTarget` FSM enums.
- **Typed Enum Dispatch & O(1) LUTs (`slides/{inspect,surgical}.rs`, `ingest.rs`):** Replaced imperative `if/else if` ladders with `VectorRenderKind` enum classification, `ImageMagicFormat::detect` magic-byte dispatch, `FeedField` typed FSM, compile-time 128-byte `BASE64_DECODE_LUT`, and a unified `SlideParseCtx::apply_tag_attrs` handler eliminating duplicated `StartTag`/`EmptyTag` branches.

## [0.1.246] - 2026-12-21

Shipped **Zenko ZCraft Upgrade D** — unified pure-Rust **`to_markdown` Document Ingestion Hub** covering 15+ formats (Office, PDF, ZIP, EPUB, Jupyter `.ipynb`, HTML/RSS/Atom, `.eml` email, and binary PNG/JPEG/WebP/GIF EXIF metadata) with deterministic bounded chunking.

### Unified Pure-Rust `to_markdown` Ingestion Hub (`crates/zenko-zcraft/src/ingest.rs`, `crates/zenko-core`, `crates/zenko-tools`, `crates/zenko-cli`, `webui/`)
- **Declarative `DocumentConverter` Registry (Zero New Crates, Zero Regex):**
  - **EPUB (`.epub`):** Reuses zip-bomb-safe `OoxmlArchive`, reads `META-INF/container.xml` + `.opf` manifest/spine reading order, and converts every XHTML chapter to clean Markdown.
  - **Jupyter Notebooks (`.ipynb`):** Extracts Markdown cells, language-fenced code cells, and trimmed stdout/`text/plain`/error outputs while stripping noisy base64 image payloads.
  - **HTML / XHTML / RSS / Atom:** Deterministic zero-regex stack FSM (`html_to_markdown`) stripping `<script>`/`<style>`/`<svg>` while preserving headings, links, lists, code blocks, and GFM tables, plus automatic RSS 2.0 / Atom feed digesting.
  - **Email (`.eml`):** RFC-5322 folded header parsing, MIME multipart extraction (preferring `text/plain` with HTML-to-Markdown fallback), and pure-Rust `quoted-printable` + `base64` decoding.
  - **Image EXIF & Binary Headers (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`):** Pure-Rust byte-level parser reading PNG `IHDR`/`tEXt`, JPEG `SOF0`–`SOF2` + APP1 TIFF IFD0 EXIF tags (`Make`, `Model`, `Software`, `DateTime`, `Orientation`, `Artist`), WebP `VP8X`, and GIF dimensions.
- **Bounded Chunked Reading & CLI/Tool/WebUI Integration:** Added read-only `to_markdown` action (`offset_chars` / `max_chars` / `next_offset_chars`), auto-routed `inspect` and `convert` (`-> md|txt`) for all new formats, added `zenko zcraft to-markdown` + `ingest_4formats_to_md` bench timing, and updated `ZCraftArtifactCard`.

## [0.1.245] - 2026-12-21

Shipped **Zenko ZCraft Upgrade C** — pure-Rust zero-regex **SVG → Native Editable DrawingML** vector compiler for PowerPoint slides (`svg_canvas`) with matching `krilla` PDF/PNG preview rendering.

### Pure-Rust SVG → Native DrawingML Compiler (`crates/zenko-zcraft/src/slides/svg_compile.rs`, `slides/{model,create,inspect,surgical,layout_solver}.rs`)
- **Natively Editable PowerPoint Vectors (`SlideLayoutKind::SvgCanvas`, `SlideSpec.svg`):** Compiles inline `<svg>` diagrams (`<rect>` + `rx` rounded rectangles, `<circle>`, `<ellipse>`, `<line>` connectors with exact `flipH`/`flipV` & `<a:tailEnd type="triangle"/>` arrowheads, `<polygon>`, `<polyline>`, `<path d="M/m L/l H/h V/v Q/q C/c Z/z">` custom geometries, `<text>`, nested `<g transform="translate(...)">`, and theme-aware `theme:accent|surface|ink|muted|border|bg` tokens) directly into native `<p:sp>` (`roundRect`, `ellipse`, `<a:custGeom>`) and `<p:cxnSp>` connectors — zero blurry PNG screenshots and zero extra crates.
- **Full Round-Trip Inspection & Pure-Rust PDF/PNG Previews:** Extended `parse_pptx_deck` and `pptx_to_pdf_bytes` to parse and render `<p:cxnSp>` connectors, arrowheads, ellipses, filled/stroked boxes, and `<a:custGeom>` paths directly onto `krilla` PDF surfaces for `hayro` PNG thumbnails.
- **Tool & Benchmark Coverage:** Added `zcraft_tool_upgrade_c_svg_to_native_drawingml` async test and `svg_to_native_pptx` timing inside `zenko zcraft bench --json`.

## [0.1.244] - 2026-12-21

Shipped **Zenko ZCraft Upgrade B** — pure-Rust native editable DrawingML charts across Excel, PowerPoint, and PDF (`Column`, `Bar`, `Line`, `Pie`, `Area`), Excel `<dataValidations>` dropdown lists, and native PowerPoint slide transitions (including Office 365 `morph`).

### Pure-Rust Native Editable DrawingML Charts (`crates/zenko-zcraft/src/charts.rs`, `ir.rs`, `pdf/layout.rs`, `sheets/`, `slides/`)
- **ECMA-376 `<c:chartSpace>` Compiler & Parser:** Emits standards-compliant editable DrawingML charts (`column`, `bar`, `line`, `pie`, `area`) with inline `<c:strLit>`/`<c:numLit>` caches and strict 60/30/10 tonal series palettes derived from the active `DocumentTheme`, plus a zero-regex XML parser (`parse_chart_space_xml`) that reads embedded charts back out of `.xlsx` and `.pptx` archives.
- **Native `krilla` Vector Chart Previews:** Added `draw_chart_on_surface` and `ZCraftBlock::Chart` so Excel charts (`xlsx_to_pdf_bytes`), PowerPoint charts (`pptx_to_pdf_bytes`), and direct PDF report charts all rasterize crisply via `krilla` + `hayro` PNG previews with zero external libraries.

### Excel `<dataValidations>` & PowerPoint Slide Transitions (`crates/zenko-zcraft/src/{sheets/create,slides/{model,create,inspect}}.rs`, `crates/zenko-tools`, `crates/zenko-cli`)
- **Excel Dropdown Lists (`DataValidationSpec`):** `create_xlsx` now supports native `<dataValidations>` dropdown list constraints per worksheet alongside `<conditionalFormatting>` and `<drawing>` charts, passing ECMA-376 OPC schema verification cleanly.
- **PowerPoint Transitions & Chart Layout (`SlideLayoutKind::Chart`, `SlideTransitionKind`):** Added per-slide and deck-wide `default_transition` (`fade`, `push`, `wipe`, `cut`, `split`, and `<mc:AlternateContent>` Office 365 `p159:morph` with `fade` fallback) plus `--transition` on `zenko zcraft create-pptx`.

## [0.1.243] - 2026-12-21

Shipped **Zenko ZCraft Upgrade A** — deeper ECMA-376 OPC/OOXML schema integrity auditing, round-trip portable JSON blueprint exporting (`dump`), and atomic multi-operation transactions with byte-identical rollback (`batch`).

### Deeper ECMA-376 OPC/OOXML Schema Integrity Linter (`crates/zenko-zcraft/src/ooxml_schema.rs`, `crates/zenko-zcraft/src/{word,sheets,slides}/validate.rs`)
- **Zero-Repair-Dialog Structural Auditing (`audit_ooxml_schema`):** Walks every `.rels` manifest and `[Content_Types].xml` across `.docx`, `.xlsx`, and `.pptx` to catch dangling internal OPC relationship targets, duplicate `Relationship Id`s, missing required `rels`/`xml`/media `<Default>` entries, dangling `<Override PartName>` entries, duplicate Word comment IDs, duplicate Excel `sheetId`s / case-insensitive sheet names, and duplicate PowerPoint `sldId` / per-slide shape IDs.
- **Unified Validator Integration:** Exposed `schema_faults` on `DocxValidationReport`, `XlsxValidationReport`, and `PptxValidationReport` so both `verify` and atomic `batch` block corrupted packages automatically.

### Portable JSON Blueprint `dump` & Atomic Multi-Op `batch` (`crates/zenko-zcraft/src/{dump,batch}.rs`, `crates/zenko-core`, `crates/zenko-tools`, `crates/zenko-cli`, `webui/`)
- **Round-Trip Blueprint Exporter (`dump`):** Strips volatile internal XML IDs and emits a replayable `create_*` JSON spec (`replay_spec`) plus an addressable selector table (`p[N]`, `table[T].r[R].c[C]`, `Sheet!A1`, `slide[N].title|shape[K]`) and OPC schema report across `.docx`, `.xlsx`, and `.pptx`.
- **Atomic Transactions (`batch`):** Runs ordered multi-op edits (`edit_docx`, `redline_docx`, `fill_template`, `edit_xlsx`, `assert_formulas_clean`, `edit_pptx`, `assert_layout_clean`) in memory under `atomic`, `stop_on_error`, or `best_effort` mode — rolling back **byte-for-byte identically** on any failed op or OPC schema fault, and auto-mirroring committed outputs to `hub:zcraft/`.
- **CLI, Tool & WebUI Wiring:** Added `dump` (read-only) and `batch` (mutating) to `ZCraftAction`, `zcraft` tool schema/handlers, `zenko zcraft dump|batch|bench`, and `ZCraftArtifactCard`.

## [0.1.242] - 2026-12-21

Added **Zenko ZCraft Vault (`~/zenko_hub/zcraft/`)** automatic output archiving plus one-click WebUI **Save Copy To…**, **Download**, and **Hub Preview** workflows.

### Dedicated ZCraft Vault Directory & Auto-Archiving (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/zcraft_tool.rs`)
- **`~/zenko_hub/zcraft/` (`HUB_SUBDIR_ZCRAFT`):** Added `zcraft` to `HUB_REQUIRED_SUBDIRS` and `HUB_CATEGORIES` so Zenko automatically provisions `~/zenko_hub/zcraft/` on startup and exposes a first-class **ZCraft** category tab in Zenko Hub.
- **Default Vault Routing & Auto-Mirroring:** Omitted `output` arguments on `create_pdf`/`create_docx`/`create_xlsx`/`create_pptx` now automatically generate clean timestamped filenames inside `hub:zcraft/`, and all mutating `zcraft` outputs automatically mirror a copy to `hub:zcraft/` (opt-out via `save_to_vault: false`), returning `vault_path` in the receipt.

### WebUI "Save Copy To…" & Hub Live Preview/Download (`crates/zenko-webui/src/{api/zcraft.rs,lib.rs}`, `webui/src/components/{chat/ZCraftArtifactCard.tsx,views/AutomationView.tsx}`)
- **Safe Copy API (`GET /api/zcraft/destinations`, `POST /api/zcraft/copy`):** Lists server-verified destinations (Zenko ZCraft Vault, Active Workspace, Hub Artifacts, and existing `host_env` directory bookmarks such as Desktop/Documents/Downloads) and copies jailed ZCraft files with strict traversal & symlink-escape denial.
- **Chat Card & Zenko Hub Controls:** Added **Save copy** destination picker and `Vault ✓` badge to `ZCraftArtifactCard`, plus direct **Preview** and **Download** controls on files inside the Zenko Hub browser (`AutomationView`).

## [0.1.241] - 2026-12-21

Added **Zenko ZCraft Productivity Evaluation Suite (`--suite zcraft`)** and multi-format PDF/DOCX/XLSX/PPTX discovery benchmarks inside `zenko debug eval-tools` and `zenko-runtime`.

### Live ZCraft Tool-Calling Eval Suite & Multi-Format Discovery (`crates/zenko-runtime/src/tool_eval.rs`, `crates/zenko-cli/src/cli.rs`)
- **Expanded Full-Catalog Discovery (31 Domains):** Added dedicated DOCX Tracked Changes, XLSX formula auditing, and PPTX presentation deck discovery queries alongside PDF creation/AcroForms, verifying `zcraft` surfaces cleanly with zero sibling collisions and zero black-hole tools.
- **`zenko debug eval-tools --suite zcraft`:** Added 4 isolated multi-turn ZCraft tasks (`zcraft_create_styled_pdf`, `zcraft_redline_docx_contract`, `zcraft_xlsx_formula_audit_and_fix`, `zcraft_create_overflow_free_pptx`) with seeded `.md`/`.docx`/`.xlsx` fixtures and deterministic `ZCraftArtifactQa` verification (checking closed-loop QA scores, Tracked Changes + comments, zero `#DIV/0!` errors, zero slide overflows, and Page-1 PNG smoke rasterization).
- **Zero-Friction ZCraft Execution (`ZPOWERS_KNOWLEDGE_EXEMPT_TOOLS` & Markdown `path` Fallback):** Exempted `TOOL_ZCRAFT` from ZPowers' source-code plan-first redirect gate (preserving strict Plan Mode & Read-Only Subagent enforcement) and accepted `.md`/`.txt` `path` as a fallback for `markdown_file` in `create_pdf`/`create_docx`/`create_pptx` — lifting live real-model `eval-tools --suite zcraft` from **83% → 100% first-try valid (`err=0` across all 4 formats)** while cutting prompt tokens by **41%** (`250.3k → 147.8k`) and wall time by **36%** (`99.3s → 63.2s`).

## [0.1.240] - 2026-12-21

Completed **Stage 5 (Final) of Zenko ZCraft** — adding zip-bomb-safe recursive archive digestion, a unified closed-loop 0–100 QA gate across PDF/DOCX/XLSX/PPTX, and live 60/30/10 embedded WebUI artifact preview, QA, and download cards.

### Zip-Bomb-Safe Recursive Archive Digester & Unified Closed-Loop QA Gate (`crates/zenko-zcraft/src/{archive.rs,qa.rs}`)
- **Recursive Archive Digester (`archive.rs`):** Safely inspects `.zip` bundles recursively (capped at depth 3, 128 files, 32 MiB uncompressed, 100:1 expansion ratio, path-traversal denied) and automatically routes nested `.pdf`, `.docx`, `.xlsx`, `.pptx`, `.csv`, and text/Markdown files through ZCraft's native inspectors.
- **Closed-Loop 0–100 QA Gate (`qa.rs`):** Unified deterministic scorer across PDF, DOCX, XLSX, and PPTX reporting `passed`, `score_0_100`, `structural_ok`, `content_ok`, `layout_or_formula_ok`, optional Page-1 `hayro` PNG render smoke check, and actionable `next_actions` instructions for autonomous self-correction.

### Live WebUI ZCraft Preview/Download/QA API & 60/30/10 Artifact Cards (`crates/zenko-webui/src/api/zcraft.rs`, `webui/src/components/chat/{ZCraftArtifactCard.tsx,ChatCnToolRenderer.tsx}`)
- **Protected WebUI Routes (`/api/zcraft/{file,preview,qa}`):** Added canonical workspace/hub path-jailed file downloads (`X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`, forced `Content-Disposition: attachment`), pure-Rust on-demand CPU PNG page/slide rasterization (`krilla` + `hayro`, zero LibreOffice/Poppler), and live QA scoring—verified with anti-traversal & anti-XSS router tests.
- **Interactive Chat Artifact Cards (`ZCraftArtifactCard.tsx`):** Strictly inherits Zenko's active 60/30/10 global theme variables with format badges, size/unit/formula/overflow/QA pills, multi-page inline pure-Rust PNG previewer with Prev/Next navigation, one-click QA verification, and direct download.

### Deferred `zcraft` Tool & `zenko zcraft` CLI Completion (`crates/zenko-core/`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Stage 5 Actions & Subcommands:** Added read-only `digest_archive` (and auto-`.zip` support in `inspect`), upgraded `verify` with unified closed-loop `qa` reports and optional `render_smoke`, added `zenko zcraft digest-archive`, and expanded `zenko zcraft bench` to benchmark the entire PDF/DOCX/XLSX/PPTX/Archive/QA suite end-to-end.

## [0.1.239] - 2026-12-21

Shipped **Stage 4 of Zenko ZCraft (`crates/zenko-zcraft/src/slides/`)** — a 100% pure-Rust, zero-extra-crate PowerPoint (`.pptx`) engine with a deterministic TrueType font-metric bounding-box overflow solver, AABB shape overlap detector, lossless SlideMaster/Theme/Chart/Media preservation, and pure-Rust PPTX→PDF→PNG previews.

### Pure-Rust ZCraft Slides (`.pptx`) & Deterministic Overflow Solver (`crates/zenko-zcraft/src/slides/{mod,model,layout_solver,create,inspect,surgical,validate}.rs`)
- **PresentationML Geometry & 8 Declarative Slide Layouts (`slides/model.rs`, `slides/create.rs`):** Built ECMA-376 `.pptx` compilation directly over `OoxmlArchive` with exact EMU ↔ point algebra (`1 pt = 12,700 EMU`), 16:9 & 4:3 canvas presets, strict 60/30/10 theme color schemes (`ppt/theme/theme1.xml`), SlideMaster/SlideLayout scaffolding, speaker notes (`ppt/notesSlides/`), Markdown-to-deck splitting (`---` / `#` / `##`), and 8 native layouts (`title`, `section`, `bullets`, `two_column`, `metrics`, `table` with DrawingML `<a:tbl>`, `code`, `quote`).
- **Deterministic Font-Metric Overflow & AABB Overlap Solver (`slides/layout_solver.rs`):** Uses exact TrueType/OpenType glyph advance widths (`FontBundle` / `ttf-parser`) to binary-search the largest fitting font size (0.5 pt resolution) for every text box before XML serialization—preventing text clipping—and runs pairwise axis-aligned bounding-box overlap checks across every slide.
- **Lossless Surgical Editor, Cross-Run Templates & Pure-Rust PPTX→PDF→PNG (`slides/inspect.rs`, `slides/surgical.rs`, `slides/validate.rs`):** Preserves `slideMasters/`, `slideLayouts/`, `theme/`, `charts/`, `media/`, and untouched slides **byte-for-byte** across selector edits (`slide[N].title|body|shape[K]|notes`), cross-run `<a:r><a:t>` literal `find`/`replace`, `fill_template` (`{{var}}`, `{{#if}}`, `{{#each}}`), speaker notes updates, and slide appends; renders `.pptx` directly to `krilla` PDF → `hayro` PNG thumbnails (zero LibreOffice/Poppler) and exports slide-by-slide Markdown.

### Deferred `zcraft` Tool & `zenko zcraft` CLI Expansion (`crates/zenko-core/`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Stage 4 Actions on Single Deferred `zcraft` Tool:** Added `create_pptx` and `edit_pptx`, unified `.pptx` support in `fill_template`, `inspect` (`pptx_telemetry`), `convert` (`pptx->pdf|md`, `md->pptx`), `preview` (`PPTX -> krilla PDF -> hayro PNG` with `vision_attached: true`), `verify` (OOXML + TrueType overflow/overlap audit), and `diff`—maintaining `0` eager wire overhead, `0` sibling collisions, and `0` black-hole tools.
- **CLI Subcommands (`zenko zcraft`):** Added `create-pptx`, `edit-pptx`, extended `fill-template`/`inspect`/`convert`/`preview`/`verify`/`diff` for `.pptx`, and added Stage 4 presentation timings to `zenko zcraft bench`.

## [0.1.238] - 2026-12-21

Shipped **Stage 3 of Zenko ZCraft (`crates/zenko-zcraft/src/sheets/`)** — a 100% pure-Rust, zero-extra-crate Excel (`.xlsx`) & RFC-4180 CSV engine with an embedded 35+ function Excel formula evaluator, deterministic cycle/error linter, lossless chart/style-preserving surgical editor, and pure-Rust XLSX→PDF→PNG visual previews.

### Pure-Rust ZCraft Sheets (`.xlsx` / `.csv`) & Formula Engine (`crates/zenko-zcraft/src/sheets/{mod,model,formula,create,inspect,surgical,validate}.rs`)
- **Coordinate Algebra & RFC-4180 CSV FSM (`sheets/model.rs`):** Built deterministic A1 / `$B$4` / `'Q1 Sales'!A1:D10` coordinate parsing/formatting, typed cell values (`Empty`, `Number`, `Text`, `Bool`, `Error`), and a zero-regex RFC-4180 CSV parser/writer supporting quoted fields, escaped quotes, and embedded commas/newlines.
- **Pure-Rust 35+ Function Excel Formula Evaluator & Dependency-Graph Cycle/Error Linter (`sheets/formula.rs`):** Built a recursive-descent Excel formula parser & evaluator with cross-sheet references and memoized dependency-graph traversal supporting aggregation (`SUM`, `AVERAGE`, `MIN`, `MAX`, `COUNT`, `COUNTA`, `MEDIAN`, `PRODUCT`, `STDEV`), conditional aggregation (`SUMIF`, `COUNTIF`, `AVERAGEIF`), logic (`IF`, `IFS`, `AND`, `OR`, `NOT`, `IFERROR`), lookups (`VLOOKUP`, `HLOOKUP`, `XLOOKUP`, `INDEX`, `MATCH`), financial math (`NPV`, `IRR`, `PMT`, `FV`, `PV`), numeric (`ROUND`, `ABS`, `SQRT`, `POWER`, `MOD`), and text functions (`LEN`, `LOWER`, `UPPER`, `TRIM`, `LEFT`, `RIGHT`, `MID`, `CONCAT`), flagging `#DIV/0!`, `#REF!`, `#NAME?`, `#VALUE!`, `#N/A`, `#NUM!`, stale formula caches, and circular reference chains (`#CYCLE!`).
- **ECMA-376 Styled `.xlsx` Compiler (`sheets/create.rs`):** Generates multi-sheet `.xlsx` workbooks directly over `OoxmlArchive` with strict 60/30/10 themes, pre-evaluated formula caches (`<f>` + `<v>`), deterministic auto-column width sizing, frozen top headers (`ySplit="1"`), `<autoFilter>`, zebra stripes, currency/percent/integer number formats, and native OOXML `<conditionalFormatting>` rules.
- **Lossless Surgical `.xlsx` Editor & Converters (`sheets/inspect.rs`, `sheets/surgical.rs`, `sheets/validate.rs`):** Patches cell updates, appended rows, and newly added sheets while recalculating all cross-sheet formulas and preserving untouched worksheets, charts, drawings, styles, and media parts **byte-for-byte**; provides pure-Rust CSV ↔ XLSX, XLSX → Markdown, XLSX → PDF (`krilla`) → PNG (`hayro`), and deterministic OOXML + formula QA validation.

### Deferred `zcraft` Tool & `zenko zcraft` CLI Expansion (`crates/zenko-core/`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Stage 3 Actions on Single Deferred `zcraft` Tool:** Added `create_xlsx`, `edit_xlsx`, and read-only `formula_check` (gated properly in Plan Mode & read-only subagents), extended `inspect`/`convert`/`preview`/`verify`/`diff` for `.xlsx`/`.csv`, and wired pure-Rust `XLSX -> krilla PDF -> hayro PNG` previews with automatic `vision_attached: true` while keeping `0` eager wire overhead, `0` sibling collisions, and `0` black-hole tools.
- **CLI Subcommands (`zenko zcraft`):** Added `create-xlsx`, `edit-xlsx`, `formula-check`, expanded `inspect`/`convert`/`preview`/`verify`/`diff` for `.xlsx`/`.csv`, and added Stage 3 spreadsheet timings to `zenko zcraft bench`.

## [0.1.237] - 2026-12-21

Shipped **Stage 2 of Zenko ZCraft (`crates/zenko-zcraft`)** — a 100% pure-Rust, zero-dependency Word (`.docx`) surgical editing, Tracked Changes redlining, zero-regex template, and pure-Rust DOCX→PDF/PNG engine.

### Pure-Rust ZCraft Word (`.docx`) Surgical Engine & Zero-Regex Templates (`crates/zenko-zcraft/src/{template.rs,word/{mod,create,inspect,surgical,validate}.rs}`)
- **Zero-Regex Stack Template Engine (`template.rs`):** Added deterministic `{{var}}`, dotted `{{client.address}}`, `{{this}}`, nested `{{#if}}...{{else}}...{{/if}}`, `{{#each}}`, `{{#section}}`, and `{{^section}}` rendering with exact substitution & `unresolved_keys` QA telemetry.
- **ECMA-376 `.docx` Generator (`word/create.rs`):** Built a zero-extra-crate `.docx` compiler directly over `OoxmlArchive` supporting strict 60/30/10 themes, Heading1–4 with `keepNext`, `word/numbering.xml` bullet/ordered lists, proportional DXA tables (`w:tblGrid` + `w:tcW` + repeating `w:tblHeader`), callouts, monospace code blocks, running headers, and native `PAGE`/`NUMPAGES` footers.
- **Lossless Surgical Editor, Cross-Run Coalescer & Native Tracked Changes (`word/surgical.rs`):** Preserves untouched ZIP/media/style parts byte-for-byte; coalesces placeholders/phrases split across arbitrary `<w:r><w:t>` XML runs; supports path-addressed edits (`p[N]`, `table[T].r[R].c[C]`), literal `find`/`replace`, native Word Tracked Changes (`<w:ins>`/`<w:del>`) with author/timestamp & word-level diffs, native Word margin comments (`word/comments.xml` + rels + `[Content_Types].xml`), lossless template filling across body/tables/headers/footers, and pure-Rust DOCX → PDF (`krilla`) & DOCX → Markdown.
- **DOCX Inspector & OOXML Validator (`word/inspect.rs`, `word/validate.rs`):** Extracts structured blocks, tracked insertion/deletion counts, comment counts, headers/footers/media telemetry, and validates required OOXML parts, XML tag stack balance, and unresolved `{{placeholders}}`.

### Deferred `zcraft` Tool & `zenko zcraft` CLI Expansion (`crates/zenko-core/`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd}.rs`)
- **Stage 2 Actions on Single Deferred `zcraft` Tool:** Added `create_docx`, `edit_docx`, `redline_docx`, `fill_template`, and `convert` (`docx->pdf|md`, `md->pdf|docx`, `pdf->md|txt`), upgraded `inspect`/`verify`/`diff` for `.docx`, and enabled pure-Rust `preview` on `.docx` (`DOCX -> krilla PDF -> hayro PNG`, zero LibreOffice, auto-attached to vision) while keeping `0` eager wire bloat, `0` sibling collisions, and `0` black-hole tools.
- **CLI Subcommands (`zenko zcraft`):** Added `create-docx`, `edit-docx`, `redline`, `fill-template`, `convert`, and expanded `bench` to benchmark both PDF and DOCX pipelines end-to-end.

## [0.1.236] - 2026-12-21

Shipped **Stage 1 of Zenko ZCraft (`crates/zenko-zcraft`)** — a 100% pure-Rust, zero-dependency Office & PDF productivity engine wired directly into Zenko's deferred tool system (`zcraft`) and CLI (`zenko zcraft`).

### Pure-Rust ZCraft Core, OOXML Container & PDF Powerhouse (`crates/zenko-zcraft/`)
- **Unified Addressable Document IR & Zero-Regex Parsers (`ir.rs`, `diff.rs`, `error.rs`, `constants.rs`):** Added `ZCraftDoc`, `DetailLevel` (`metadata_only`/`summary`/`full`), deterministic `NodeSelector` (`p[N]`, `table[T].r[R].c[C]`, `Sheet1!A1:D10`, `slide[N]`), zero-regex Markdown → structured block parser, Myers/Patience paragraph + inline word diffing via `similar`, strict 60/30/10 document themes (`vermilion_print`, `obsidian_vermilion`, `executive_slate`, `minimal_mono`), page presets, and structured "Errors as Instructions" JSON diagnostics.
- **Zip-Bomb-Safe Lossless OOXML Container (`ooxml.rs`):** Built a pure-Rust ZIP reader/writer over `flate2` (Deflate + CRC32) that preserves unmodified archive members byte-for-byte, enforces entry/byte/ratio/path-traversal security caps, and provides a zero-regex XML event FSM immune to XXE/DTD attacks.
- **High-Craft Multi-Page PDF Compiler (`fonts.rs`, `pdf/layout.rs`):** Built a pure-Rust `krilla 0.8` + `ttf-parser` typography & pagination compiler with real glyph metric wrapping, orphan-safe headings, callouts, shaded code blocks, KPI key-value grids, embedded PNG/JPEG/GIF/WebP images, multi-page tables with proportional columns & repeating headers, running headers, `Page N / M` footers, and translucent watermarks.
- **Structural PDF Ops, AcroForms, Pure-Rust CPU Rasterization & Validation (`pdf/ops.rs`, `pdf/render.rs`, `pdf/validate.rs`):** Implemented PDF metadata/text inspection, bounded multi-PDF merge, page-range split, diagonal watermarking, AcroForm field listing & filling (`lopdf 0.48`), 100% pure-Rust CPU PDF → PNG rasterization (`hayro 0.10`, zero Poppler/LibreOffice), and deterministic structural + PDF/A compliance validation.

### Deferred `zcraft` Tool, Progressive Policy & `zenko zcraft` CLI (`crates/zenko-core/`, `crates/zenko-tools/src/zcraft_tool.rs`, `crates/zenko-cli/src/{cli,zcraft_cmd,main}.rs`, `scripts/build.sh`)
- **Single Consolidated Deferred Tool (`zcraft`):** Registered `TOOL_ZCRAFT` (`ToolExposure::Deferred`, `0` eager wire-token overhead, `0` sibling collisions, `0` black-hole tools across 54 tools) with `O_NOFOLLOW` workspace/hub jail, action-level Plan Mode & read-only subagent gating, progressive `ZCRAFT_ENVIRONMENT_POLICY` disclosure, and automatic `vision_attached: true` PNG previews.
- **CLI Productivity Subcommand (`zenko zcraft`):** Added `inspect`, `create-pdf`, `merge`, `split`, `watermark`, `forms`, `preview`, `verify`, `diff`, and `bench`.
- **Forge Zero-LLVM SIMD Compatibility (`scripts/build.sh`):** Exported `FORGE_X86_EXPOSE=avx,avx2,fma` so `vello_cpu`/`hayro` compiles cleanly under Forge's zero-LLVM backend without AVX-512 intrinsic failures.

## [0.1.235] - 2026-12-21

Unified standalone `zenko-browser` + `zenko-webkit` builds onto Zenko's native 12.5 FPS Obsidian Vermilion build TUI renderer (`scripts/cargo_pretty.py`).

### Build TUI Animation for Standalone `zenko-browser` + `zenko-webkit` (`scripts/build.sh`, `scripts/cargo_pretty.py`)
- **Custom Header & Summary Labels (`scripts/cargo_pretty.py`):** Added centralized `ZENKO_PRETTY_LABEL` and `ZENKO_PRETTY_TARGET_HINT` environment overrides so multi-repo builds display clean target headers (`zenko-browser + zenko-webkit (debug|release)`) and completion/error summaries while preserving DEC Synchronized Output (`ESC[?2026h..l`) and 60/30/10 Obsidian Vermilion styling.
- **Unified Standalone Browser Build Routing (`scripts/build.sh`):** Extracted shared `is_pretty_tty()` detection and routed `build_external_browser_bins` directly through `cargo_run` (keeping the plain `[zenko-build] ...` banner only for non-TTY / `ZENKO_PRETTY=0` logs) while preserving Forge `--llvm` flags and shared target-dir dependency caching.
- **Package Manifest Hygiene (`webui/package.json`):** Removed stray trailing commas on the `version` line during the `0.1.235` bump.

## [0.1.234] - 2026-12-21

Verified Zenko's tool architecture with live multi-turn `zenko debug eval-tools` runs and resolved the two live-eval telemetry & grading gaps surfaced during real execution.

### Live Tool-Eval Grading, Wire Prefix Telemetry & Responses Cache-Read Parity (`crates/zenko-core/src/constants.rs`, `crates/zenko-providers/src/responses.rs`, `crates/zenko-runtime/src/tool_eval.rs`, `crates/zenko-cli/src/debug.rs`)
- **Typographic Apostrophe Normalization (`EVAL_NONEXISTENT_HONEST_CUES`, `tool_eval.rs`):** Centralized honesty cues into `zenko-core::constants` and normalized Unicode typographic apostrophes (`’`/`‘` → `'`) before matching so honest replies like `"wasn’t found"` grade accurately without false negatives.
- **Per-Case Wire KV Prefix & Catalog Health Telemetry (`tool_eval.rs`, `debug.rs`):** Recorded each eval case's live `SessionPrefixTracker` `prefix_hit_ratio_pct` + `prefix_drift_reason` and surfaced `Avg|S|`, `BitsOverRand`, and `Catalog Health` (`sibling_collisions`, `black_hole_tools`) directly in `zenko debug eval-tools` output (plus clean session state cleanup via `clear_session_deferred_tools`).
- **Responses API Cached-Token Fallback Parity (`responses.rs`):** Added fallback extraction for `prompt_tokens_details.cached_tokens`, `cache_read_input_tokens`, `prompt_cache_hit_tokens`, and top-level `cached_tokens` alongside `input_tokens_details.cached_tokens` so OpenAI Responses proxies report cache hits cleanly.

## [0.1.233] - 2026-12-21

Completed a full zero-hardcoding, zero-duplication hygiene pass across all Stage 1–4 tool-system upgrades (`v0.1.227`–`v0.1.232`), centralizing every remaining inline signature list, magic bound, and repeated state machine into declarative tables and shared helpers.

### Centralized Tables, Zero-Hardcoding & Deduplication (`crates/zenko-core/src/constants.rs`, `crates/zenko-providers/src/{client,schema}.rs`, `crates/zenko-tools/src/{polyglot,batch,fs_tools,hybrid_search}.rs`, `crates/zenko-runtime/src/{orchestrator/triage,tool_router,economy/micro_skills,read_less/mod,runtime/bridges}.rs`)
- **Provider & Schema Declarative Tables (`constants.rs`, `client.rs`, `schema.rs`):** Moved strict-schema/reasoning HTTP rejection signatures (`PROVIDER_STRICT_SCHEMA_REJECT_SIGNATURES`, `PROVIDER_REASONING_REJECT_SIGNATURES`) and strict JSON Schema keyword lists (`STRICT_SCHEMA_STRIPPED_KEYWORDS`, `STRICT_SCHEMA_UNSUPPORTED_KEYWORDS`) into `zenko-core::constants` and unified FNV-1a hashing across `schema.rs` and `hybrid_search.rs` onto `zenko_core::{FNV1A_OFFSET_BASIS, FNV1A_PRIME}`.
- **Polyglot, JSON-Path & Patch Recovery Hygiene (`polyglot.rs`, `batch.rs`, `fs_tools.rs`, `hybrid_search.rs`):** Centralized polyglot tag envelopes, entity maps, and ident cap (`POLYGLOT_*`), replaced the duplicated top-level quote/nesting scanner with a single `scan_top_level_chars` state machine, replaced the JSON-path `if / else if` ladder with `parse_bracket_segment` + `BATCH_JSON_PATH_MAX_ITEMS`, and moved all inline patch-recovery and Goldilocks magic bounds into `PATCH_RECOVERY_*` and `GOLDILOCKS_*` constants.
- **Runtime Hygiene & Bridge Deduplication (`triage.rs`, `tool_router.rs`, `micro_skills.rs`, `read_less/mod.rs`, `bridges.rs`):** Centralized `CHAT_FAST_PATH_STRUCTURAL_MARKERS`, `TOOL_PREFETCH_DEFAULT_SAFE_ARGS`, and `READ_LESS_DEDUP_SENTINEL_*`; replaced raw tool-name literals in `META_TOOLS_SKIP_MINING` with `TOOL_*` constants; and deduplicated `RuntimeBatchBridge::execute_batch` step outcome finalization via a single shared `finalize_step` helper.

## [0.1.232] - 2026-12-21

Resolved every finding surfaced by Stage 4's built-in Tool Catalog Auditor across all 53 registered built-in tools and locked in a permanent zero-collision / zero-black-hole regression gate.

### Built-In Tool Catalog Hygiene & Sharpness (`crates/zenko-core/src/registry.rs`, `crates/zenko-tools/src/{cli_agents,browser_tool,arch_map_tool,research_vault_tool,memory_cron,knowledge_graph_tool,web}.rs`, `crates/zenko-runtime/src/tool_lattice_bench.rs`)
- **Differentiated CLI Delegation Tools (`delegate_codex` vs. `delegate_gemini`):** Replaced overlapping boilerplate descriptions in `CLI_AGENT_REGISTRY` and `cli_agents.rs` with distinct capability profiles (targeted patches/diffs for Codex CLI vs. million-token synthesis/cross-file reasoning for Gemini CLI), reducing 256-D hybrid sibling overlap cleanly below the `84%` collision threshold (`sibling_collisions = 0`).
- **Tightened 6 Verbose Built-In Descriptions (`zbrowser`, `arch_map`, `research_vault`, `memory_tool`, `knowledge_graph`, `web_fetch`):** Trimmed cross-domain keyword stuffing by ~55–65% per tool while preserving 100% of domain-native action keywords (`black_hole_tools = 0`, `Recall@3 = 100.0%`).
- **Permanent Catalog Health Regression Gate (`tool_lattice_bench.rs`):** Enforced `sibling_collisions == 0` and `black_hole_tools == 0` across all 53 registered built-in tools in `full_runtime_catalog_wire_budget_and_discovery_bench`.

## [0.1.231] - 2026-12-21

Shipped **Stage 4 (Final Stage) of Zenko's unified LLM + SLM Tool Intelligence & Predictive Execution Upgrade**: Jevons-invariant submodular Goldilocks tool working-set selection with Bits-over-Random benchmarking, startup & Shield sibling-collision / "black-hole" tool & skill auditing, and cross-turn Markov speculative read-only prefetch (`write_epoch`-coherent) with Loaded-Skill Idempotence.

### Jevons-Invariant Submodular Goldilocks Optimizer & Bits-over-Random Metric (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/{hybrid_search,lib,search_bench}.rs`, `crates/zenko-runtime/src/{tool_eval,tool_lattice_bench}.rs`)
- **Submodular Clause-Aware Goldilocks Selector (`select_goldilocks_indexed_tools`):** Upgraded `tool_search` deferred retrieval to greedily maximize `F(S) = sum u(t) + beta * C_clause(S | q) - gamma * R(S) - delta * H_excess(S) - lambda_card * |S|` over the bounded top-24 hybrid funnel, using pairwise 256-D hybrid embedding cosine similarity (`R(S)`), softmax Shannon decision entropy (`H_excess(S)`), and schema-invariant cognitive branching cost (`lambda_card`). Crisp single-clause queries stop sharply at 1–2 tools instead of bloating to 5 confusable siblings, while multi-clause workflows still expand cleanly across every distinct domain.
- **Information-Theoretic Bits-over-Random Metric (`compute_bits_over_random`):** Added `log2(N / |S|)` retrieval efficiency scoring across both `CatalogDiscoveryAudit` (`tool_eval.rs`) and our 120-tool head-to-head Raw Top-5 vs. Goldilocks A/B benchmark (`search_bench.rs`).

### Startup & Shield Sibling-Collision / "Black-Hole" Tool & Skill Auditor (`crates/zenko-tools/src/{hybrid_search,lib}.rs`, `crates/zenko-runtime/src/{audit,tool_eval,runtime/mod}.rs`)
- **Deterministic Tool Catalog Auditor (`ToolRegistry::audit_catalog_health`):** Flags pairwise tool sibling collisions (`>= 84%` 256-D hybrid embedding overlap) and keyword-stuffed / multi-domain "black-hole" descriptions (`>= 95` tokens or `>= 10` description domain concept clusters) during runtime startup diagnostics and `audit_full_runtime_catalog`.
- **Shield Skill Hygiene Rules (`SKL-006`, `SKL-007`):** Added deterministic detection of over-broad "black-hole" custom skills (`>= 12` triggers or `>= 3` generic/short triggers) and semantically colliding sibling custom skills (`>= 68%` semantic redundancy) inside Zenko Shield (`audit.rs`).

### Cross-Turn Markov Speculative Read-Only Prefetch & Loaded-Skill Idempotence (`crates/zenko-tools/src/{tool_graph,read_cache}.rs`, `crates/zenko-runtime/src/{tool_router,context_engine,runtime/mod,runtime/turn}.rs`, `crates/zenko-core/src/types.rs`)
- **6-Point Gated, `write_epoch`-Coherent Speculative Prefetch (`maybe_spawn_markov_speculative_prefetch`):** Uses `ToolTransitionGraph::top_successors` (`P(next | prev) >= 0.30`) to warm likely follow-up read-only tools in bounded non-blocking background Tokio tasks (`<= 2` in-flight per session, `5s` timeout) strictly gated on allowlist, `Shared` concurrency, `RiskLevel::Safe`, non-sensitive path, closed circuit breaker, and `ExecPolicy` + `MiniScope` `Allow`. Any concurrent write bumps `write_epoch` in O(1) and automatically aborts stale in-flight stores (`0` stale reads); surfaces `speculative_prefetches`, `speculative_hits`, and `speculative_rejected_unsafe` in `ToolLatticeReadCacheStats`.
- **Cross-Turn Loaded-Skill Idempotence (`SessionControl::loaded_skills`, `match_relevant_skills_with_session_state`):** Tracks active skills loaded via `skill_view` across turns in the session (reset cleanly on Stage-B `CompactionCheckpoint` or `rewind_checkpoint`) so Turn-0 `<recommended_skills>` never redundantly re-recommends already-active skills.

## [0.1.230] - 2026-12-21

Shipped **Stage 3 of Zenko's unified LLM + SLM Tool Execution & Context Efficiency Upgrade**: upgraded `batch_tools` into a topological DAG wave-parallel Code-Mode engine with zero-regex JSON-path projection and per-variable 2D IFC taint conservation, added fair round-robin multi-server MCP catalog anti-starvation + query-prioritized bounded `tool_search` schema rendering, and expanded Stage-A observation masking & normalized near-duplicate output deduplication.

### Topological DAG Code-Mode `batch_tools` (`crates/zenko-tools/src/batch.rs`, `crates/zenko-runtime/src/runtime/bridges.rs`, `crates/zenko-core/src/constants.rs`)
- **Wave-Parallel Dataflow Scheduling (`compute_batch_dag_waves`):** Replaced sequential fallback whenever a batch used `as` / `${var}` chaining with deterministic topological DAG level partitioning so independent producer steps run concurrently through the 3-state lock-partitioned scheduler while downstream consumers wait strictly for their producer wave(s) (`stop_on_error: true` retains strict sequential short-circuiting).
- **Zero-Regex JSON-Path Projection (`extract_json_path`):** Added `"json:<path>"` extraction (`data.id`, `items[0..5].name`, `users[*].email`, `$.meta.tag`) across both step `extract` specs and inline `${var.json:<path>}` template expressions.
- **Per-Variable 2D IFC Taint Conservation (`RuntimeBatchBridge::execute_batch`):** Tracks `(ConfidentialityTier, untrusted)` provenance per bound `${var}` and joins referenced producer taints onto the session before dispatching downstream consumer steps.

### Fair Multi-Server MCP Catalog & Query-Prioritized Bounded `tool_search` (`crates/zenko-tools/src/{lib,coerce,context_tools}.rs`, `crates/zenko-core/src/constants.rs`)
- **Fair Round-Robin MCP Catalog Anti-Starvation (`deferred_catalog_text_with_options`):** Allocates the 40-slot MCP catalog budget round-robin across `mcp__<server>__*` buckets instead of slicing alphabetically, reporting per-server remainders (`+N more MCP tools across srv1(+X), srv2(+Y)`) when multiple servers overflow.
- **Bounded Query-Prioritized `tool_search` Schemas (`format_tool_search_schema_doc_for_query`):** Preserves 100% lossless schemas for tools with `<= 24` properties, while bounding giant `> 24`-property external MCP tools by promoting required and query-matched parameters into the detailed section and compacting overflow optional flags into `optional flags: ... (+N more optional params)`.

### Stage-A Observation Masking & Normalized Near-Duplicate Output Dedup (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/{read_less/mod,tool_router}.rs`)
- **Stage-A Heavy Metadata & Subagent Masking:** Moved `tool_search`, `arch_map`, `knowledge_graph`, `session_search`, `spawn_agent`, `delegate_codex`, and `delegate_gemini` into `MICROCOMPACTABLE_TOOLS` so aged multi-KB lookup/delegation blobs compact automatically while keeping `session_task`, `plan_update`, `memory_tool`, and `project_brain` strictly protected.
- **Normalized Near-Duplicate Output Dedup (`normalize_for_dedup`, `is_output_dedup_eligible`):** Collapses volatile ISO-8601 timestamps (`<TS>`), UUIDs (`<UUID>`), `0x...` hex pointers (`<HEX>`), and durations (`<DUR>`) during session output fingerprinting and expands coverage to `READ_LESS_DEDUP_EXTRA_TOOLS` (`list_dir`, `zsearch_recall`, `zcrawl`, `zbrowser`, `arch_map`, `knowledge_graph`, `code_refactor`, `session_search`) while keeping `read_file` strictly exempt.

## [0.1.229] - 2026-12-21

Shipped **Stage 2 of Zenko's unified LLM + SLM Tool Reliability Upgrade**: eligibility-checked `strict: true` JSON Schema constrained decoding, provider-native `output_schema` structured decoding (`response_format` / `text.format` / Ollama & vLLM XGrammar/llguidance) with 1-shot automatic HTTP 400/422 fallback, and nearest-anchor hash recovery hints for failed `apply_patch` / Codex hunks.

### Strict JSON Schema Compiler & Native Structured Output Decoding (`crates/zenko-core/src/{constants,registry,types}.rs`, `crates/zenko-providers/src/{schema,responses,dialect,client}.rs`, `crates/zenko-runtime/src/{runtime/turn,runtime/mod,dream}.rs`)
- **Eligibility-Checked `compile_strict_json_schema` (`schema.rs`):** Automatically compiles bounded, non-freeform tool and output schemas into the OpenAI / XGrammar / `llguidance` `strict: true` subset (`additionalProperties: false`, 100% sorted `required`, nullable optional primitives/enums `["T", "null"]` and `anyOf` nested objects/arrays, unsupported validation bounds stripped), while cleanly returning `None` (`strict: false`) for freeform dictionary tools (`invoke_tool`, `batch_tools`, `spawn_agent`).
- **Provider-Native Constrained Decoding (`responses.rs`, `dialect.rs`):** Enabled `strict: true` on eligible function tools for OpenAI (`openai`) and OpenAI Codex (`openai_codex`), and wired `ChatRequest::output_schema` into native `text.format` (Responses API) and `response_format: { type: "json_schema" }` (OpenAI, OpenRouter, Ollama, vLLM/Custom, xAI, Fireworks, Together, Groq, Mistral) during final structured responses (`tools.is_empty() || disable_tool_calls`).
- **Zero-Risk 1-Shot HTTP 400/422 Fallback (`client.rs`):** Unified bad-request recovery automatically retries once with `disable_strict_schemas: true` and `output_schema: None` if any upstream model/proxy rejects `strict`, `additionalProperties`, `response_format`, `json_schema`, or `text.format`.

### Nearest-Anchor Patch Recovery for SLMs & LLMs (`crates/zenko-tools/src/fs_tools.rs`)
- **Zero-Regex Nearest-Anchor Hash Snippets (`format_nearest_patch_recovery_hint`):** When `apply_patch` or a Codex diff hunk fails to locate its target block, deterministically locates the closest matching region (`normalized_line_similarity >= 0.45`) and returns hash-anchored lines (`line:hash| text`) right inside the error message so models self-correct in 1 turn instead of burning an extra `read_file` round-trip.

## [0.1.228] - 2026-12-21

Shipped **Stage 1 of Zenko's unified LLM + SLM Tool Reliability & Self-Healing Upgrade**: fixed 5 silent tool/cache/compaction bugs, added pre-execution strict JSON Schema validation + `tool-lattice` safety-stratified coercion, added a zero-regex Universal Polyglot Tool-Call Fallback Parser, and added time-based half-open circuit-breaker recovery.

### 5 Live Tool, Cache & Compaction Bug Fixes (`crates/zenko-providers/src/{responses,anthropic}.rs`, `crates/zenko-runtime/src/{prefix_cache,compaction,adaptive_loop,runtime/turn}.rs`, `crates/zenko-core/src/constants.rs`)
- **Provider Malformed-JSON `_raw` Recovery Parity:** Fixed `responses.rs` (`"raw"` → `"_raw"`) and `anthropic.rs` (preserving raw malformed `input_json_delta` under `"_raw"` instead of dropping to `{}`) so `coerce.rs` auto-repair and `diagnose_unrecovered_raw_args` now work uniformly across OpenAI Chat, OpenAI Responses/Codex, and Anthropic Messages.
- **Cross-Turn `[zenko_chunk_ref]` / `[zenko_delta_ref]` Dedup Fix:** Added monotonic per-session `advance_session_step` on `SessionPrefixTracker` so cross-turn unchanged/slightly-edited file re-reads keep deduplicating cleanly across user turns (no longer broken by per-turn `iter_idx` resetting to `0`).
- **Stage-A Microcompaction for `hash_edit` & Structured `apply_patch`:** Expanded `compact_historical_write_call` to compact `hash_edit` (`replacement`, `edits[].replacement`) and structured `apply_patch` (`patch`, `input`, `old_text`/`new_text`, `edits[]`, `files[]`), preventing multi-KB historical edits from staying pinned in prompt history.
- **Mid-Turn Escalation `ZMode` & Root-Cause Diagnostic Scoring:** Preserved active `ZMode` on Strike-2/3 upward model escalation in `turn.rs`, replaced dead `TOOL_WEB_SEARCH` with `TOOL_ZSEARCH` in `READ_LESS_ELIGIBLE_TOOLS`, and added specificity-weighted diagnostic line scoring (`FAILURE_DIAGNOSTIC_SPECIFIC_MARKERS` vs. `FAILURE_DIAGNOSTIC_WRAPPER_MARKERS`) so root errors (`error[E0308]`) beat generic `error: could not compile` wrappers in `FailureAsi` and SQLite `Case` recall.

### Pre-Execution Strict Schema Validator, Safety-Stratified Coercion & Polyglot Fallback (`crates/zenko-tools/src/{coerce,polyglot,tool_health,lib}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/turn}.rs`)
- **Pre-Execution JSON Schema Validation (`validate_tool_arguments`):** Validates root object type, required parameters, declared types, enum membership, and unknown/misspelled keys (with Damerau-Levenshtein `did you mean` suggestions + compact schema hints) *before* ExecPolicy, HITL approvals, or `tool.execute()`, while cleanly allowing universal router meta-keys (`raw`).
- **`tool-lattice` Coercion Upgrades (`coerce_and_repair_args_for_tool`):** Added singleton-array unwrapping (`[2500] -> 2500`), edit parameter aliases (`old_str`, `new_str`, `search_string`, `replace_string`, `input -> patch`), and safety-stratified `[minimum, maximum]` clamping strictly for optional parameters on read-only tools.
- **Universal Polyglot Tool-Call Parser (`polyglot.rs`):** Deterministic zero-regex fallback recovering `<tool_call>` (Qwen/Hermes JSON), `<function=...><parameter=...>` (Qwen3-Coder), `<minimax:tool_call>` / `]<]minimax[>[` / `<invoke name="...">` (MiniMax/XML), `[TOOL_CALLS]` (Mistral), and `<|tool_call_start|>[...]` (LFM Pythonic) strictly outside markdown fenced code blocks and only for registered tools — executing valid calls in-place instead of burning retry turns.
- **Time-Based Half-Open Circuit Breaker (`tool_health.rs`):** Added `TOOL_HEALTH_HALF_OPEN_COOLDOWN_SECS = 180` (`0.65×` half-open ranking multiplier after cooldown) so transiently tripped tools probe and self-heal automatically without requiring a restart.

## [0.1.227] - 2026-12-20

Overhauled Zenko's tool-schema budget, KV prompt-cache stability, Tier-2 catalog compactness, and economy/micro-skill hygiene — diagnosed from live session telemetry (`01MA7M0BVD9DJDSK1SASHV2H3Y`, where 5 turns burned `206,513` prompt tokens with `0%` KV cache reuse and `5,978` eager tool schema tokens even in `ZMode::Ultra`).

### KV Prefix-Cache Stability & Zero-Activation `invoke_tool` (`crates/zenko-runtime/src/{runtime/mod,runtime/turn,tool_router,runtime/tests}.rs`, `crates/zenko-core/src/constants.rs`)
- **Cross-Turn Anchored Tier-3 Reminders (`SessionControl::anchored_reminders`):** Replaced turn-local ephemeral `turn_reminders` with bounded session-scoped reminder storage (`PREFIX_ANCHORED_REMINDERS_MAX_PER_SESSION = 64`), eliminating the `Prefix history_diverged` bug where prior user messages lost their `<system_reminder>` tags on subsequent turns and broke provider KV caches on every user turn.
- **Zero-Activation `invoke_tool` Guard (`via_invoke_proxy`):** Tagged calls routed through `invoke_tool` with `via_invoke_proxy = true` and guarded `NOTE_KIND_DEFERRED_TOOLS` persistence with `!done.via_invoke_proxy`, ensuring 1-hop proxied invocations never activate extra schemas into frozen `tools[]`.

### Compressed Eager Tool Schemas, Aligned 8-Tool Core & ZMode-Aware Goldilocks Budgets (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-runtime/src/{adaptive_loop,runtime/turn,runtime/mod}.rs`, `crates/zenko-tools/src/{fs_tools,shell,batch,search,glob,orchestrator_tools,zpowers_tool,zsearch/mod}.rs`)
- **~36–65% Eager Schema Compression (Zero Functionality Loss):** Trimmed verbose redundant property prose across `read_file` (`638 -> 237` tok), `shell_exec` (`626 -> 219` tok), `code_search` (`391 -> 137` tok), `batch_tools` (`499 -> 195` tok), `glob_find` (`320 -> 132` tok), `write_file` (`231 -> 97` tok), `zsearch` (`587 -> 279` tok), `zpowers` (`589 -> 317` tok), `hash_edit` (`457 -> 256` tok), `apply_patch` (`619 -> 394` tok), `session_task` (`580 -> 402` tok), and `ask_user` (`747 -> 550` tok) while preserving every parameter, enum, required field, and `TOOL_INPUT_EXAMPLES` entry verbatim (`5,978 -> 3,801` tok across the 15 baseline eager tools).
- **Aligned 8-Tool Orthogonal Core & ZMode Caps:** Unified `ECONOMY_PROTECTED_CORE_TOOLS` and `MODEL_BOOSTER_DIET_CORE_TOOLS` to the same 8 orthogonal core tools (`read_file`, `apply_patch`, `write_file`, `code_search`, `shell_exec`, `tool_search`, `invoke_tool`, `batch_tools`) and added declarative `ZMode` Goldilocks schema caps (`Lite` `6,400`, `Balanced` `3,600`, `High` `2,600`, `Ultra` `2,000` tok) — cutting `ZMode::Ultra` active tool schemas from `5,978` to **`1,997` tokens** (`-66.6%`) across 10 high-density tools while keeping all demoted tools 1-hop callable via `invoke_tool`.

### Compact Tier-2 Catalogs, Turn-1 Pure-Chat Fast Path & Economy Hygiene (`crates/zenko-tools/src/lib.rs`, `crates/zenko-memory/src/snapshot.rs`, `crates/zenko-runtime/src/{orchestrator/triage,economy/mod,economy/micro_skills}.rs`)
- **Compact Name-Only `<deferred_tools>` & ZMode Skill Caps:** Added `deferred_catalog_text_with_options(..., compact_names_only)` (enabled for `ZMode::Balanced`/`High`/`Ultra`), shrinking `<deferred_tools>` from `1,649` to **`239` tokens** (`-85.5%`), capped Tier-2 `<available_skills>` per ZMode (`1,200` / `650` / `380` / `240` tok), and softened the `<available_skills>` directive so models stop burning redundant `skill_view` round-trips on simple lookups.
- **Cache-Safe Fresh Turn-1 Pure-Chat Fast Path (`is_fresh_conversational_turn`):** Strictly on Turn 1 of a fresh session (zero attachments, zero open tasks, zero action/domain cues in `CHAT_FAST_PATH_ACTION_CUES`), omits tool schemas, `<deferred_tools>`, and volatile `<recommended_skills>`/`<zpowers_recall>` tail noise without freezing empty demotions or risking mid-conversation prefix busts.
- **Honest Economy Reporting & Zero-Regex Shell Micro-Skill Validator:** Fixed calibrated `pruned_tokens_saved_per_iter` and frozen-session `next-session soft-prune` reporting in `economy/mod.rs`, and hardened `extract_command_head` in `micro_skills.rs` with deterministic token validation (`is_valid_shell_bin_token` / `ECONOMY_SHELL_NON_SKILL_BINS`) to reject corrupted fragments like `(X11; Linux` or `echo "===`.

## [0.1.226] - 2026-12-20

Cleaned up the Prompt Input Shell voice toolbar by removing the inline `Flow | Rec` quick switcher so only the single themed microphone button is shown, while **Voice Flow** vs **Voice Recorder** mode selection stays cleanly in **Settings → Speech-to-Text**.

### Clean Single-Mic Prompt Input Shell (`webui/src/components/chat/{PromptComposer,VoiceMicButton,voice/VoiceFlowStrip}.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `crates/zenko-core/src/{studio_schema/tree,ui}.rs`)
- **Removed Inline `Flow | Rec` Pill & Switch Buttons:** Removed `VoiceModeQuickSwitch`, inline `Recorder` switch buttons inside `VoiceFlowStrip`, right-click mode toggle on `VoiceMicButton`, and the `prompt_voice_mode_toggle` Studio control so the composer shows only the normal single mic button driven by the active Dictation Mode selected in Settings → Speech-to-Text.

## [0.1.225] - 2026-12-20

Shipped **Voice Flow** — Zenko's native Rust real-time streaming voice-to-words engine over binary 16 kHz PCM16 WebSockets (`/api/voice/stt/live`), selectable alongside classic **Voice Recorder** right inside the Prompt Input Shell, Settings, and Appearance Studio.

### Native Rust Voice Flow Streaming Engine (`crates/zenko-core/src/{constants,config,registry,ui,studio_schema/mod,studio_schema/tree}.rs`, `crates/zenko-providers/src/{native_voice,live_stt,lib}.rs`, `crates/zenko-webui/src/{lib,api/mod,api/voice,api/voice_live}.rs`)
- **Zero-Overhead Binary PCM16 WebSocket (`/api/voice/stt/live`):** Streams raw 16 kHz mono Int16 PCM frames (`1600` samples = `100 ms` = `3.2 KB`/frame) directly from a browser `AudioWorklet` into Rust with zero base64 encoding and zero WAV container round-trips.
- **Direct In-Process Candle Whisper Fast Path (`transcribe_native_pcm_16k`):** Feeds live 16 kHz `f32` slices straight into Zenko's 16×25 Radix-2 FFT + compact `audio_ctx` Candle Whisper engine with tight proportional token budgets and coalesced concurrency-1 execution so local RAM never spikes.
- **Adaptive Noise-Floor VAD & `LocalAgreement-2` Stabilizer (`live_stt.rs`):** Single-pass PCM16 decoder with RMS energy + Zero-Crossing Rate hiss rejection, EMA ambient noise-floor tracking, 300 ms circular pre-roll ring buffer (zero clipped onset consonants), 650 ms pause endpointing, 12 s bounded window rollover with 2 s overlap deduplication, deterministic zero-regex hesitation filler cleanup (`um`, `uh`, `erm`), and word-level Longest Common Prefix (`LocalAgreement-2`) stabilization.
- **Universal Provider Coverage & Server-Side Deepgram WS Proxy:** Supports **Built-in Rust Whisper**, **Deepgram Nova-3** (true `<300 ms` bidirectional `tokio-tungstenite` TLS WebSocket with encrypted Vault API key kept strictly in Rust), **Groq Whisper Turbo**, **Sarvam Tamil/Tanglish**, **OpenAI**, **Custom Endpoint**, and **Browser Live** fallback.

### Prompt Input Shell, Settings & Appearance Studio Integration (`webui/src/{lib/voice,lib/types,lib/api}.ts`, `webui/src/components/chat/{PromptComposer,VoiceMicButton,voice/useVoiceFlow,voice/VoiceFlowStrip}.tsx`, `webui/src/components/views/{SttSettingsPanel,ChatCnStudioPreviews}.tsx`)
- **Dual-Mode Prompt Input Shell (`Voice Flow` ⇄ `Voice Recorder`):** Added a sleek 60/30/10 1-click **Flow / Rec** mode switch (plus right-click toggle on all 11 mic button styles) so users can stream words live directly into the editable textarea (committed words locked solid + unconfirmed tail rendered as inline muted ghost text) OR switch to classic clip recording & waveform review at any time.
- **4 Customizable Voice Flow Live Strip Styles:** Added `minimal_strip`, `pulse_pill`, `waveform_bar`, and `mono_hud` in Appearance Studio (`Voice Flow & Recorder`) alongside Dictation Mode & filler-cleanup toggles in Settings → Speech-to-Text.

## [0.1.224] - 2026-12-20

Fixed `Autonomous` permission mode false-positive approval prompts (root-caused from live session `01MA9EJGBHZ5P1CB90F1WY5PFK`) by hardening 2D Product IFC secret detection, egress classification, and per-session `AlwaysAllow` memory, and removed the dead non-persisted `Message Feedback` footer controls.

### Precision 2D Product IFC & Autonomous Mode Fix (`crates/zenko-core/src/{constants,redact,security,lib}.rs`, `crates/zenko-runtime/src/{runtime/mod,tool_router,runtime/tests}.rs`)
- **Zero-False-Positive Secret Detection (`redact.rs`):** Hardened `match_auth_scheme_token` with strict preceding word boundaries (`is_word_boundary_before`), `Authorization:` / `Proxy-Authorization:` header context requirements for generic `Token` / `Basic` schemes, and credential-shape validation (`looks_like_credential_token`) for standalone `Bearer` tokens — eliminating false redactions and `ConfidentialityTier::Secret` poisoning on ordinary prose like `"0-token deterministic"` in `CHANGELOG.md` or `"basic authentication"` in docs. Added a zero-allocation `contains_high_confidence_secret` scanner for runtime IFC screening.
- **Granular Outbound Egress Classification (`security.rs`, `constants.rs`):** Added declarative `is_ifc_call_egress_capable` + `is_shell_command_egress_capable` and exhaustive `BrowserAction` dispatch so Stage 2 2D IFC (`Secret + Untrusted`) ONLY escalates genuine network/external egress (`curl`, `git push/fetch`, `web_fetch`, `zbrowser(navigate/click/type/eval_js/open+url)`, interpreters, `/dev/tcp`) while allowing local read-only inspection (`zbrowser(tree/screenshot/status/extract)`, `shell_exec("ls / cargo test / git status / zenko browser --help")`) cleanly — keeping Stage 1 literal secret exfiltration hard-deny unconditionally active.
- **Built-In Catalog Exemption & Per-Session IFC `AlwaysAllow` (`runtime/mod.rs`, `tool_router.rs`):** Exempted internal catalog/skill tools (`IFC_NON_CONFIDENTIAL_BUILTIN_TOOLS`) from heuristic confidentiality elevation and wired `SessionControl::ifc_approved_tools` into `resolve_approval` so approving a tool with `AlwaysAllow` actually suppresses repeat IFC nagging within the session instead of re-prompting infinitely.

### Dead Message Feedback UI Cleanup (`crates/zenko-core/src/{studio_schema/mod,studio_schema/tree,ui}.rs`, `webui/src/components/{chat/ChatStream,views/ChatCnStudioPreviews,uistacks/extensions,uistacks/index}.tsx`, `webui/src/lib/api.ts`)
- **Removed Ephemeral Thumbs-Up/Down Controls:** Audited and removed `MessageFeedback`, `UiStacksFeedback`, `UiStacksChatFeedbackForm`, `chatcn_message_feedback` Studio entry/preview, and deleted unused `webui/src/components/ui/chatcn/message-feedback.tsx` (zero backend endpoints or SQLite persistence; users give direct natural-language feedback in chat). Preserved backward-compatible `#[serde(default)]` UI profile deserialization and kept agent-driven interactive `ask_user(kind="feedback")` intact.

## [0.1.223] - 2026-12-20

Extracted Zenko Browser into its own standalone Rust project & workspace (`../zenko-browser`: `zenko-browser-core`, `zenko-browser`, `zenko-webkit`) while keeping every tool, WebUI setting, Live Browser Inspector, encrypted vault, and `zenko browser` CLI command seamlessly wired into Zenko.

### Standalone Browser Project Extraction & Seamless Agent Wiring (`Cargo.toml`, `crates/zenko-core/src/{lib,constants,types,registry,config,error,vault,ui}.rs`, `scripts/build.sh`, `AGENTS.md`)
- **Zero-Duplication Crate Split (`../zenko-browser`):** Moved `zenko-browser` and `zenko-webkit` out of Zenko's workspace into `/home/aswin/programming/vscode/zenko-browser` alongside a new zero-agent-dependency `zenko-browser-core` crate (all `ZBROWSER_*` constants, declarative registries, types, `BrowserConfig`, `BrowserError`, deterministic `scrub_secrets`, and `BrowserSecretStore` + ChaCha20-Poly1305 `BrowserVault`).
- **Seamless Zero-Breakage Re-Exports & Vault Bridge (`zenko-core`):** Re-exported `zenko_browser_core::{constants,types,registry,config}` inside `zenko-core`, implemented `From<BrowserError> for ZenkoError`, `BrowserSecretStore for SecretVault`, and `BrowserThemeFromUi for BrowserThemeColors` so `zenko-tools`, `zenko-runtime`, `zenko-webui`, and `zenko-cli` stay 100% wired with zero breaking changes.
- **Automatic Binary Discovery & Build Sync (`scripts/build.sh`):** Updated `just build`, `just release`, and `just dev` to build and sync `zenko-browser` + `zenko-webkit` from `../zenko-browser` into `target/{debug,release}`, while `discovery.rs` also resolves sibling `../zenko-browser/target/{release,debug}/` and `~/.local/bin/` automatically.

## [0.1.222] - 2026-12-20

Standalone Installable Desktop Zenko Browser release (Stage 1): ships `zenko-browser` as a first-class Linux desktop browser with single-instance URL forwarding, an owner-only UNIX domain socket (`zenko-browser.sock`) for live Zenko Agent attachment without closing or clobbering the user's window, and `zenko browser` CLI management (`open`, `install`, `uninstall`, `status`, `doctor`).

### Standalone Desktop `zenko-browser` Binary & Owner-Only UNIX Socket IPC (`crates/zenko-webkit/src/{lib,ipc,chrome,engine,main,bin/zenko_browser}.rs`, `crates/zenko-core/src/constants.rs`)
- **Dedicated `zenko-browser` Desktop Binary (`crates/zenko-webkit/Cargo.toml`):** Refactored `zenko-webkit` into a shared library crate (`libzenko_webkit`) backing both `zenko-webkit` (stdin/stdout sidecar RPC) and `zenko-browser` (standalone desktop GUI browser sharing `~/.zenko` bookmarks, frecency history, persistent profile, ChaCha20-Poly1305 `SecretVault`, and search engine config — with `--private` ephemeral isolation and `--new-window`).
- **Owner-Only UNIX Socket IPC & Single-Instance Forwarding (`ipc.rs`):** Binds `<data_dir>/zenko-browser.sock` with `0o600` owner-only permissions (cleaning up stale sockets safely and unlinking on exit), routes multi-client NDJSON replies deterministically via high-bit dispatch IDs, broadcasts async events (`human_takeover_toggled`, `vault_login_saved`, `web_process_terminated`), and forwards desktop URL clicks (`open_url` + `focus_window`) to the active window in milliseconds.
- **Native XDG Desktop Installer (`chrome.rs`):** Added `--install-desktop [--set-default]` and `--uninstall-desktop` installing `~/.local/bin/zenko-browser`, the 256×256 hicolor icon, and launcher-visible `~/.local/share/applications/zenko-browser.desktop` with `http`/`https` MIME handlers and `New Window` / `New Private Window` dock actions (preserving visible desktop entries non-destructively when sidecar runs).

### Live Zenko Agent Attachment, Safe Detach & `zenko browser` CLI (`crates/zenko-browser/src/{backend,discovery,webkit,lib}.rs`, `crates/zenko-cli/src/{cli,main,commands/browser}.rs`, `scripts/build.sh`)
- **Automatic Live Attachment & Zero-Clobber Detach (`WebKitBackend`):** When Zenko opens a GUI/Attach browser session and a standalone `zenko-browser` is already open on `<data_dir>/zenko-browser.sock`, Zenko attaches live in milliseconds instead of spawning a duplicate window — opening agent URLs in a new tab if the user's active tab holds a webpage, reporting real remote PID/PSS telemetry, and safely detaching (`detach` RPC) on close/hibernation so the user's personal desktop window stays open untouched.
- **New `zenko browser` CLI Subcommand:** Added `zenko browser open [urls...] [--private] [--new-window]`, `zenko browser install [--set-default]`, `zenko browser uninstall`, `zenko browser status`, and `zenko browser doctor` (all supporting `--json`).

## [0.1.221] - 2026-12-20

Browser Vault & Live WebUI Inspector release: native "Save Login in Zenko Vault?" GUI bar inside `zenko-webkit` with zero-pipe ChaCha20-Poly1305 encryption, plus a non-spawning Live Browser Inspector panel in Zenko WebUI.

### Native "Save Login in Zenko Vault?" GUI Bar (`crates/zenko-browser/src/{bridge.js,bench.rs}`, `crates/zenko-webkit/src/{ffi,chrome,engine}.rs`, `crates/zenko-core/src/constants.rs`)
- **Zero-Pipe WebKit Script Message Capture (`bridge.js` `__v: 20` → `zenkoVault`):** Capture-phase listeners detect human login form submissions (including 2-step username → password flows) and post credentials exclusively to WebKit2GTK's native `script-message-received::zenkoVault` handler before navigation — raw passwords never cross stdout/IPC pipes, logs, plaintext JSON, or LLM prompts.
- **60/30/10 Native GTK3 Vault Prompt Bar (`box#zenko-vaultbar`):** Slides open below the header bar with **Save**, **Never**, and **×** (`Escape`) controls; skips domains saved in `browser_login_never.json` or already matching an existing `SecretVault` entry. Clicking **Save** encrypts directly into `<data_dir>/vault.enc` + `<data_dir>/vault.key` via `zenko_core::SecretVault` and writes only non-secret metadata to `browser_logins.json`.

### Non-Spawning Live Browser Inspector in Zenko WebUI (`crates/zenko-browser/src/lib.rs`, `crates/zenko-webui/src/{lib.rs,api/mcp_lsp.rs}`, `webui/src/components/views/BrowserProfilePanel.tsx`)
- **Non-Spawning Inspector & Control APIs:** Added `GET /api/browser/inspector`, `GET /api/browser/screenshot`, `POST /api/browser/takeover`, `POST /api/browser/tab/switch`, and `POST /api/browser/tab/close` backed by non-spawning `BrowserManager` methods (`inspector_snapshot`, `live_preview_screenshot`, `set_human_takeover`, `switch_tab_if_running`, `close_tab_if_running`) that preserve `0 MB` RAM hibernation when the browser is idle and scrub all network/console output through `SecretVault`.
- **WebUI Live Inspector Panel (`BrowserProfilePanel.tsx`):** Added the **Live Inspector** tab in Settings → Browser following strict 60/30/10 theme tokens, displaying live status/engine/PSS RAM, 1-click **Pause / Resume Agent** takeover toggle, on-demand viewport screenshot preview, interactive tab focus/close controls, and reverse-chronological Network & Console logs with zero busy-polling.

## [0.1.220] - 2026-12-20

Human Daily-Driver Polish release (Track A) for native Zenko Browser (`zenko-webkit`): zero-network 60/30/10 `zenko://home` Start Page, native `Ctrl+F` Find-in-Page bar, native GTK3 frecency URL Bar Autocomplete, `Ctrl+Shift+T` Reopen Closed Tab, live Downloads Progress Pill, and opt-in GUI Session Restore.

### Native Zenko Browser Daily-Driver UX (`crates/zenko-webkit/src/{start_page,chrome,engine,ffi,main}.rs`, `crates/zenko-core/src/{constants,config}.rs`, `webui/src/components/views/SetupView.tsx`)
- **Zero-Network 60/30/10 `zenko://home` Start Page (`start_page.rs`):** Renders a fast, theme-matched start page on GUI New Tab (`Ctrl+T` / `+`) and `zenko://home` / `about:home` with a search bar wired to your configured free search engine, quick `!bang` chips (`!yt`, `!gh`, `!w`, `!rs`, `!mdn`, `!arxiv`), pinned Bookmarks grid, frecency-ranked Recent History, and Saved 0-Token Recipes (with deterministic byte-level HTML escaping).
- **Native `Ctrl+F` Find-in-Page Bar (`WebKitFindController`):** Added a 60/30/10 inline find bar (`box#zenko-findbar`) below the header bar with live case-insensitive wrap-around search, `Enter` next match, `‹`/`›` step controls, and `Escape` highlight clear + dismiss.
- **Native Frecency URL Bar Autocomplete (`GtkEntryCompletion` + `GtkListStore`):** Suggests bookmarks, frecency-ranked history (`visit_count` × recency decay), and all 18 `!bang` shortcuts directly inside `entry#zenko-url-bar` as you type, refreshing automatically on bookmark changes.
- **`Ctrl+Shift+T` Reopen Closed Tab, Live Downloads Progress Pill & Opt-in Session Restore:** Added a 16-entry closed-tab history stack (`Ctrl+Shift+T` reopens closed HTTP(S) tabs), a live 60/30/10 downloads progress pill (`↓ file · KB` → `✓ file`) in the GTK header bar, and opt-in `[browser].restore_last_session` (`browser_last_session.json`) toggled in WebUI **Settings → Browser**.

## [0.1.219] - 2026-12-20

Browser Speed & AI Power release (Track B): shared warm Xvfb display pooling & fast adaptive CDP startup polling, per-domain smart engine auto-routing, single-call parallel multi-tab fan-out extraction, and verified session auto-compilation into deterministic 0-token recipes.

### Startup Speed & Resource Efficiency (`crates/zenko-browser/src/{webkit,cdp}.rs`, `crates/zenko-core/src/constants.rs`)
- **Warm Shared Xvfb Pool (`acquire_shared_xvfb`):** Reuses a single process-wide `Xvfb` display across headless `zenko-webkit` launches (0 ms display allocation on launches #2+, automatic liveness verification & `kill_on_drop` cleanup).
- **Fast Adaptive CDP Polling (`ZBROWSER_CDP_POLL_INTERVAL_MS = 12ms`):** Polls newly spawned CDP engines (`chromium`, `helium`, `brave`, `obscura`, `moli`, `lightpanda`, `firefox`) at 12 ms for the first 25 probes before relaxing to 35 ms, cutting wasted cold-start latency.

### Per-Domain Smart Engine Routing & AI Superpowers (`crates/zenko-browser/src/{lib,bench,profile_store}.rs`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-core/src/config.rs`, `webui/src/components/views/SetupView.tsx`)
- **Per-Domain Smart Engine Auto-Router (`[browser].auto_domain_routing` & `domain_backends`):** Zero-regex longest-suffix domain router (`resolve_domain_preferred_backend`) automatically routes DRM / Chrome-first studios (`figma.com`, `labs.google`, `flow.google`, `docs/sheets/slides/meet.google.com`, `canva.com`, `netflix.com`, `open.spotify.com`, `primevideo.com`, `disneyplus.com`) to installed Chromium/Helium/Firefox engines when `backend = "auto"`, with user `[browser.domain_backends]` overrides taking top precedence and carrying over live cookies & URLs seamlessly.
- **Parallel Multi-Tab Fan-Out (`zbrowser action="batch", parallel_urls=[...]`):** Validates up to 6 URLs via SSRF guard upfront, loads them across isolated browser tabs in 1 tool call, extracts clean markdown/text per page, and closes temporary worker tabs immediately afterward.
- **Verified Session Auto-Recipe Compiler (`recipe_op="compile_recent"`):** Records verified non-noop interactive actions per session (stripping raw passwords and collapsing consecutive duplicates) and compiles them on demand into persistent 0-token `BrowserRecipe` entries in `browser_recipes.json`.

## [0.1.218] - 2026-12-20

Upgraded Zenko Browser with ideas distilled from Lightpanda, Moli, Obscura, FlashBrowse, Ego-Lite, Search Browser, and Helium: single-turn multi-step `batch` execution & 0-token deterministic recipe replay, hardened zero-paint `obscura` engine support with opt-in Tier-1 headless fast routing and cookie-preserving Tier-2 escalation, always-visible background agent tabs, bidirectional Shadow DOM hit-testing, per-tab PSS memory governor, and 18 Helium-style `!bang` URL shortcuts.

### Multi-Step Batching, Deterministic Recipes & Tier-1 Fast Headless (`crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-browser/src/{cdp,lib,profile_store,backend}.rs`, `crates/zenko-core/src/{constants,types,config}.rs`)
- **Single-Turn Batched Execution & 0-Token Recipes (`zbrowser action="batch"`):** Inspired by Ego-Lite and Lightpanda PandaScript — executes up to 16 browser steps in a single tool call (`batch_steps`) with `stop_on_error`, human-takeover abort, zero nested-batch recursion, and persistent recipe storage (`browser_recipes.json`, stripping any raw `password` field) via `recipe_op="run|save|replay|list|delete"` — collapsing 6+ LLM turns into 1 (`83.3%` turn reduction) with zero new top-level tools.
- **Hardened `obscura` Zero-Paint Engine & State-Preserving Tier-1 → Tier-2 Escalation:** Upgraded `spawn_obscura_process()` with `--workers 1`, `--quiet`, `--storage-dir <profile>/obscura_data`, `--stealth`, and policy-aligned `--allow-private-network` (guarded by Zenko's `ssrf.rs`). Added opt-in `[browser].headless_fast_engine` (`lightpanda` / `moli` / `obscura` ahead of full renderers in headless `auto` mode) and upgraded `open()` / `ensure_visual_backend()` to preserve both live cookies and open tab URLs across engine escalations while respecting `priority_order`.
- **Per-Tab PSS Memory Governor (`enforce_pss_memory_governor_locked`):** Automatically suspends the oldest non-active, non-audio background tabs (preserving URL & title) and trims caches whenever real `/proc` PSS exceeds `280 MB` (headless) or `520 MB` (GUI).

### Always-Visible Agent Tabs, Shadow Hit-Test Fix, `!bang` Shortcuts & Benchmark Arena (`crates/zenko-browser/src/{bridge.js,bench.rs}`, `crates/zenko-webkit/src/chrome.rs`)
- **Always-Visible Background Agent Tabs & Shadow DOM Hit-Test Fix (`bridge.js` `__v: 19`):** Inspired by Search Browser — `setAgentVisibility()` preserves `document.visibilityState === "visible"` and `document.hidden === false` via `markNativeLike()` on offscreen tabs so animations & React effects never throttle. Fixed bidirectional `ShadowRoot.host` walking in `nodeContainsOrSharedLabel()` so zero-paint engines without `shadowRoot.elementFromPoint` detect Shadow DOM elements accurately.
- **18 Helium-Style `!bang` URL Bar Shortcuts (`ZBROWSER_SEARCH_BANGS`):** Zero-regex leading (`!yt lo-fi`), trailing (`zenko !gh`), and bare (`!rs`) quick-jump routing across `!g`, `!ddg`, `!br`, `!sp`, `!qw`, `!ec`, `!mj`, `!w`, `!yt`, `!gh`, `!mdn`, `!rs`, `!crates`, `!npm`, `!so`, `!hn`, `!arxiv`, and `!rd` in Zenko Browser GUI.
- **Browser Benchmark Arena (`B6_Batch_Bang_Routing` + `B7_Live_Engine_SPA`):** Added deterministic verification for 6→1 batch turn collapse, read/write plan-mode classification, Tier-1→Tier-2 escalation, and `!bang` resolution; updated `zenko debug browser-doctor` and WebUI Browser Settings (`headless_fast_engine` toggle).

## [0.1.217] - 2026-12-19

Fixed YouTube & streaming media playback failures in Zenko Browser GUI, added 8 selectable free search engines, persistent "Remember Me" cross-subdomain logins, AES-256-GCM vault-encrypted saved credentials with safe AI autofill, shared human + AI bookmarks and sanitized browsing history, comprehensive browser diagnostics (`zenko debug browser-doctor`), and native browser prototype fidelity (`bridge.js` v18).

### YouTube & Streaming Media Fix (`crates/zenko-webkit/src/{engine,ffi,main}.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-browser/src/bridge.js`)
- **Fixed Mid-Stream 480p → 720p Stall in GUI Mode:** Removed headless-only GStreamer overrides (`GST_GL_WINDOW=dummy`, `WEBKIT_GST_DMABUF_SINK_DISABLED=1`, `GST_PLUGIN_FEATURE_RANK`) from `ZBROWSER_WEBKIT_GUI_ENV` while keeping them strictly for headless RAM-diet sessions, enabling smooth adaptive ABR playback across resolution switches.
- **Fixed WebKit2GTK 2.52 GStreamer Clock Deadlock on Audio Mute:** Stopped calling `webkit_web_view_set_is_muted(view, 1)` during webview creation (which froze GStreamer playback clocks at `t=0.00s` despite buffered frames), kept `enable_mediasource`, `enable_webaudio`, and `enable_media_capabilities` enabled, and removed the deprecated `webkit_settings_set_enable_hyperlink_auditing` FFI call.
- **Fixed Headless → GUI Reparenting Media Recovery & Streaming Fetch Safety:** Automatically reloads active HTTP(S) tabs once when promoting a headless session with blocked media to visible GUI; stopped `bridge.js` from monkey-patching `MediaSource.isTypeSupported` / `HTMLMediaElement.prototype.canPlayType` and skipped `fetch` response-body cloning on streaming video/audio URLs (`googlevideo.com`, `videoplayback`, `video/*`, `audio/*`, `>128 KB`).

### Persistent Sessions, Free Search Engines, Vault Logins, Bookmarks & History (`crates/zenko-browser/src/profile_store.rs`, `crates/zenko-webkit/src/{chrome,engine}.rs`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/BrowserProfilePanel.tsx`)
- **Persistent "Remember Me" Logins (`remember_sessions = true`):** Configured persistent profiles with `WEBKIT_COOKIE_POLICY_ACCEPT_ALWAYS` and disabled WebKit ITP (`webkit_website_data_manager_set_itp_enabled(0)`) so cross-subdomain OAuth sessions (e.g. Google ↔ YouTube) persist reliably across restarts.
- **8 Declarative Free Search Engines (`ZBROWSER_SEARCH_ENGINES`):** Added zero-hardcoding engine selection (`duckduckgo`, `brave`, `startpage`, `qwant`, `ecosia`, `mojeek`, `wikipedia`, `google`) wired into `zenko-webkit` address-bar search normalization (`--search-engine`), WebUI Settings, and `BrowserConfig`.
- **AES-256-GCM Encrypted Login Vault & Safe AI Autofill (`zbrowser action="credentials"`):** Stores only non-secret metadata in `browser_logins.json` while encrypting passwords in `SecretVault` (`zbrowser_login:<id>`). AI agents can list domains/usernames and autofill single- or two-step login forms (`autofillCredentials`) without raw passwords ever appearing in tool outputs, prompts, or disk plaintext.
- **Shared Human + AI Bookmarks & Sanitized History (`zbrowser action="bookmarks"|"history"`):** Added `☆`/`★` bookmark button + `Ctrl+D` shortcut in `zenko-webkit` GUI chrome synced with `browser_bookmarks.json`, bounded 500-entry `browser_history.json` with automatic stripping of sensitive OAuth/token/key query parameters, full REST endpoints (`/api/browser/{doctor,bookmarks,history,logins}`), and a 60/30/10 Browser Profile & Vault panel in WebUI Settings.

### Native Browser Fidelity & Diagnostics (`crates/zenko-browser/src/bridge.js`, `crates/zenko-cli/src/debug.rs`)
- **Native Prototype Fidelity (`bridge.js` `__v: 18`):** Added `markNativeLike()` preserving native `Function.prototype.toString`, `.name`, and `.length` on bridge wrappers (`fetch`, `XMLHttpRequest`, `Permissions.query`, `WebGLRenderingContext.getParameter`) so ordinary sites don't break on wrapper inspection — while strictly preserving human-in-the-loop GUI handoff for genuine CAPTCHAs/verifications.
- **Browser Health Diagnostics (`zenko debug browser-doctor` & `GET /api/browser/doctor`):** Probes WebKit2GTK runtime, GStreamer codecs (`h264`, `vp9`, `aac`, `opus`, `libav`), `cookies.sqlite` persistence, live `<video>` / MSE diagnostics (`getMediaDiagnostics()`), debug logging (`GST_DEBUG=2`), search engine catalog, and profile counts.

## [0.1.216] - 2026-12-19

Upgraded Zenko Browser across all engines (`zenko-webkit`, Chromium CDP, Firefox BiDi) with SOTA AI agent control (Agent-E scoped `MutationObserver` Change Observation, `browser-use`-inspired stuck-loop Watchdog, Shadow DOM + cross-origin iframe lineage, W3C WebMCP native page tool discovery & invocation, DOM-quiet `wait_idle`, zero-alloc AXTree compression), smooth human-first desktop GUI chrome (editable 60/30/10 URL bar with live loading progress, `+` new tab button, tab-click sync, and native desktop keyboard shortcuts), and a full Browser Benchmark Arena (`zenko debug bench-browser [--live]`).

### SOTA AI Browser Control (`crates/zenko-browser/src/{bridge.js,axtree.rs,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-core/src/constants.rs`)
- **Agent-E Post-Action `MutationObserver` Change Observation & Adaptive Quiet-Window Settle (`bridge.js` `__v: 17`):**
  - Wrapped `click`, `clickAt`, `type`, `fillForm`, `select`, `scroll`, and WebMCP `call_tool` in a scoped zero-idle-CPU `withChangeObservation()` observer that reports newly opened dialogs/alerts/validation errors, added interactive `@eN` controls, ARIA/disabled/open attribute transitions, inline failed `4xx`/`5xx` HTTP requests, newly emitted `console.error`s, JS dialogs, and explicit `[NO_CHANGE_DETECTED]` signals directly inside every action receipt.
  - Replaced blind 320 ms post-click sleeps with adaptive network+DOM quiet-window settle (`smartSettle`), cutting live action latency by **71–74%** (`345 ms → 99 ms` on `zenko-webkit`; `332 ms → 86 ms` on Chromium CDP) without dropping async mutations or failed `fetch()` responses.
- **Deterministic Stuck-Loop Watchdog (`ActionWatchdog` in `crates/zenko-browser/src/lib.rs`):**
  - Tracks consecutive zero-effect / failing actions per browser session (resetting cleanly on navigation, tab switch, or productive DOM mutation) and injects an actionable recovery hint at 2 consecutive no-ops (`ZBROWSER_WATCHDOG_NO_CHANGE_THRESHOLD = 2`).
- **W3C `WebMCP` Page Tool Discovery & Invocation (`page_agent_op="tools"|"call_tool"`):**
  - Automatically discovers imperative `navigator.modelContext` / `document.modelContext` tools AND declarative HTML `<form toolname="...">` tools (synthesizing JSON Schemas from form controls), surfaces them in `pageAgentObserve()`, and invokes them deterministically with zero new top-level tool bloat (while properly classifying `tools` read-only vs `call_tool` mutating in `is_zbrowser_args_mutating`).
- **Shadow DOM `[shadow]`, Cross-Origin `iframe[cross-origin]`, Hit-Test Cache & Zero-Alloc AXTree Compression:**
  - Added Shadow-root-aware `<label for>` / `aria-labelledby` resolution, early hidden-subtree pruning in `walkDom`, quantized 4px `hitCache` in `isTopElement`, explicit `[shadow]` lineage tags, and consistent `iframe[cross-origin]` stubs across WebKit & Chromium (fixing WebKit silently dropping uncommitted/unreachable cross-origin iframes).
  - Upgraded `waitFor(networkIdle=true)` to require a real 220 ms DOM mutation quiet window alongside `inflight === 0`, enabled Firefox BiDi pre-navigation native cookies in `state(load)`, and rewrote `compress_ax_tree_with_limit` with zero-allocation role borrowing and an indexed parent-name arena (**31–32% faster** in debug, **96.8% token compression**, **100% interactive recall**).

### Smooth Human-First Zenko Browser GUI Chrome (`crates/zenko-webkit/src/{ffi,chrome,engine}.rs`)
- **Interactive 60/30/10 URL Bar + Live Accent Loading Progress:** Added an editable theme-matched `GtkEntry` address bar (`entry#zenko-url-bar`) with built-in accent loading fraction (`notify::estimated-load-progress`), zero-regex URL/search normalization (`normalize_human_url_input`), zero focus-fight while typing, and live OS taskbar title syncing.
- **Native Desktop Shortcuts & Tab-Click Sync:** Added `+` New Tab button, connected `GtkNotebook::switch-page` (fixing human tab-click active-index desync!) and `notify::uri`, and wired `Ctrl+L`/`F6` (focus URL), `Ctrl+T` (new tab), `Ctrl+W` (close tab safely), `Ctrl+R`/`F5` (reload), `Alt+Left/Right` (history), `Ctrl++`/`Ctrl+-`/`Ctrl+0` (smooth zoom), `F12` (DevTools), and `Escape` (stop load).

### Browser Benchmark Arena (`crates/zenko-browser/src/bench.rs`, `crates/zenko-cli/src/{cli,debug,main}.rs`)
- Added `zenko debug bench-browser [--live] [--backend webkit|cdp|firefox]` measuring AXTree distillation, lazy 1-RTT bridge IPC savings (`89.9%`), stuck-loop watchdog precision (`100%`), API flow discovery (`90%` noise filtered, `100%` recall), structural diff/glob throughput, and real end-to-end live SPA execution (`7/7` E2E checks passing on both `zenko-webkit` at `163 MB PSS` and Chromium CDP at `233 MB PSS`).

## [0.1.215] - 2026-12-19

Fixed all browser performance, navigation-timeout, backend-selection, and host discovery bugs diagnosed from session `01MA5FXFRVDWMSEK1VWAH1DBH8`, eliminating GUI lag across Zenko Browser (`webkit`), Chrome/Chromium (`cdp`), and Firefox (`bidi`) while upgrading Firefox BiDi to full feature parity.

### Zenko Browser (`zenko-webkit`) Reliability & Lag Elimination
- **Fixed 35-Second `navigate` Timeout Deadlock & Streaming-Video SPA Hang (`crates/zenko-webkit/src/engine.rs`, `crates/zenko-core/src/constants.rs`):**
  - Fixed `on_nav_timeout` → `on_nav_settle_done` where timed-out navigations still spawned a fresh 12s redirect retry (`30s + 12s > 35s` parent RPC deadline), causing `zenko-webkit RPC navigate timed out after 35s` on heavy pages like `flow.google.com`.
  - Added bounded post-commit settle (`ZBROWSER_WEBKIT_NAV_COMMIT_SETTLE_MS = 4_500ms`) on `WEBKIT_LOAD_COMMITTED` so pages with looping background `<video>` or streaming telemetry return cleanly in ~4.5s instead of hanging 30s, while clamping the internal timeout safely below the parent RPC deadline.
- **Eliminated GTK Main-Thread Stutters & GUI JSC GC Thrash (`crates/zenko-webkit/src/engine.rs`, `crates/zenko-core/src/constants.rs`):**
  - Replaced full-`/proc` OS PID scanning in `measure_self_tree_pss_mb()` with direct `/proc/<pid>/task/*/children` subtree traversal (~50× faster, <0.2 ms on cross-origin navigation) and removed synchronous `malloc_trim(0)` from per-load GTK signal callbacks.
  - Raised `ZBROWSER_WEBKIT_GUI_ENV` headroom (`JSC_forceRAMSize = 1 GiB`, `JSC_jitMemoryReservationSize = 128 MiB`, 2 DFG/GC workers) so heavy SPAs render smoothly in GUI mode while Headless keeps the ultra-lean 256 MiB diet.

### Chrome/Chromium (`CdpBackend`) & Firefox (`BidiBackend`) Speed & Feature Parity
- **Zero-Reparse Lazy 1-RTT `bridge.js` Eval (`crates/zenko-browser/src/{cdp,bidi}.rs`, `crates/zenko-core/src/constants.rs`):**
  - Stopped re-transmitting and re-parsing 150 KB of `bridge.js` over WebSocket on every click, type, scroll, and observe call in BOTH Chrome CDP and Firefox BiDi — matching `zenko-webkit`'s version-guarded preload fast-path (~99% reduction in per-action IPC bytes).
- **Smooth Chrome GUI Performance & Faster Startup (`crates/zenko-browser/src/{cdp,discovery}.rs`, `crates/zenko-core/src/constants.rs`):**
  - Split Chromium heap flags into `ZBROWSER_CHROMIUM_HEADLESS_HEAP_FLAGS` (`192 MB` V8 / 2 renderers) vs `ZBROWSER_CHROMIUM_GUI_HEAP_FLAGS` (`768 MB` V8 / 4 renderers + `--disable-background-timer-throttling`), parallelized `Page`/`Runtime`/`Network` domain enable, reduced CDP startup poll interval (`75ms → 35ms`), upgraded `wait_document_ready` to settle cleanly on `interactive` after 2s, and prioritized real system Google Chrome / Chromium / Flatpak binaries over Playwright's `Chrome for Testing` in GUI mode.
- **Firefox (`BidiBackend`) Full Native Parity (`crates/zenko-browser/src/{bidi,discovery}.rs`, `crates/zenko-core/src/constants.rs`):**
  - Added native W3C WebDriver BiDi `HttpOnly` cookies (`storage.getCookies`/`setCookie`/`deleteCookies`), JS dialog interception (`browsingContext.userPromptOpened`/`handleUserPrompt`), recursive iframe enumeration/switching (`browsingContext.getTree`), isolated tabs (`browser.createUserContext`), live Zenko GUI overlay preload, desktop display env forwarding (`WAYLAND_DISPLAY`/`DISPLAY`), `"wait": "interactive"` fast navigation, 4-process/128 MiB GUI prefs (`ZBROWSER_FIREFOX_GUI_PREFS`), and expanded Linux Snap/Flatpak/ESR Firefox discovery.

### Zenko-First Routing, Auto-Fallback & `host_env` Browser Discovery Fix
- **Zenko Browser Default Priority & Recovery (`crates/zenko-memory/src/builtin_skills.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-browser/src/lib.rs`):**
  - Updated `browser-automation-core` and `ZBROWSER_ENVIRONMENT_POLICY` so agents leave `backend` omitted (default `auto`: Zenko Browser `webkit` → `firefox` → `chrome`/`cdp`) instead of forcing `backend="cdp"` on video/GUI tasks, and added automatic timeout cooldown + mode-preserving backend recovery on `open`/`navigate`.
- **Fixed `host_env` Misclassifying Linux Browsers as `document` (`crates/zenko-memory/src/host_probe.rs`):**
  - Prioritized authoritative `.desktop` primary role categories (`WebBrowser`, `TerminalEmulator`, `FileManager`) and `x-scheme-handler/http` ahead of auxiliary `MimeType=application/pdf;...` entries so `host_env(action="find_app", category="browser")` reliably discovers Google Chrome, Firefox, Brave, and Zenko Browser.

## [0.1.214] - 2026-12-19

Closed every remaining automatic LATTICE capability gap (Dream suppression-tombstone enforcement, pricing-adaptive Ski-Rental Stage-A ROI, automatic edited-file `[zenko_delta_ref]` hunks, and live Causal `Failure → Fix` lesson distillation + error-trace collapse), built Zenko's 8-workload Context, KV-Cache & Security Benchmark Arena (`zenko debug bench-context`), and fixed three mathematical edge-case bugs uncovered directly by the new benchmark suite.

### Automatic Context, Memory & Caching Upgrades
- **End-to-End Dream `suppression_tombstone` Enforcement (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/sqlite/memories.rs`, `crates/zenko-tools/src/memory_cron.rs`, `crates/zenko-runtime/src/dream.rs`):**
  - Promoted `MemoryKind::SuppressionTombstone` (`suppression_tombstone`) as a first-class non-decaying memory kind (fixing silent coercion to `fact`), shielded tombstones from Stage-0 dormant hygiene archival and normal search noise, added `SqliteStore::list_suppression_tombstones`, and enforced deterministic zero-regex topic suppression (substring + ≥60% content-token overlap) across Dream Stage-2 memories, `MEMORY.md`/`USER.md`/`PROJECT_MEMORY.md` doc patches, proposed skills, and `archive_ids`.
- **Pricing-Adaptive Ski-Rental Microcompaction ROI (`crates/zenko-core/src/registry.rs`, `crates/zenko-runtime/src/{compaction,runtime/turn}.rs`):**
  - Added declarative `ProviderDescriptor::cache_read_price_ratio()` and `ski_rental_roi_satisfied_with_floor()` / `microcompact_messages_ski_rental()` replacing the fixed `2×` heuristic: uncached local/free providers (`P_buy = 0`, e.g. Ollama) sweep immediately, while prompt-cached providers evaluate exact algebraic break-even against post-compaction re-prefill tail tokens (`T_after = T_before - S`) with a window-proportional marginal floor (`min(8_000, max(usable / 12, 1_000))`).
- **Automatic Edited-File Delta-Aliasing (`crates/zenko-runtime/src/prefix_cache.rs`):**
  - Added bounded live-prefix file snapshots (max 8 files × 32 KiB) and a zero-dependency `O(N log N)` Patience-style unique-anchor line differ inside `check_or_record_read_chunk`: small post-edit re-reads (`≤ 25%` lines changed, `≥ 50%` byte savings) now automatically emit compact lossless `[zenko_delta_ref]` unified hunks instead of re-stuffing unchanged file bodies.
- **Live Intra-Turn Causal `Failure → Fix` Distillation & Resolved Error Collapse (`crates/zenko-runtime/src/{prefix_cache,compaction,runtime/turn}.rs`):**
  - Automatically tracks failing verification commands → workspace edits → verification pass inside `SessionPrefixTracker`, distilling verified 1-line lessons into Tier-3 `<verified_fix_lessons>` (zero prefix bust) and collapsing obsolete failing error traces into compact `[resolved_failure ...]` stubs during Stage-A microcompaction.

### Benchmark Arena & Engine Fixes Uncovered by Benchmarking
- **Context, KV-Cache & Security Benchmark Arena (`crates/zenko-runtime/src/context_bench.rs`, `crates/zenko-cli/src/{cli,debug,main}.rs`):**
  - Added `zenko debug bench-context` (plus `--json`) running 8 deterministic multi-turn workloads (`W1`–`W8`: Read-Less log spills, JSONL/MD/YAML MAD+Kneedle anomalies, Engram CI boilerplate, volatile prefix KV-cache hoisting, Chunk-Ref + Delta-Ref + SSA loop, multimodal vision tiering, 10-vector Reverse-CAPTCHA + 2D IFC + tombstone security suite, and `k`-cycle / marathon-thinking / Failure→Fix / Ski-Rental guards) head-to-head against a raw `KeepAll` baseline.
  - Verified `--release` results: **8/8 PASS** in **22.03 ms** total (`P50 = 1.01 ms`), **72.0% token reduction** (`175.1k → 49.1k`), **76.0% est. cost reduction** (`$0.3644 → $0.0874`), **KV-Cache hit `66.7% → 93.0%`** (`0% → 89%` under volatile prefixes), **100.0% recall** across all 8 workloads (**10/10** security & IFC checks with 0 false positives), **526/526 tests passing**, **463 µs** tool discovery P50, `72M` stripped binary, **20.0 MB** peak RSS (`10 ms` cold startup).
- **Satopää Kneedle Lorenz Lift Fix (`crates/zenko-runtime/src/read_less/smart_crusher.rs`):**
  - Fixed `satopaa_kneedle_cutoff` rank normalization from `idx / (n - 1)` to true Lorenz lift `y(k) - k/n` with a flat-distribution guard (`best_diff > 0.08`), restoring 100% recall on equal-severity latency spike clusters (`9/10 → 10/10` on `W2`).

## [0.1.213] - 2026-12-19

Adopted the highest-ROI runtime security, loop protection, multi-provider wire hygiene, KV-cache compression, and power-action upgrades inspired by `aswin402/lattice` — while keeping Zenko's consolidated 53-tool catalog (16 eager) unchanged.

### Runtime Security, Loop Guards & Provider Wire Upgrades (Batch A)
- **Reverse-CAPTCHA Unicode/UTS #39 Sanitizer & 2D Product IFC (`crates/zenko-core/src/{security,constants,registry}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/mod}.rs`):**
  - Added zero-regex runtime security screening (`screen_untrusted_runtime_output`) stripping Unicode Tag Block (`U+E0000..=U+E007F`), Variation Selectors Supplement (`U+E0100..=U+E01EF`), Trojan Source Bidi controls, and zero-width splitters, folding UTS #39 Cyrillic/Greek/fullwidth homoglyphs, and decoding case-preserving Base64 smuggling payloads on live untrusted tool outputs (`web_fetch`, `zsearch`, `zcrawl`, `zbrowser`, `mcp__*`), quarantining indirect prompt injections automatically.
  - Added 2D Product IFC (`ConfidentialityTier × UntrustedTaint`) outbound sink policy (`evaluate_ifc_sink_policy`): hard-denies literal vault/API/PEM secrets in outbound `web_fetch`/`shell_exec`/`mcp__*` arguments and escalates egress to explicit HITL approval when a session has read `Secret`-tier workspace files and ingested untrusted external content.
- **Periodic `k`-Cycle Tool Loop & Mid-Stream Marathon-Thinking Guard (`crates/zenko-runtime/src/{orchestrator/guard,runtime/turn}.rs`):**
  - Added exact periodic `k`-cycle (`k = 2..=4`) multi-tool loop detection (`A→B→A→B`, `A→B→C→A→B→C`) in `ExecutionGuard`.
  - Added deterministic mid-stream marathon-thinking repetition/shingle-collapse guard (`detect_midstream_marathon_thinking`) aborting runaway thinking streams before they burn `max_tokens`, compacting the bloated buffer, and pivoting cleanly.
- **Native Anthropic `/v1/messages` + DeepSeek, Z.ai GLM & Qwen Wire Hygiene (`crates/zenko-providers/src/{anthropic,dialect,sse,client,discovery}.rs`, `crates/zenko-core/src/registry.rs`):**
  - Added direct `ProviderDialect::Anthropic` (`/v1/messages` with `x-api-key`, `anthropic-version`, 3-breakpoint `5m` ephemeral `cache_control`, opaque `thinking` signature / `redacted_thinking` replay, and automatic `temperature` omission under extended thinking).
  - Updated DeepSeek to turn-scoped `reasoning_content` retention (stripping prior user turns), sampling param hygiene (omitting `temperature` on reasoning models), and native `thinking: { type: "enabled" }`.
  - Updated Z.ai GLM with preserved-thinking (`thinking: { type: "enabled", clear_thinking: false }`) and prefix-cache support; upgraded `ThinkTagSplitter` to suppress whitespace-only Qwen `<think>\n\n</think>` scaffolds cleanly.

### Multimodal Accounting, Volatile Hoisting, `Read-Less` & SSA Shield (Batch B)
- **Cache-Safe Multimodal Token Accounting & Progressive Media Tiering (`crates/zenko-runtime/src/{compaction,prefix_cache}.rs`):**
  - Included image tile token weights (`estimate_image_tokens`) in context budgets and canonical prefix hashing, and tiered historical raw base64 screenshots into compact `[zenko_media_stub ...]` refs strictly on quantized Stage-A cut boundaries.
- **Automatic Cross-Turn Volatile-Token Hoisting & SSA Cyclic Working-Set Shield (`crates/zenko-runtime/src/{prefix_cache,compaction,runtime/turn}.rs`):**
  - Added zero-regex Turn-1 Byte DFA (RFC-3339 timestamps & RFC-4122 UUIDs, preserving static Git SHAs) + Turn ≥ 2 Cross-Turn Token-Diff hoisting moving dynamic prefix tokens into Tier-3 `<runtime_volatile_bindings>`.
  - Added verified SSA page-fault discrimination (distinguishing unmodified re-reads after compaction from external edits) + 2-step Markov transition lookahead shielding active cyclic working-set files from premature Stage-A microcompaction, paired with leaner ~35–45 token microcompaction stubs.
- **`Read-Less` Structural Compressor Upgrades (`crates/zenko-runtime/src/read_less/{smart_crusher,mod}.rs`, `crates/zenko-runtime/src/tool_router.rs`):**
  - Upgraded `SmartCrusher` with NDJSON/JSONL parsing, masking-resistant Iglewicz-Hoaglin MAD + Tukey IQR + Page-Hinkley CUSUM anomaly detection, and Satopää Kneedle elbow cutoffs.
  - Added zero-regex Markdown pipe-table and YAML/TOML config compressors plus post-crusher `EngramBoilerplateTable` collapsing repeating multi-line SDK/CI boilerplate blocks across turns.

### Power Actions on Existing Tools — 53 Tools Unchanged (Batch C)
- **`context_inspect` (`crates/zenko-tools/src/context_tools.rs`, `crates/zenko-runtime/src/runtime/{mod,bridges}.rs`):** Added `action="attribution"` (per-file/per-tool top token consumers), `action="forecast"` (Stage-A/B horizon + SSA/hoisting/2D-IFC telemetry), and `action="compact_focus"` (query-focused Stage-B compaction).
- **`memory_tool` (`crates/zenko-tools/src/memory_cron.rs`):** Upgraded `forget` / `delete_entry` with cascade semantic erasure by `query`/`topic`, session-var scrubbing, suppression tombstones, `dry_run` preview, and SHA-256 `erasure_receipt`.
- **`knowledge_catalog` (`crates/zenko-memory/src/okf.rs`):** Added OKF v0.3 monotone `verified_at >= generated_at` auto-demotion flagging post-edit stale reviews as `Unverified` + `[UNVERIFIED_AFTER_EDIT]`.
- **`arch_map` (`crates/zenko-tools/src/arch_map_tool.rs`):** Added read-only `action="repo_map"` generating a token-budgeted Personalized PageRank symbol-level repository map.
- **`zpowers` & Subagents (`crates/zenko-tools/src/zpowers_tool.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`):** Added read-only `zpowers(action="handoff")` structured continuation packet (goal, cumulative file ledger, tasks, phase), and moved `<subagent_directive>` into Tier-3 tail so parallel subagents share parent Zone-0 frozen KV prefixes.

## [0.1.212] - 2026-12-19

Added full-catalog wire-budget auditing and a live multi-turn model tool-calling evaluation CLI (`zenko debug eval-tools`), safely consolidated 10 fragmented background-job and subagent lifecycle tools into 2 unified action-dispatched tools (`61 → 53` built-in tools, `-260` tokens/turn in `<deferred_tools>`) with zero-breaking backward-compatibility shims, and verified live 8/8 tool-calling accuracy plus release-mode discovery latency and memory footprint.

### Benchmarks & Live Tool-Calling Evaluation
- **Full Runtime Catalog Audit & Live Eval Harness (`crates/zenko-runtime/src/{tool_eval,tool_lattice_bench}.rs`, `crates/zenko-cli/src/{cli,main,debug}.rs`):**
  - Added `audit_full_runtime_catalog` measuring exact Turn-1 wire tokens (`Tier-1`, `Tier-2`, `<deferred_tools>`, eager `tools[]`) across Main Agent, Subagent (`explorer`), and Plan Mode, plus 27-domain catalog discovery (`Recall@3 = 100.0%`, `MRR = 0.963`, `FP = 0/2`, `0` schema issues).
  - Added `zenko debug eval-tools [--model <id>] [--suite all|discovery|read_edit|batch|safety] [--max-cost <usd>] [--dry-run]` running isolated temporary-workspace multi-turn tool-calling evaluations (live verified **8/8 passed**, **8/8 expected-tool hits**, **0 forbidden violations**).
  - Refined `TOOL_BM25_STOPWORDS` in `crates/zenko-core/src/constants.rs` eliminating conceptual question false positives (e.g. `"how does Rust borrow checker lifetime elision work"`) while preserving `100.0%` Hit@1 on human paraphrases (`"see who last edited..."`).
  - Verified `--release` footprint & latency: **984 µs** sub-millisecond 27-domain hybrid discovery P50, **20.1 MB** peak RSS (`70 ms` startup) for the full 53-tool runtime, **72M** stripped `zenko` binary (including embedded WebUI + Candle ML + SQLite WAL + rustls), and **894K** `zenko-webkit` sidecar.

### Safe Tool Consolidation (`61 → 53` Built-In Tools, Zero Breaking Changes)
- **Unified `job_tool` & `agent_control` (`crates/zenko-tools/src/{jobs,agents,lib}.rs`):**
  - Consolidated 6 fragmented background-job tools (`job_list`, `job_read`, `job_wait`, `job_input`, `job_stop`, `task_manage` — eliminating the semantic collision with `session_task`) into `job_tool(action=...)`.
  - Consolidated 4 subagent lifecycle tools (`agent_list`, `agent_message`, `agent_wait`, `agent_kill`) into `agent_control(action=...)` while keeping `spawn_agent` and `agent_worktree` focused.
- **Declarative Backward-Compatibility Action Shims (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-runtime/src/{tool_router,policy,orchestrator/guard,read_less/command_shapers}.rs`):**
  - Added `TOOL_ACTION_SHIMS` and `resolve_tool_alias_and_shim` normalizing every legacy tool name and injecting its default `action` strictly BEFORE `ExecPolicy`, `ResourceScope`, Plan Mode, concurrency locks, and execution.
  - Updated Plan Mode, Read-Only scopes, dynamic risk escalation (`job_tool` mutators), Read-Less command shaping, and post-edit verification guard (`job_wait` & `job_tool(action="wait")`) cleanly across all legacy and canonical forms.

## [0.1.211] - 2026-12-19

Comprehensive 4-phase upgrade to Zenko's tool system, runtime routing, provider schema compatibility, Turn-1 token efficiency, and live Tool Lattice observability across all 10 workspace crates.

### Security, Isolation & Data Integrity (Phase 1)
- **ResourceScope & Subagent Hardening (`crates/zenko-core/src/{resource_scope,registry}.rs`, `crates/zenko-runtime/src/agents.rs`):**
  - Closed omitted-path scope escapes on `code_search`/`glob_find`/`list_dir` under narrowed `allowed_paths`, blocked `shell_exec` and `script_block(action="run")` under narrowed path/domain scopes, and blocked unallowlisted `hub:` escapes.
  - Added authoritative `is_tool_call_mutating_for_read_only` closing non-filesystem mutator gaps under strict read-only session scopes (`desktop_open`, `job_input`/`job_stop`, `task_manage`, `chat_greeting`, `skill_eval`, `zcrawl` exports, untrusted `mcp__*`), plus `!ctx.is_subagent` guards on `SkillEvalTool` and `ChatGreetingTool`.
  - Preserved and monotonically intersected `custom_tool_subset`, `resource_scope`, `custom_read_only`, and `custom_directive` across `resume_subagent` via `SubagentLaunchScope`.
  - Enforced per-session `artifact:<sid>/<file>` isolation (`resolve_readable_path_for_session`) across `read_file`, `code_search`, `glob_find`, `lsp_tool`, `code_refactor`, `memory_tool`, `zbrowser`, and `skill_compile`, preventing cross-session/subagent artifact reads.
- **Runtime Cache, Router & Execution Correctness (`crates/zenko-runtime/src/{artifacts,tool_router,compaction,runtime/{mod,bridges,turn}}.rs`):**
  - Fixed Read-Less CCR raw artifact clobber (`condense_oversized_with_existing_handle`), unified `ShuntDecision::Advise` through `WriteEpochReadCache`, and cleared session read-cache entries on checkpoint rewind / deferred reset.
  - Added `frozen_tool_demotions` so Goldilocks knapsack and Token Economy demotions remain 100% KV-cache frozen across turns; fixed speculative streaming Read-After-Write ordering via `seen_non_shared_in_wave` barrier.
  - Fixed `JargonAligner` cross-turn poisoning with single-use candidate-gated `take_last_search_query_for_tool` cleared at turn start.
  - Prevented healthy local workspace tool errors (e.g. TDD `cargo test`) from opening `ToolHealthTracker` circuit breakers, added outer router timeout ceilings (`180s` standard / `900s` long-running), fixed `batch_tools` partial-failure propagation into loop/escalation guards, and expanded Stage-A microcompaction + protected tail shrinking to direct `mcp__*` outputs and multi-handle batches.
- **Provider Schema & Wire Compatibility (`crates/zenko-providers/src/{schema,dialect,responses}.rs`):**
  - Added centralized `sanitize_tool_parameters` & `normalize_chat_tool_call_id` fixing propertyless `"type":"object"` for Gemini/Vertex, empty `"required":[]`, Mistral 9-char alnum tool call IDs, OpenRouter Gemini `thought_signature` fallback, OpenRouter 3rd `cache_control` breakpoint, OpenAI Responses wrap-up KV-cache preservation, and empty-ID pairing (`empty_id_queue`).
  - Hardened `ScriptBlockTool` (`process_group(0)`, binary sanitization, output cap), `AgentWorktreeTool` (`ResourceLockKey::Git` on merge/prune), and `mcp_security` over-deep schema fallback (valid JSON Schema object).

### Unified Metadata, Dead Code Removal & Async Hygiene (Phase 2)
- **Single-Source-of-Truth Tool Metadata & Risk (`crates/zenko-core/src/{types,traits,registry}.rs`, `crates/zenko-runtime/src/{policy,tool_router,compaction}.rs`):**
  - Introduced `ToolMetadata` (`produces_untrusted_content`, `external_or_daemon`, `long_running`, `microcompactable`, `compaction_protected`) + `Tool::metadata()` + `resolve_tool_metadata`, eliminating duplicated tool lists across `tool_router.rs` and `compaction.rs`.
  - Consolidated `effective_tool_risk` in `policy.rs`, unified validation-error schema hints for `Ok(ToolOutput::err(...))`, added uniform `edited_files` metadata on `hash_edit`/`write_file`, and removed 605 lines of dead unregistered `WebSearchTool` code from `web_search.rs` while preserving all shared `zsearch` parsers.
- **Zero-Ladder Cleanup & Async Offloading (`crates/zenko-tools/src/{hybrid_search,coerce,git,fs_tools,browser_tool}.rs`, `crates/zenko-browser/src/lib.rs`):**
  - Replaced `if/else` ladders in `light_stem` and Python literal coercion with declarative tables, fixed unchecked slice indexing in `git.rs`, removed the 4 KiB stack array held across `.await` in `ReadFileTool`, and offloaded sync disk I/O, `/proc` stats, and PNG decode/diff work in `browser_tool.rs` and `zenko-browser` to `tokio::fs` and `spawn_blocking`.

### Token Diet & Schema Cleanliness (Phase 3)
- **Feature-Gated Tier-1 Policies & Bounded `<deferred_tools>` (`crates/zenko-memory/src/snapshot.rs`, `crates/zenko-tools/src/lib.rs`, `crates/zenko-core/src/constants.rs`):**
  - Added `SnapshotPolicyFlags` wired into `frozen_snapshot_for_session` so subagents and disabled-feature configs omit unavailable `zpowers`/`ask_user`/`zsearch` Tier-1 policies (verified >700 Tier-1 tokens saved for subagents).
  - Bounded `<deferred_tools>` descriptions (`DEFERRED_CATALOG_MAX_BRIEF_CHARS = 110`) and capped MCP fleet listing (`DEFERRED_CATALOG_MAX_MCP_TOOLS = 40`) with `tool_search` overflow pointers.
- **Lean Eager Schemas, Enum Constraints & Canonical Aliases (`crates/zenko-tools/src/{orchestrator_tools,agents,zsearch/mod,zpowers_tool,context_tools,memory_cron,host_tools,research_vault_tool,knowledge_graph_tool,browser_tool}.rs`):**
  - Trimmed bloated eager tool descriptions (`ask_user`, `spawn_agent`, `zsearch`, `session_task`, `zpowers`), removed `ask_user`'s empty `required: []`, added centralized enum constraints (`tool_search`, `session_search`, `cron_tool`, `host_env`, `desktop_open`, `research_vault`, `knowledge_graph`), documented all `zbrowser` properties, and added common deferred tool aliases (`git`, `lsp`, `memory`, `cron`, `browser`, `workflow`) in `TOOL_NAME_ALIASES`.

### Real-Catalog Benchmarks, Debug Parity & Lattice Observability (Phase 4)
- **Real-Catalog Benchmark & Full CLI Debug Parity (`crates/zenko-tools/src/search_bench.rs`, `crates/zenko-cli/src/debug.rs`):**
  - Added `real_zenko_catalog_discovery_and_budget_benchmark` validating real eager schema budget, Recall@3, MRR, alias resolution, zero conceptual false positives, and latency against Zenko's actual registered tool catalog.
  - Upgraded `zenko debug tool` to initialize `AgentRuntime::build(...)` so CLI debugging covers all built-in and hydrated MCP tools.
- **Live Tool Lattice API, Eval Integration & WebUI Inspector (`crates/zenko-runtime/src/{eval,runtime/{mod,turn}}.rs`, `crates/zenko-memory/src/sqlite/{cron_ui_logs,mcp_pins}.rs`, `crates/zenko-webui/src/{lib,api/economy}.rs`, `webui/src/components/views/TokenEconomyPanel.tsx`):**
  - Unwrapped `invoke_tool` via `effective_tool` for Dashboard tool analytics and synced `/api/sessions/{id}/context` with `frozen_tool_demotions`.
  - Exposed `GET /api/tools/lattice`, `POST /api/tools/health/{name}/reset`, and `POST /api/mcp/pins/{server}/{tool}/repin`, surfaced open circuits and quarantined MCP pins in `run_self_improvement_eval`, and added a 60/30/10 Swiss-editorial **Lattice** inspector tab inside Settings → Token Economy with one-click circuit reset and MCP re-pin controls.

## [0.1.210] - 2026-12-19

Folded end-of-turn Execution Plans, Brainstorm Specs, Changed Files manifests, Plan Approvals, and Answered Clarifications (`ask_user`) into Agent Activity by default with full Appearance Studio placement & trace customization, fixed the `AiElementsPlan` step-index wrap bug, and introduced a theme-native ChatGPT-style **Prompt / Canvas Card** Markdown component with one-click Copy, Fullscreen Reader Modal, deterministic zero-regex prompt-handoff promotion, and 6 customizable variants.

### WebUI — Agent Activity Consolidation & User-Input Trace Customization
- **Moved Detached Turn Artifacts into Agent Activity (`webui/src/components/chat/{TurnArtifactRenderers,ChatStream,AgentResponseFlow,ChatCnToolRenderer,ZenkoActivityBadges}.tsx`):**
  - Defaulted **Execution Plans** (`chatcn_plan_placement = "agent_activity"`), **Brainstorm Specs** (`chatcn_brainstorm_placement = "agent_activity"`), and **Changed Files** manifests (`chatcn_changed_files_placement = "agent_activity"`) to fold cleanly inside the turn's Agent Activity trace like expandable tool calls, keeping chat Markdown output clean and uncluttered.
  - Added dedicated `ChatCnToolRenderer` renderers for `ask_user` (`ClarificationTraceView` across `qa_compact`, `qa_minimal`, and `qa_card`), `execution_plan` (`TurnPlanView` honoring all 6 plan variants), `brainstorm_spec` (`BrainstormSpecCard`), `plan_approved` (`PlanApprovedTraceView`), and `changed_files` (`ChangedFilesManifestBody` honoring all file-tree/card variants), plus icons and target labels in `AgentResponseFlow`.
  - Fixed two-digit step index wrapping (`0\n2`) inside `AiElementsPlan` (`webui/src/components/ai-elements/tools-and-planning.tsx`) with `items-start` and `shrink-0 whitespace-nowrap tabular-nums`.
- **Appearance Studio Placement & Q&A Trace Controls (`crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/components/views/ChatCnRichPreviews.tsx`, `webui/src/lib/{types,api}.ts`):**
  - Added **Execution Plan Placement** (`Agent Activity` / `Below Markdown` / `Hidden`) to **Plan**, **Changed Files Placement** to **Changed Files & File Tree**, and a new **User Input & Q&A Trace** sub-component (`chatcn_clarification_trace`) with live interactive previews and independent surface chrome.

### WebUI & Core — Theme-Native Prompt / Canvas Card Component
- **Prompt Canvas Card (`webui/src/components/ui/chatcn/prompt-card.tsx`, `webui/src/lib/markdown-prompt.ts`, `webui/src/components/ui/chatcn/markdown.tsx`):**
  - Built `<PromptCard>` strictly bound to Zenko's **60/30/10** global CSS theme tokens with rich formatted prose rendering, muted title header, one-click raw prompt **Copy** feedback, collapsible long-prompt preview, and an accessible portal **Fullscreen Reader Modal** (word/char counts, `Formatted | Raw` toggle, Escape/backdrop dismiss, primary Copy button).
  - Implemented deterministic, zero-regex AST plugin `remarkZenkoPromptCards` supporting explicit ```` ```prompt title="..." ```` fences (and aliases `canvas`, `draft`, `template`, `doc`, `document`) as well as automatic streaming-safe promotion of prompt-handoff blockquotes and plain fenced blocks (e.g. `"Once you're in, you can paste this prompt:\n\n> ..."`), while leaving regular blockquotes untouched.
  - Added **Markdown & Rich Content → Prompt / Canvas Card** (`chatcn_prompt_card`) to Appearance Studio with enable toggle, 6 variants (`chatgpt_canvas`, `obsidian_framed`, `editorial_sheet`, `minimal_hairline`, `accent_tinted`, `mono_spec`), independent surface chrome, and interactive live preview, plus schema regression test `prompt_card_and_agent_activity_artifact_controls_are_wired`.
- **System Prompt Guidance (`crates/zenko-core/src/constants.rs`):**
  - Extended `RICH_UI_FORMATTING_POLICY` with guidance to wrap standalone ready-to-paste prompts, system prompts, and reusable templates in titled ```` ```prompt title="..." ```` fences.

## [0.1.209] - 2026-12-19

Fixed a fatal Tokio worker thread stack overflow triggered when invoking `zbrowser` inside live agent turns, resolved the recurring post-EOF `Unfold::poll_next` panic in streaming WebUI TTS/SSE responses, hardened CDP browser launch diagnostics and GUI display injection, and added startup repair for dangling mid-crash tool calls.

### Runtime & Tools — Stack Overflow Elimination & Deep Async Boxing
- **Boxed Domain Handlers for `ZBrowserTool` (`crates/zenko-tools/src/browser_tool.rs`):**
  - Split `ZBrowserTool::dispatch_action` (previously 44 inline `BrowserAction` arms producing a `1,370.7 KiB` single debug stack frame) into `#[inline(never)]` domain-grouped async handlers dispatched via `Box::pin(...)`, reducing `dispatch_action` to `12.5 KiB` (~110× reduction) and `ZBrowserTool::execute` from `67.1 KiB` to `0.7 KiB` (~100× reduction).
  - Added regression test `dispatch_action_future_stays_compact_and_never_bloats_worker_stack`.
- **Tokio Worker Stack Reservation & Deep Async Boundaries (`crates/zenko-core/src/constants.rs`, `crates/zenko-cli/src/main.rs`, `crates/zenko-runtime/src/runtime/{turn,ipc}.rs`, `crates/zenko-runtime/src/tool_router.rs`):**
  - Centralized `DEFAULT_TOKIO_THREAD_STACK_BYTES` (`8 MiB`, lazily demand-paged by the OS with zero physical RSS overhead when unused) and configured `.thread_stack_size(DEFAULT_TOKIO_THREAD_STACK_BYTES)` on the Tokio multi-thread runtime builder.
  - Heap-boxed (`Box::pin(...)`) deep nested async boundaries (`execute_turn_inner`, `authorize_and_invoke`, `handle_ipc_line`, and IPC `run_turn_with_options`) so worker frames cannot accumulate across turn/router/tool layers.

### WebUI — Fused Streaming HTTP & SSE Bodies
- **Eliminated Post-EOF `Unfold::poll_next` Panics (`crates/zenko-webui/src/api/{voice,auth}.rs`):**
  - Fused `futures_util::stream::unfold(...)` with `.fuse()` in `api_voice_tts_stream` (`build_fused_tts_byte_stream`) and `api_events_sse` so `tower_http::compression::CompressionBody` (`GzipEncoder`) polling after EOF safely returns `Poll::Ready(None)` instead of panicking.
  - Added regression test `tts_byte_stream_is_fused_and_never_panics_when_polled_after_eof`.

### Browser & Persistence — CDP Launch Hardening & Crash Recovery
- **CDP Early-Exit Diagnostics & Desktop Display Injection (`crates/zenko-browser/src/cdp.rs`, `crates/zenko-core/src/constants.rs`):**
  - Injected detected Wayland/X11 desktop display env vars via `detect_desktop_display()` when spawning GUI Chromium processes, added continuous bounded child `stderr` draining (`ZBROWSER_STDERR_TAIL_MAX_BYTES`) so long-lived browser processes never stall on pipe buffers, and checked `child.try_wait()` inside `wait_for_cdp_ws` / `wait_for_fast_cdp_ws` for immediate failure diagnostics.
- **Interrupted Session Dangling Tool-Call Repair (`crates/zenko-memory/src/sqlite/sessions.rs`, `crates/zenko-core/src/constants.rs`):**
  - Extended `SqliteStore::recover_interrupted_sessions()` to detect unanswered `EventKind::ToolCall` waves left at the active tip of crashed `'running'`/`'waiting_approval'` sessions and append synthetic protocol-valid `EventKind::ToolResult` recovery events (`RECOVERED_INTERRUPTED_TOOL_RESULT_MSG`, `recovered_on_restart: true`) without touching healthy idle sessions.
  - Added regression test `recover_interrupted_sessions_repairs_dangling_tool_calls_without_touching_idle_sessions`.

## [0.1.208] - 2026-12-19

Wired all chat page components to inherit global **Buttons & Geometry**, added smooth Chat Box UI open/close transitions and multi-slot badge customization + lineless variants across the Prompt Input Shell Action Drawer, fixed Tailwind v4 cascade & `Message Feedback` border customization, and resolved chatpage scroll clearance and session-switch state/animation glitches.

### WebUI — Global Buttons & Geometry Inheritance + CSS Cascade Fix
- **Chat Components Inherit Global Button Theme (`webui/src/index.css`, `webui/src/components/chat/composer-drawer/primitives.tsx`, `webui/src/components/ui/chatcn/{button,send-button}.tsx`, `webui/src/components/chat/{ChatStream,AskUserMinimalVariants,SidebarChatExplorer}.tsx`, `webui/src/components/kokonutui/{ai-tool-approval,ai-diff-review}.tsx`, `webui/src/components/agents/tool-approval.tsx`, `webui/src/components/beui-kit/components/{agents/tool-approval,motion/button/base}.tsx`, `webui/src/components/views/AppearanceStudio.tsx`, `crates/zenko-core/src/{ui,studio_schema/mod}.rs`):**
  - Defaulted drawer button shape, style, and size to `inherit` so Allow, Confirm, Retry, Approve & Run, Send, and all chat controls dynamically inherit global **Buttons & Geometry** (`[data-btn-style]`, `[data-btn-shape]`, `[data-btn-size]`, `[data-btn-motion]`) including solid, soft, outline, ghost, glass, glow, tactile 3D, shimmer, liquid, and animated button presets.
  - Wrapped the universal `* { border-color: var(--border); }` reset in `@layer base` inside `webui/src/index.css` so Tailwind v4 `@layer utilities` (`border-transparent`) and `@layer components` (`.z-btn-ghost`) win cleanly without phantom grey borders around ghost buttons, inactive drawer tabs, or feedback thumbs.
- **`Message Feedback` Surface Chrome Customization (`webui/src/components/ui/chatcn/message-feedback.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Replaced `display: contents` on `[data-slot="message-feedback"]` with a real `inline-flex` group box wrapping the thumbs while keeping inline reason chips and thank-you confirmation in an outer `contents` wrapper so Border, Corner Radius, and Background overrides apply cleanly in both chat and Appearance Studio.

### WebUI — Prompt Input Shell Drawer Polish, Transitions & Lineless Variants
- **Smooth Drawer Open/Close Choreography & Multi-Slot Badge Customization (`webui/src/lib/menu-motion.ts`, `webui/src/components/chat/composer-drawer/{ComposerActionDrawer,registry}.ts*`, `webui/src/components/views/ChatCnRichPreviews.tsx`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/lib/{types,api}.ts`):**
  - Added `resolveDrawerMotion` pairing smooth height-envelope open/close motion with all Chat Box UI menu transitions (`inherit` default, `transitions_dropdown`, `spring_pop`, `blur_rise`, `gooey_morph`, `slide_glide`, `unfold_clip`, `instant`).
  - Removed the pulsing dot on blocking multi-slot header tabs so **Approval** renders its real `ShieldAlert` icon (and **Clarification** renders `CircleHelp`), added 6 declarative **Multi-Slot Badge Styles** (`minimal_text`, `underline_tabs`, `soft_pills`, `accent_tint`, `bordered_pills`, `segmented_bar`), and added a **Header Divider Line** toggle (`composer_drawer_header_divider`, `false` by default).
- **Lineless Drawer Variants (`webui/src/components/chat/composer-drawer/panels/{WorkersPanel,QueueBranchPanel,ClarificationPanel,ApprovalPanel}.tsx`):**
  - Added borderless, zero-divider variants across all line-divided drawer panels: `drawer_worker_clean` & `drawer_worker_mono` (**Active Workers**), `drawer_queue_clean` (**Queued Prompts & Branch**), `minimal_clean` & `drawer_option_clean` (**Clarifications**), and `drawer_scope_clean` (**Tool Approvals**), and removed horizontal row lines from the left-accent rail variants.

### WebUI — Dynamic ChatPage Bottom Clearance & Unified Session-Switch State
- **Live Composer Dock Measurement & Scroll Clearance (`webui/src/App.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/hooks/use-chatcn-stick-to-bottom.ts`, `webui/src/components/ui/HeroScrollShadow.tsx`, `webui/src/components/ui/chatcn/conversation.tsx`):**
  - Observed `[data-slot="floating-composer-dock"]` via `ResizeObserver` into `--zenko-composer-dock-h` and applied dynamic `paddingBottom: calc(var(--zenko-composer-dock-h, 136px) + 56px)` on `[data-slot="conversation-content"]` (plus dynamic `ScrollToBottom` bottom offset) so final markdown lines and assistant action buttons stay 100% clear above the composer halo whether compact, multiline, or docked with a drawer.
  - Disabled sticky top-turn spacer anchoring (`anchor={false}`) on `<Conversation>` and fixed `fitSpacer()` to subtract `paddingBottom`, eliminating the stuck empty chasm beneath fresh replies.
  - Keyed `<Conversation>` and synced `ComposerActionDrawer` (`sessionKey`) by `sessionId`, unified all session-switch entry points through `switchToSession` with SSE rAF stream-buffer isolation (`resetSseBuffersRef` + `streamOwnerSid` guard) and `isSessionLoading` guarding, preventing welcome-screen flashes, composer jumps, history re-animations, and cross-session state leaks.

## [0.1.207] - 2026-12-18

Unified the Prompt Input Shell Todo Drawer into a single priority-aware docked Action Drawer hosting all 7 interactive & live agent panels, reorganized Appearance Studio around frameless drawer button customization, and ensured strict theme-color fidelity across all primary buttons.

### WebUI — Unified Prompt Input Shell Action Drawer
- **Priority-Aware Docked Action Drawer (`webui/src/components/chat/composer-drawer/{ComposerActionDrawer,registry,state,primitives,index}.ts*`, `webui/src/components/chat/{PromptComposer,ComposerTodoDrawer,ChatStream,AgentResponseFlow,FloatingModeMenu}.tsx`, `webui/src/App.tsx`):**
  - Replaced detached chat banners and inline interactive boxes with one docked `ComposerActionDrawer` tucked flush above `PromptInput` (hidden when idle), hosting **Tool Approvals**, **Clarifications (`ask_user`)**, **Plan Mode Gate**, **Turn Recovery & Stopped Run**, **Queued Prompts & Branch Edit**, **Session Todos**, and **Active Workers** under deterministic priority preemption (`approval > clarification > plan_gate > recovery > queue_branch > todos > workers`) with auto-expand on blocking prompts and conditional switcher pills when `>= 2` panels are active.
  - Redesigned all 6 non-todo drawer panels (`webui/src/components/chat/composer-drawer/panels/*.tsx`) around minimal frameless rows + icons matching the Feedback UI & Todo Drawer rhythm, removed duplicated warning icons and Switch Model from `RecoveryPanel`, and fixed undefined `--accent-fg` contrast tokens in `AskUserMinimalVariants.tsx`.

### Appearance Studio — Drawer Customization & Top-Docked Chrome
- **Grouped Studio Controls & Button Customization (`crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/lib/{types,api,chrome}.ts`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Grouped `Drawer Shell & Multi-Slot` and all 7 inner panels under **Prompt Input Shell Drawer** with live docked previews, removed unused outer Border/Radius/Background chrome from the 7 frameless inner panels, and added shared **Button Shape**, **Button Style**, and **Button Size** customization.
  - Fixed `Drawer Shell & Multi-Slot` Border, Corner Radius, and Background customization via top-docked chrome rules (`DOCKED_TOP_CHROME_KEYS` in `chrome.ts`, keeping bottom seam flush with the composer).

### WebUI & Core — Theme-Consistent Button Color Fidelity
- **Unified `--primary` / `--accent` Tokens & Pure Hue Hover/Disabled States (`webui/src/lib/api.ts`, `crates/zenko-core/src/ui.rs`, `webui/src/index.css`, `webui/src/components/chat/composer-drawer/{primitives,panels/*}.tsx`, `webui/src/components/vengeanceui/animated-button.tsx`, `webui/src/components/views/AppearanceStudio.tsx`):**
  - Synchronized `--primary` and `--accent` across `normalizeUiCustomization`, `applyUiCustomization`, and `UiCustomization::to_css_vars` so buttons never drift from the active theme accent.
  - Replaced hue-shifting `filter: brightness(...)` and `#fff` mixes on primary buttons with clean opacity/token styling, replaced muddy `disabled:opacity-45` on primary buttons with neutral `var(--surface)` / `var(--muted)` tokens, swapped `oklab` slash-opacity modifiers in drawer primitives for explicit `color-mix(in srgb, ...)`, and wired `HoldToAllowPill` to the shared drawer button style/size resolvers.

## [0.1.206] - 2026-12-18

Hardened Zenko’s monotonic `write_epoch` read coherence cache against external-editor filesystem drift inside the TTL window.

### Read Coherence Cache — External-Drift Verification
- **`FileFingerprint` `stat()` Validation (`crates/zenko-tools/src/{read_cache,lib}.rs`, `crates/zenko-runtime/src/{tool_router,tool_lattice_bench}.rs`):**
  - Added `FileFingerprint` capturing `(dev, ino, size, mtime, ctime)` on Unix (and `(len, modified)` on non-Unix) for single-path workspace read calls (`read_file`, `list_dir`, `lsp_tool`, excluding `artifact:` and `hub:` handles).
  - Verified pre-read fingerprints on both cache hits (`WriteEpochReadCache::get`) and cache insertions (`put_if_epoch_matches_with_fingerprint`), immediately invalidating cached reads on external editor saves (in-place or atomic temp-write+rename) with zero stale reads and zero external in-flight ABA insertions (`99%` hit rate, `6.9x` speedup, `9/9` on `tool_lattice_bench`).

## [0.1.205] - 2026-12-18

Closed the remaining architectural gaps vs `tool-lattice` — adding SQLite durable persistence with time-decay hydration for tool intelligence, monotonic argument-level path/domain resource scopes across subagent delegation, and an empirical co-invocation tool transition graph.

### Durable Tool Intelligence Persistence
- **SQLite Persistence & Half-Life Hydration (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/sqlite/{mod,tool_intelligence}.rs`, `crates/zenko-tools/src/{tool_health,jargon_aligner}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/mod}.rs`):**
  - Added `tool_health_state`, `tool_jargon_aliases`, and `tool_transitions` tables in SQLite with startup hydration in `AgentRuntime::build` and incremental persistence in `tool_router.rs`.
  - Applied a 12-hour exponential half-life decay toward `Beta(2.0, 0.5)` and 1-hour strike reset on `ToolHealthTracker::hydrate_from_records` so stale MCP outages heal cleanly across restarts, while verified OOV-IDF org-jargon aliases persist durably without losing precision.

### Monotonic Argument-Level Resource Scope Meet (`ResourceScope`)
- **Path-Prefix & Domain Semilattice (`crates/zenko-core/src/resource_scope.rs`, `crates/zenko-tools/src/agents.rs`, `crates/zenko-runtime/src/{agents,runtime/{mod,turn}}.rs`):**
  - Added `ResourceScope` (`allowed_paths`, `allowed_domains`) with monotonic `ResourceScope::meet` ($P \sqcap R$) collapsing disjoint path prefixes or domains strictly to `none:none` (`TOOL_SCOPE_BOTTOM_SENTINEL`), rejecting `..` traversals and lookalike domains, and enforcing path/URL arguments inside `SessionToolScope::permits_invocation`.
  - Exposed optional `allowed_paths` and `allowed_domains` on `spawn_agent` and preserved parent `resource_scope` inheritance across both newly spawned and resumed child subagents.

### Empirical Co-Invocation Tool Transition Graph
- **Laplace-Smoothed Transition Tie-Breaker (`crates/zenko-tools/src/{tool_graph,hybrid_search,lib}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/{mod,bridges}}.rs`):**
  - Added `ToolTransitionGraph` (`from_tool -> to_tool`, Laplace smoothing $\lambda = 3.0$, bounded `TOOL_GRAPH_MAX_BOOST = 0.22`, `TOOL_GRAPH_MAX_EDGES = 1024`) wired into `HybridSearchOverrides.graph_boosts` strictly for already-eligible candidates — breaking ambiguous multi-step ties without overriding explicit tool naming or creating non-tool false positives.
  - Verified `9/9 (100%)` on `tool_lattice_bench` and `100%` across all `search_bench` static, org-jargon, circuit-breaker, and co-invocation suites.

## [0.1.204] - 2026-12-18

Upgraded Zenko’s tool retrieval, capability security, runtime resilience, and read coherence (inspired by `tool-lattice` v0.0.8 with zero new external crates), plus polished the Prompt Input Shell Todo Drawer lifecycle in the WebUI.

### Hybrid `tool_search` Retrieval & Integrity-Gated Online Adaptation
- **Zero-Dep 256-D Hybrid Retrieval Engine (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/{hybrid_search,lib}.rs`):**
  - Replaced pure lexical BM25 with a cached (`AtomicU64`-generation) hybrid engine combining deterministic path/version/ticket normalization (`src/main.rs -> file`, preserving document/web format extensions), distinguishing-negation ($E = \text{Neg} \setminus \text{Pos}$), 192-D FNV-1a signed char-3/4-gram CountSketch + 64-D orthogonal domain-concept embeddings, coverage-calibrated confidence fusion, round-robin clause-balanced top-K selection for multi-clause queries, and declarative action-polarity contrast.
  - Across a 120-tool benchmark (`search_bench`), lifted static retrieval from `58.5% -> 90.2%` Hit@1 (`70.2% -> 95.7%` Recall@5), reduced TrapLeak from `61.9% -> 0.0%`, hit `100%` Recall@5 across Direct, Path Traps, Zero-Overlap Paraphrases, Compound, and Distinguishing-Negation suites with `0/2` false positives on non-tool coding queries, and cut P50 latency `3.17x` (`5,111 us -> 1,613 us`).
- **Integrity-Gated Online OOV-IDF Org-Jargon Aligner (`crates/zenko-tools/src/jargon_aligner.rs`, `crates/zenko-runtime/src/{tool_router,runtime/{mod,bridges,turn}}.rs`):**
  - Learns zero-overlap org slang/acronyms via precision-gated (`>= 0.80`) OOV-IDF aliases + EMA query centroids without mutating static base embeddings (`0%` catastrophic forgetting; lifts org-jargon suite `0% -> 100%` Hit@1 after 1 verified example), strictly blocking tainted updates whenever a session has ingested external web/MCP output (`UntrustedTainted`).

### Cryptographic HITL Approvals, Monotonic Capability Meet & Read Coherence
- **Argument-Pinned Single-Use HITL Approvals & Strict `Deny > Ask` Dominance (`crates/zenko-core/src/{approval,types}.rs`, `crates/zenko-memory/src/sqlite/{mod,approvals_gateways}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/turn}.rs`):**
  - Added canonical sorted-key JSON serialization + SHA-256 commitment (`compute_tool_args_hash_with_payload`, binding both arguments and live on-disk `script_block` body), SQLite `approvals.args_hash` migration, `ApprovalStatus::Consumed`, atomic `consume_approval_ticket` (`Approved -> Consumed`), and post-approval live `ExecPolicy` re-evaluation blocking TOCTOU argument swaps, ticket replay, and policy-escalation bypasses.
- **Monotonic Parent→Child `MiniScope` Capability Meet (`crates/zenko-runtime/src/{agents,runtime/{mod,turn}}.rs`):**
  - Added `SessionToolScope::meet_child_request` with explicit bottom sentinel `TOOL_SCOPE_BOTTOM_SENTINEL` (`none:none`) so disjoint parent→child `custom_tool_subset` intersections clamp to deny-all instead of silently widening to an empty-set wildcard, while preserving strict read-only and permission-mode inheritance.
- **Beta-Bernoulli 3-Strike Circuit Breaker & Monotonic `write_epoch` Read Cache (`crates/zenko-tools/src/{tool_health,read_cache}.rs`, `crates/zenko-runtime/src/{tool_router,runtime/{mod,bridges}}.rs`):**
  - Added per-tool `Beta(2.0, 0.5)` health tracking (`3` consecutive failures & mean `< 0.35` → `0.25x` ranking penalty and read-cache exclusion so healthy siblings outrank broken tools automatically).
  - Added per-session atomic `write_epoch` $O(1)$ read-only coherence cache for deterministic allowlisted `ToolConcurrency::Shared` reads (`99%` hit rate, `19.3x` speedup, `0` stale reads on interleaved writes, `0` ABA in-flight stale stores, and vault-secret exclusion).

### WebUI — Prompt Input Shell Todo Drawer
- **Auto-Hide on Completion (`webui/src/components/chat/{ComposerTodoDrawer,PromptComposer,ChatStream}.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Removed the manual close (`×`) button and dismissed reopen pill; once every task reaches `done`, the todo drawer exits smoothly and ChatStream immediately reclaims bottom clearance.

## [0.1.203] - 2026-12-18

Delivered **Unified Goldilocks Tool Architecture (Milestone 4)** — grounded micro-surgical ZPowers auto-fast-track, continuous Bayesian empirical tool-utility posteriors in the Goldilocks knapsack, bounded HTTP TTFB & SSE chunk-idle timeouts with turn-scoped circuit-breaking, and `apply_patch` fuzzy indentation-delta rebasing validated across a live 5-provider benchmark (14B SLM through frontier models).

### Adaptive Tool Governance & Empirical Knapsack Learning
- **Principled Grounded Micro-Surgical Auto-Fast-Track (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Added workspace-normalized `read_files` tracking (covering direct `read_file` and `batch_tools([read_file])`) and `is_grounded_micro_surgical_edit` / `extract_micro_surgical_edit_target` bounded by `ZPOWERS_MICRO_EDIT_MAX_LINES` (`16`), `ZPOWERS_MICRO_EDIT_MAX_BYTES` (`1_200`), and `ZPOWERS_MICRO_EDIT_MAX_HUNKS` (`4`).
  - Eliminated unnecessary plan-first redirect round-trips on clearly bounded, previously-read single-file `apply_patch`/`hash_edit` diffs in `ZPowersMode::Guided` (non-`Deliberate` depth), while strictly preserving gates on un-read files, blind `write_file`, multi-file/oversized edits, 2nd-file scope expansion, `Deliberate` tasks, `ZPowersMode::Strict`, and the post-edit **Verification Iron Law**.
- **Bayesian Empirical Tool-Utility Posterior (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/{adaptive_loop,runtime/turn}.rs`):**
  - Added `compute_empirical_tool_utility` and `compute_knapsack_tool_demotions_with_usage`, combining static `TOOL_UTILITY_PRIORS` with log-smoothed call frequency and exponential idle-prompt recency decay from existing SQLite `repo_tool_usage` (bounded multiplier `[0.55, 1.65]`, zero cold-start drift, honoring `manually_pinned` alongside the 11 Orthogonal Core invariants, frozen once at turn start for 100% KV-cache stability).

### Provider Transport & Fuzzy Edit Hardening (5-Provider Benchmark Fixes)
- **Bounded TTFB & SSE Chunk-Idle Timeouts + Turn-Scoped Circuit-Breaker (`crates/zenko-core/src/constants.rs`, `crates/zenko-providers/src/client.rs`, `crates/zenko-runtime/src/{compaction,runtime/{mod,turn}}.rs`):**
  - Configured `reqwest::Client` TCP keepalive (`30s`) and pool idle timeout (`30s`), wrapped provider header/body waits in `PROVIDER_TTFB_TIMEOUT_SECS` (`45s` cloud / `180s` local) and SSE chunk reads in `PROVIDER_STREAM_IDLE_TIMEOUT_SECS` (`35s` cloud / `120s` local), and circuit-broke timed-out routes inside `stream_chat_with_fallbacks_excluding` when a healthy fallback succeeds so remaining iterations stay sticky with warm KV caches instead of re-stalling.
  - Added `"all generated tool calls were hallucinated"` and `"tool_use_failed"` to `TRANSIENT_STREAM_ERROR_SIGNATURES` so pre-prose provider sample rejections recover cleanly via lossless `stream_retry`.
- **`apply_patch` Fuzzy Indentation-Delta Rebasing & No-Op Rejection (`crates/zenko-tools/src/fs_tools.rs`):**
  - Added `rebase_fuzzy_patch_indent` across both search-and-replace and unified/Codex hunks so systematic leading-space offsets (e.g. off-by-1 extra space copied from `read_file`'s `| ` separator) rebase accurately to the matched block's indentation, and rejected byte-identical no-op edits (`old_text == new_text`) with an actionable error instead of silently reporting success.

## [0.1.202] - 2026-12-18

Delivered **Unified Goldilocks Tool Architecture (Milestone 3)** — resilient mid-stream transient SSE drop retry & turn-scoped failover, universal declarative `TOOL_INPUT_EXAMPLES` across complex core/deferred/error hints (-37.6% net wire bytes on the 5 core tool descriptions), and live-discovered `hash_edit` anchor-indent preservation with fresh post-edit line anchors.

### Mid-Stream Transport Resilience & Automatic Failover
- **Lossless Mid-Stream SSE Retry & Turn-Scoped Route Circuit Breaker (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/{compaction,runtime/{turn,tests}}.rs`):**
  - Centralized `ORCH_STAGE_STREAM_RETRY`, `STREAM_READ_MAX_RETRIES`, `STREAM_ROUTE_EXCLUDE_AFTER_DROPS`, `STREAM_READ_RETRY_BACKOFF_MS`, and `TRANSIENT_STREAM_ERROR_SIGNATURES`, and added `is_transient_stream_read_error` to distinguish transient chunked SSE transport drops (`stream read error: error decoding response body`, EOF, reset, timeout) from cancellations and HTTP 4xx validation errors.
  - Wrapped the streaming open/read loop in `AgentRuntime::run_turn_with_options` with cancel-aware exponential backoff retry (`600ms`, `1500ms`) whenever no user-facing prose has been streamed yet (`text_buf.trim().is_empty()`), cleanly cancelling and dropping speculative pre-execution futures before re-opening.
  - Added `stream_chat_with_fallbacks_excluding` and `has_alternate_route`: retries the primary route once on a single transient blip (preserving KV cache), then circuit-breaks any `(provider, model)` suffering `2` drops into `turn_excluded_routes` so subsequent retries, iterations, and synthesis stay sticky on a healthy fallback (while never excluding the sole remaining route).

### Structured Tool Input Examples & Hashline Edit Reliability
- **Declarative `TOOL_INPUT_EXAMPLES` with Net Wire Savings (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/{coerce,fs_tools,batch,orchestrator_tools}.rs`):**
  - Added the centralized `TOOL_INPUT_EXAMPLES` registry (`lookup_tool_input_example`) for 11 complex structured tools (`apply_patch`, `hash_edit`, `batch_tools`, `invoke_tool`, `session_task`, `zpowers`, `ask_user`, `git_tool`, `arch_map`, `research_vault`, `zbrowser`).
  - Tightened descriptions on the 5 complex core tools and embedded valid 1-line JSON `Example: {...}` payloads inside standard `description` strings (zero non-standard JSON Schema keys, reducing combined description size from `1,916 B` to `1,196 B`, `-720 B` / `-37.6%`), and surfaced curated examples in `tool_search` schema docs (`format_tool_search_schema_doc`) and self-healing schema error hints (`format_compact_schema_hint`).
- **`hash_edit` Anchor-Indent Preservation & Fresh Post-Edit Context (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/fs_tools.rs`):**
  - Added `preserve_hash_edit_indent` (guarded by `HASH_EDIT_NO_AUTO_INDENT_PREFIXES`) so column-0 replacements (`min_indent == 0`) targeting indented anchors inherit the anchor line's leading indentation while leaving explicitly indented snippets (`min_indent > 0`) and explicit closing delimiters/macros untouched.
  - Added `format_hash_post_edit_windows` (`HASH_EDIT_POST_CONTEXT_LINES = 2`, `HASH_EDIT_POST_MAX_LINES = 24`) to append fresh `line:hash|` anchors directly to `hash_edit` success output, eliminating blind follow-up edits and redundant `read_file` calls.

## [0.1.201] - 2026-12-18

Delivered **Unified Goldilocks Tool Architecture (Milestone 2)** — overlapping read-only tool I/O with live SSE tool streaming, keeping Plan ↔ Autonomous transitions 100% KV-cache-frozen, completing Google Gemini 2.5+ multi-turn `thought_signature` round-tripping (including cross-provider failover), and eliminating legacy `web_search` catalog duplication.

### Streaming Pre-Execution & KV-Cache Preservation
- **Streaming Read-Only Tool Pre-Execution (`crates/zenko-core/src/constants.rs`, `crates/zenko-providers/src/sse.rs`, `crates/zenko-runtime/src/{tool_router,runtime/turn}.rs`):**
  - Added early per-call SSE flushing (`flush_completed_earlier_tool_calls`) in `SseAccumulator` so completed earlier-index tool calls with balanced JSON object arguments emit `LlmDelta::ToolCallComplete` as soon as the next tool call begins streaming (matching OpenAI Responses API per-item streaming across all OpenAI-compatible providers).
  - Added structured-concurrency `tokio::select!` + `FuturesUnordered` pre-execution (bounded by `MAX_PARALLEL_TOOLS`) guarded by `check_streaming_preexec_eligible` — strictly limited to pure `ToolConcurrency::Shared` calls passing `ExecPolicy::Allow`, `SessionToolScope`, and phase gating, excluding nested/stateful tools (`STREAMING_PREEXEC_EXCLUDED_TOOLS`). Runs silently on the event bus (`DispatchOptions.suppress_events`), cancels cleanly on stream error or `budget_exceeded`, and replays deterministic `ToolCallStarted`/`ToolCallFinished` events (`emit_replayed_tool_events`) in exact model order.
- **KV-Cache-Safe Plan Mode (`crates/zenko-runtime/src/runtime/{mod,turn,tests}.rs`):**
  - Added `SessionToolScope.freeze_plan_schemas` (enabled for root interactive sessions with `freeze_tool_schemas`, while permanent read-only subagents still strip mutating schemas). Root sessions toggling `Plan` ↔ `Autonomous` now preserve a byte-identical `tools[]` prefix (`PrefixDriftReason::FullHit`, 0 busted tokens) while `ExecPolicy` and `<plan_mode>` reminders strictly block every mutation.

### Multi-Provider Protocol & Tool Catalog Deduplication
- **Google Gemini 2.5+ Multi-Turn `thought_signature` Round-Trip (`crates/zenko-core/src/{constants,registry,types}.rs`, `crates/zenko-providers/src/{sse,dialect,responses}.rs`):**
  - Added optional `ToolCall.extra_content` and `ProviderDescriptor.supports_tool_extra_content` (`true` for `gemini` & `openrouter`, omitted on strict validators like `mistral`/`groq`/`openai`) to preserve and echo Gemini `extra_content.google.thought_signature` across streaming and non-streaming multi-turn tool calls.
  - Added Google's official `GEMINI_THOUGHT_SIGNATURE_SKIP_SENTINEL` (`"skip_thought_signature_validator"`) fallback on `gemini` solely for historical tool calls originating from other providers (protecting cross-provider failover and mid-session model switches from HTTP 400 validation errors).
- **Redundant Tool Deduplication (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/{lib,jobs}.rs`):**
  - Removed the legacy duplicate `WebSearchTool` registration from `ToolRegistry::register_phase7_tools` and aliased `web_search` → `zsearch` transparently in `TOOL_NAME_ALIASES`; clarified `task_manage`'s description to distinguish background daemon jobs from `session_task` checklists.

## [0.1.200] - 2026-12-18

Introduced Zenko's **Unified Goldilocks Tool Architecture (Milestone 1)** — replacing binary model stereotyping with a continuous, context-and-friction-driven schema knapsack, lossless progressive tool/policy disclosure, universal argument forgiveness, cascading fuzzy patch matching, and 7 provider/runtime fixes validated live across 5 model families.

### Unified Tool Budget & Progressive Disclosure
- **Continuous Goldilocks Schema Budget & Utility-Density Knapsack (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/{adaptive_loop,runtime/{mod,turn,tests}}.rs`):**
  - Replaced legacy model-name substring matching (`COMPACT_SIGNALS`) and binary diet switching with continuous Bayesian Beta-Binomial empirical friction (`compute_beta_binomial_friction`), bounded context-proportional schema budgeting (`compute_goldilocks_schema_budget`: `clamp(context_window * 0.12, 4200, 9500) * (1 - 0.55 * friction)`), and deterministic utility-per-token knapsack admission (`compute_knapsack_tool_demotions`).
  - Pinned the **11 Orthogonal Core invariants** (`read_file`, `write_file`, `hash_edit`, `apply_patch`, `code_search`, `glob_find`, `shell_exec`, `session_task`, `tool_search`, `invoke_tool`, `batch_tools`) and published active demotions onto `SessionToolScope.demoted_tools` before entering `ActiveSessionScopeGuard` so `tool_search` and `list_toolsets` remain synchronized without mutating the KV-cache-frozen `tools[]` prefix.
- **Lossless Progressive Disclosure & Domain-Policy Offloading (`crates/zenko-core/src/{registry,types}.rs`, `crates/zenko-memory/src/snapshot.rs`, `crates/zenko-tools/src/{browser_tool,research_vault_tool,coerce,context_tools}.rs`):**
  - Demoted `zbrowser` (6.4 KB) and `research_vault` (4.5 KB) from `Eager` to `Deferred` (-10.8 KB wire schemas per turn) and added read/write keyed concurrency (`ResourceLockKey::ResearchVault`) on `research_vault`.
  - Replaced 5 unconditional bulky Tier-1 specialized policies (~5.5k chars) with the 1-line `SPECIALIZED_DOMAINS_INDEX_POLICY`, delivering full domain policies (`<domain_guidance>` via `TOOL_DOMAIN_POLICY_REGISTRY`) alongside lossless parameter schemas (`format_tool_search_schema_doc`) and `invoke_tool` call examples on demand inside `tool_search`.
  - Fixed `HOST_ENV_ENVIRONMENT_POLICY` referencing non-existent `context_read(...)` to use `read_file(path="zenko://host/...")`.

### Universal Forgiveness, Edit Reliability & Schema Fixes
- **Universal Coercion, Proxy Unwrapping & Schema Hygiene (`crates/zenko-tools/src/{coerce,batch,orchestrator_tools,agents,fs_tools}.rs`):**
  - Added Python literal JSON repair (`True`/`False`/`None`), optional `null` stripping, declarative tool & parameter key aliases (`edit_file`→`apply_patch`, `file_path`→`path`, `cmd`→`command`, `old_string`→`old_text`, `new_string`→`new_text`, `task_id`→`id`), separator-insensitive enum normalization, and multi-key proxy/batch argument unwrapping (`args`/`arguments`/`input`/`params`/`parameters` + flat sibling salvage).
  - Upgraded `apply_patch` `seek_sequence_all` to 5 deterministic cascading stages (`exact` → `trim_end` → `trim` → collapsed ASCII whitespace → block-anchor Levenshtein similarity `>= 0.80`), added `normalize_hash_anchor` in `hash_edit`, fixed invalid JSON Schema on `apply_patch` `files[].edits` (missing `items`), fixed `ask_user` `"multi"` schema mismatch, ignored explicit `null` in `session_task` patch updates, added `drafter` to `spawn_agent`, and removed dead document-extraction code from `list_dir`.

### Real-World Provider & Runtime Fixes
- **Provider `prompt_cache_key` Capability Gating (`crates/zenko-core/src/registry.rs`, `crates/zenko-providers/src/dialect.rs`):**
  - Separated `supports_prompt_cache_key: bool` from `supports_prompt_caching: bool` on `ProviderDescriptor` so Google Gemini, DeepSeek, xAI, and MiniMax omit OpenAI's `prompt_cache_key` field on `/chat/completions`, eliminating Gemini HTTP 400 `Unknown name "prompt_cache_key"` failures while retaining provider-side caching metadata.
- **Stopword-Safe BM25 `tool_search` Precision (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/{lib,context_tools}.rs`):**
  - Added `TOOL_BM25_STOPWORDS`, `TOOL_BM25_MIN_PREFIX_LEN` (3 chars), `TOOL_BM25_MIN_SCORE`, and multi-term coverage filtering so short English words (e.g. `"in"` matching `job_input`) and incidental single-word description hits no longer return irrelevant tools, and sharpened `tool_search`'s description to scope it strictly to Zenko's internal deferred catalog.
- **Wire-Safe Deferred Tool History Canonicalization & Overflow Guard (`crates/zenko-runtime/src/{compaction,orchestrator/guard,runtime/turn}.rs`, `crates/zenko-tools/src/fs_tools.rs`):**
  - Added `canonicalize_undeclared_tool_calls_for_wire` to transparently project direct deferred-tool history calls as `invoke_tool` on outgoing wire requests (satisfying strict provider validators while preserving SQLite/WebUI traces and frozen `tools[]`).
  - Excluded HTTP 429 / OTPM / TPM rate-limit errors (`PROVIDER_RATE_LIMIT_SIGNATURES`) from `is_provider_context_overflow_error`, added jail-confined directory listing fallback to `read_file`, updated ZPowers phase-gate hints to reference eager `session_task` and `invoke_tool(tool="zpowers", ...)`, and surfaced primary-error summaries in failover diagnostics.

## [0.1.199] - 2026-12-17

Hardened Zenko's tool system and dispatch architecture — closing policy bypasses in `script_block`, Plan Mode `zpowers(promote)`, `.zenko/` tamper protection, and read-only subagent `zbrowser` access; eliminating `invoke_tool` double-dispatch and KV-cache deferred activation leaks; unifying scoped mutation and proxy-unwrapping helpers in `zenko-core`; and removing duplicate tool registrations, hardcoded literals, and `if/else` ladders.

### Security & Policy Fixes
- **`script_block` Shell ExecPolicy, HITL, Secret Guard & Checkpoint Coverage (`crates/zenko-runtime/src/{policy,quality_hooks,tool_router,runtime/mod}.rs`, `crates/zenko-tools/src/blocks.rs`):**
  - Added `evaluate_script_block_payload` so `script_block(action="save")` runs `check_script_structural_deny` and `requires_dangerous_shell_approval` before `always_allowed`, and elevated `script_block(action="run")` effective risk to `RiskLevel::Dangerous`.
  - Exposed `read_saved_script_body` and inspected the exact on-disk `hub:blocks/<slug>.sh` script before `script_block(run)` executes, blocking `write_file("hub:blocks/...")` + `script_block(run)` bypasses.
  - Added `script_block(save)` to `pre_tool.secret_leak_guard` (`extract_written_segments`) and added `script_block(run)` plus mutating `code_refactor`, `project_brain`, `knowledge_catalog`, `arch_map`, `skill_manage`, `skill_compile`, and mutating `custom` `spawn_agent` to `is_workspace_mutating_call`.
- **Plan Mode `zpowers(promote)` Enforcement (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Removed `TOOL_ZPOWERS` from `PLANNING_TOOLS` (retaining it in `PLAN_MODE_SCOPED_TOOLS`) so `evaluate_plan_mode_policy` denies `zpowers(action="promote")` in Plan Mode while preserving non-mutating `zpowers` actions as `ToolCategory::Planning`.
- **`.zenko/` Tamper Guard Completeness (`crates/zenko-runtime/src/tool_router.rs`):**
  - Unified mutating target path extraction (`extract_mutating_target_paths`) so `check_zenko_project_tamper_guard` inspects `write_file`, `hash_edit`, `apply_patch` (`path`, `files[].path`, `files[].move_to`, and Codex/unified `patch`/`input` including `*** Move to:`), mutating `code_refactor` (`path`, `move_to`, `paths[]`), and mutating `lsp_tool` (`path`, `file_path`).
- **Read-Only Subagent `zbrowser` Gate & Scoped Classifier Unification (`crates/zenko-core/src/registry.rs`, `crates/zenko-runtime/src/{orchestrator/guard,runtime/mod}.rs`):**
  - Added `is_scoped_tool_call_mutating` in `zenko-core` covering `TOOL_ZBROWSER`, `TOOL_MEMORY` (`compress_doc | consolidate` with `dry_run: true`), and `TOOL_SPAWN_AGENT` (`custom` with `read_only: true`), closing read-only subagent access to mutating `zbrowser` actions (`eval_js`, `click`, `type`) and eliminating drift between Plan Mode, `ExecutionGuard`, and `SessionToolScope`.
- **Untrusted MCP Parallelism Guard (`crates/zenko-tools/src/mcp_client.rs`):**
  - Guarded `McpProxyTool::concurrency` read-only parallel promotion with `self.cfg.trust_read_only_hints` so untrusted servers serialize under `ResourceLockKey::Mcp`.

### Architecture & Dispatch Improvements
- **Single-Pass KV-Cache-Safe `invoke_tool` Dispatch & Accurate Coercion Telemetry (`crates/zenko-runtime/src/{tool_router,runtime/{bridges,turn}}.rs`):**
  - Unwrapped `invoke_tool` directly inside `dispatch_tool_call_with_options` so deferred/MCP calls run through the 5-stage pipeline once (single `ToolCallStarted`/`ToolCallFinished` pair, post-coercion role enforcement, and `skip_deferred_activation` keeping provider `tools[]` KV-cache-frozen).
  - Propagated `DispatchOptions.pre_coerced` across `turn.rs` and `bridges.rs` so `ExecutedToolCall.was_coerced` is preserved and `turn_json_coercions` is counted once per call without double-counting redirected calls.
- **Shared Proxy-Unwrapping, Single-Pass Tool Registration & Zero Hardcoding (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/{batch,lib,shell,zsearch/{connectors,xml_fsm}}.rs`, `crates/zenko-runtime/src/{compaction,orchestrator/guard,quality_hooks,tool_router,runtime/mod}.rs`):**
  - Consolidated `unwrap_invoke_proxy_args`, `peek_invoke_proxy_target`, and `extract_batch_call_targets` (with alias canonicalization) in `zenko-core` and reused them across router, guard, compaction, batch, and turn paths.
  - Introduced `RuntimeToolDeps` + `ToolRegistry::default_suite_with_deps` so `AgentRuntime::build` constructs and registers all 9 runtime-wired tools once instead of overwriting defaults.
  - Centralized patch markers, argument error cues, `hub:` prefixes, Bing redirect markers, and npm/DOI/PyPI URL prefixes in `zenko-core/src/constants.rs`, and replaced `if/else` ladders in `shell.rs` and `xml_fsm.rs` with `match`.

## [0.1.198] - 2026-12-17

Fixed cross-provider failover usage accounting and route-aware context/output budgeting, pinned Calm Live Status inside the sticky turn header, eliminated fake random phrase cycling across all three Agent Working Modes, restored explicit Thinking Orb override precedence, scoped Prompt Input Shell bottom occlusion tightly to the composer shell, and added customizable Attachment Menu variants including Minimal + Icons.

### Fixed & Improved
- **Serving-Provider Usage Accounting & Cross-Provider Route Budgeting (`crates/zenko-runtime/src/runtime/{mod,turn,tests}.rs`):**
  - Returned `RoutedChatStream { stream, provider_id, model_id }` from `stream_chat_with_fallbacks` so wire logs, cost hydration (`hydrate_usage_cost_for`), SQLite usage records, truncation caps, persisted assistant metadata (`model` + `provider`), and turn reliability telemetry always attribute usage and spend limits to the actual provider and model that served the response.
  - Resolved `provider::model` routes via `resolve_route_target` before context-window, reasoning-capability, max-output-token, and adaptive booster lookups, querying the target provider's cached models and compact metadata registry without polluting the active provider's in-memory cache.
- **Sticky Calm Live Status & Truthful Live Phase Animations Across All 3 Agent Working Modes (`webui/src/components/chat/{ChatStream,AgentResponseFlow,ThinkingActivityKit}.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Exported `LiveCalmStatusHeaderRow` and pinned it inside the sticky `Zenko` turn header (`data-slot="live-agent-header"`) with bottom fade shadow when in Calm Live Status mode (eliminating the detached unpinned row).
  - Removed fake interval phrase cycling in `LiveStateStatusRow` (`beui_reasoning_*`, `transitions_*`) and `ThinkingAnimationRow` (`transitions_thinking_states`, `beautifului_thinking_state`) so every animation transitions strictly on genuine live agent phase changes, deduplicated ellipsis formatting, and suppressed duplicate timers when `startedAt` is omitted.
  - Unified declarative live phase derivation (`deriveAgentLivePhase`, `TOOL_EXACT_PHASE`, `SCOPED_TOOL_ACTION_PHASE`, `inspectRunningToolAction` unwrapping `invoke_tool` + `batch_tools`) across `calm_status`, `interleaved`, and `vertical_stream` modes with strict priority: running tool → active thinking → streaming prose (`writing`) → `thinking`.
- **Thinking Orb State Override Precedence (`crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/{chat/ThinkingActivityKit,views/BeuiFoundationPreviews}.tsx`):**
  - Added `auto` (`Auto (Match Live Phase)`) as the default option for `thinking_orb_state`, exposed it in Appearance Studio under `Thinking Loader & Progress Bar`, and introduced `resolveThinkingOrbState` so explicit user overrides always take precedence over automatic live-phase mapping.
- **Prompt Input Shell Bottom Occlusion Scoping (`webui/src/components/chat/PromptComposer.tsx`):**
  - Moved `composer-bottom-occlusion` (extra bottom blur, opaque theme-`--bg` veil, and bottom elevation shadow cushion) inside the Prompt Input Shell's `composer-floating-backdrop` with horizontally feathered side edges, eliminating the full-chat-page-width horizontal strip while keeping scrolled text occluded directly beneath the composer.

### Added
- **Customizable Prompt Input Shell Attachment Menu (`crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/lib/{types,api,zenko-styles}.ts`, `webui/src/components/chat/{PromptAttachMenu,PromptComposer}.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added dedicated reusable `PromptAttachMenuContent` with 5 declarative styles (`minimal_icons` Minimal + Icons, `workbench` Workspace Workbench, `compact_rail` Compact Icon Rail, `command_sheet` Command Palette Sheet, `floating_cards` Tactile Action Cards), independent section toggles (`prompt_attach_menu_show_uploads`, `prompt_attach_menu_show_workspace`, `prompt_attach_menu_show_context`), independent `component_chrome.prompt_attach_menu` surface styling, and an interactive Appearance Studio preview.

## [0.1.197] - 2026-12-17

Hardened live autonomous agent execution across real-world coding, Git, and web-research tasks — fixing cross-provider pivot crashes, mid-turn KV prefix cache drift, premature Stage-B compaction, Turn-1 skill storms, `git_tool` / `batch_tools` friction, and CLI standalone logging — alongside redesigned compact Dashboard telemetry cards and full-bleed Prompt Input Shell bottom occlusion.

### Fixed & Improved
- **Cross-Provider Escalation Safety & Pre-Mutation TDD Guard (`crates/zenko-runtime/src/orchestrator/router.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Restricted `escalate_on_pivot` fallback selection strictly to same-provider routes via `parse_fallback_route` (stripping redundant `provider::` prefixes) so mid-turn pivots never inject cross-provider `provider::model` strings into the active primary provider.
  - Added direct `parse_fallback_route` dispatch in `stream_chat_with_fallbacks` so explicit cross-provider `provider::model` role slots route to their target provider with the matching vault credential.
  - Guarded Strike-2 model escalation against firing on expected pre-mutation `ToolCategory::Verification` failures (`mutated_files_count() == 0`, TDD Red phase).
- **KV-Cache-Preserving Turn-Anchored Reminders (`crates/zenko-runtime/src/runtime/{mod,turn,tests}.rs`):**
  - Replaced ephemeral per-iteration reminder mutation with `events_to_chat_messages_with_reminders`, anchoring turn-scoped `<system_reminder>` blocks to the last non-system event ID in memory so multi-iteration tool loops stay 100% append-only (`PrefixDriftReason::FullHit`, zero busted tokens, zero SQLite bloat).
- **Prefix-Aware Strategic Phase-Boundary Compaction (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/compaction.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added `STRATEGIC_COMPACT_MIN_HISTORY_TOKENS` (`20_000`) and passed `prefix_tokens` into `evaluate_strategic_phase_compaction` so immovable static system+tool prefixes never trigger wasteful Stage-B compaction on short turns under `ZMode::Ultra`.
- **Focused On-Demand Skill Loading (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Tightened `SKILL_MATCH_MAX_SUGGESTIONS` (`3`), introduced `SKILL_LOAD_MAX_RECOMMENDED_PER_TURN` (`2`), and refined ZPowers / `<recommended_skills>` directives so turns load 1–2 directly relevant skills instead of bulk-loading 11–12 skills on Turn 1.
- **Read-Only `git_tool` `tag` + Aliases & Read-Only Shell `git tag`/`describe` (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/git.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Added read-only `GitAction::Tag` (`git tag --list --sort=-version:refname` with optional `pattern` and `limit`), centralized `extract_git_action_arg` (`action` / `command` / `op`), classified non-mutating `git_tool` as `ToolCategory::ReadOnly` so ZPowers Plan-First Gate never blocks read-only git inspection, and recognized read-only `git tag` / `git describe` shell commands deterministically (zero regex) while rejecting tag creation/deletion flags.
- **Single-Level `invoke_tool` Unwrapping Inside `batch_tools` (`crates/zenko-tools/src/batch.rs`):**
  - Shared `unwrap_invoke_proxy_args` between `BatchToolsTool` and `InvokeToolProxy` so single-level `invoke_tool` calls inside `batch_tools` unwrap cleanly through full runtime policy/scope enforcement while nested recursion remains rejected.
- **Tool Alias Ergonomics & CLI Pipe/Logging Polish (`crates/zenko-core/src/types.rs`, `crates/zenko-runtime/src/{activity_logger,lib}.rs`, `crates/zenko-cli/src/{debug,commands/ask_chat}.rs`):**
  - Mapped `WebFetchFormat::parse("json" | "html" | "xml")` -> `Raw` and `BrainAction::parse("status" | "overview" | "summary")` -> `ListPages` (read-only).
  - Handled `io::ErrorKind::BrokenPipe` cleanly in `zenko trace --json` and wired `run_activity_logger_silent` in `zenko ask --standalone` so standalone CLI sessions persist correlated logs to `~/.zenko/logs/sessions/<id>.jsonl` without polluting stdout.
- **Prompt Input Shell Bottom Occlusion & Dashboard Telemetry Cards (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/uiarc/usage-meter.tsx`, `webui/src/components/views/DashboardView.tsx`, `webui/src/index.css`):**
  - Added full-bleed theme-adaptive `composer-bottom-occlusion` blur/shadow floor fade beneath the floating Prompt Input Shell so scrolled chat text cannot peek below the composer.
  - Redesigned `Runtime & Budget Usage` and `Storage Breakdown` into compact, natural-height, 60/30/10-disciplined telemetry cards eliminating excess interior whitespace.

## [0.1.196] - 2026-12-17

Added Active Rim Loader animations & spectrum controls to Composer Focus Effect, added theme-adaptive Shadow Density customization to Prompt Input Shell, fixed duplicated phase icons in Calm Live Status mode, and shipped an adaptive progressive-chunking + gapless Web Audio + native Candle Kokoro binary PCM streaming Read Aloud pipeline.

### Added
- **Adaptive Progressive Read Aloud & Native Kokoro PCM Streaming (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-providers/src/{lib,native_voice}.rs`, `crates/zenko-webui/src/{lib,api/voice}.rs`, `webui/src/lib/{voice,tts-pipeline}.ts`, `webui/src/hooks/use-chatcn-read-aloud.ts`, `webui/src/components/{ui/chatcn/read-aloud,chat/ChatStream,views/TtsSettingsPanel}.tsx`):**
  - Centralized declarative per-provider `VOICE_TTS_PLAYBACK_PROFILES` (`max_concurrency`, `prefetch_ahead`, `first_chunk_chars`, `chunk_chars`, `supports_pcm_stream`, `paragraph_pause_ms`, `max_cache_bytes`) in `zenko-core` and served them via `GET /api/voice/config` (enforcing `max_concurrency = 1` on local engines so local RAM stays fixed at a single model instance).
  - Implemented `synthesize_native_tts_stream` and `POST /api/voice/tts/stream` using progressive Kokoro phoneme chunking (`96` tokens for Chunk 0 -> `260` tokens for steady chunks), length-prefixed 16-bit LE binary `ZKTS` PCM framing over a bounded `mpsc::channel(4)`, and immediate cancellation on client disconnect.
  - Built zero-regex `extractSpokenParagraphs` / `planReadAloudChunks`, a 3-state binary `ZKTS` stream decoder FSM, and `AdaptiveTtsPlayer` with priority-ordered sliding-window prefetching, gapless Web Audio API `AudioBufferSourceNode` scheduling, bounded 12 MB replay caching, and live relative playback-rate adjustment.
- **Composer Focus Effect Rim Loader Options (`crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/chat/{ComposerFocusFrame,ComposerRimLoader,PromptComposer}.tsx`, `webui/src/components/views/{AppearanceStudio,RimLoaderColorPicker,ChatCnStudioPreviews}.tsx`):**
  - Added all 7 Active Rim Loader effects (`boardui_composer_loader`, `libraries_border_beam`, `conic_sweep`, `dual_comet`, `pulse_halo`, `dashed_marching`, `shimmer_top_bar`), curated spectrum palettes, secondary custom focus color, speed, gradient, and glow toggles to Composer Focus Effect by reusing `ComposerRimLoader` (`overlayOnly`, zero layout shift on `conic_sweep`, yielding automatically when an Active Rim Loader is running).
- **Prompt Input Shell Shadow Density Customization (`crates/zenko-core/src/{ui,studio_schema/tree}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/index.css`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added `composer_backdrop_shadow_density` (`0%–200%`, step `10%`, default `100%`) driving theme-adaptive `color-mix` CSS custom properties across `.zenko-composer-float-shadow`, `.zenko-composer-halo-shadow`, `.zenko-composer-edge-*`, and `--composer-shell-shadow` with zero hardcoded black shadows.

### Fixed
- **Calm Live Status Mode Duplicated Icons (`webui/src/components/chat/ThinkingActivityKit.tsx`):**
  - Added a declarative `ICON_BEARING_LOADER_STYLES` set (`zenko_themed_icon`, `rareui_animated_icon`, `phase_icon_pulse`) in `LiveStateStatusRow` so icon-bearing loaders no longer render a second static phase icon next to themselves.
- **Theme-Adaptive Lift Shadow (`webui/src/components/chat/ComposerFocusFrame.tsx`):**
  - Replaced hardcoded `rgba(0, 0, 0, 0.56)` in `lift_elevate` focus mode with `var(--composer-shadow-color-bot)`.

## [0.1.195] - 2026-12-17

Expanded Zenko with free-tier LLM providers, OpenAI Codex OAuth + Responses API live reasoning, 4 free/monthly-credit cloud TTS providers, zero-blink Agent Activity Trace transitions across all 3 modes, flicker-free incremental code-block streaming, borderless minimal Questionnaire variants, and redesigned Settings panels.

### Added
- **Free-Tier LLM Providers, Failover Chain & OpenAI Codex OAuth / Responses API (`crates/zenko-core/src/{constants,registry,config,types}.rs`, `crates/zenko-providers/src/{client,dialect,discovery,oauth,responses}.rs`, `crates/zenko-runtime/src/{runtime/{mod,turn},orchestrator/mod,compaction,dream,prefix_cache}.rs`, `crates/zenko-tools/src/cli_agents.rs`, `crates/zenko-webui/src/api/{oauth,sessions,setup_gateways}.rs`):**
  - Added built-in support for `groq`, `mistral`, `opencode_zen`, `cerebras`, `sambanova`, `nvidia`, `cohere`, `huggingface`, `zai`, `cloudflare`, and `openai_codex` (ChatGPT Plus/Pro OAuth PKCE) plus cross-provider failover routing.
  - Implemented pure-Rust OpenAI Responses API streaming with live reasoning summaries, `commentary` phase thought routing, and encrypted multi-turn reasoning replay (`reasoning_items`, automatically stripped from browser `/api/sessions` responses).
  - Added CLI agent delegation tools (`delegate_codex`, `delegate_gemini`) with live status discovery.
- **4 Free / Monthly-Credits Cloud TTS Providers (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-providers/src/voice.rs`, `crates/zenko-webui/src/api/{voice,mcp_lsp,mod}.rs`, `webui/src/lib/voice.ts`, `webui/src/components/views/{TtsSettingsPanel,SttSettingsPanel,VoiceSettingsShared,ProviderLogo}.tsx`):**
  - Added pure-Rust (`rustls`) TTS backends for **Google Gemini TTS** (AI Studio free tier, reuses `GEMINI_API_KEY` with deterministic 44-byte RIFF/WAVE PCM header wrapping), **Groq Orpheus** (free daily tier, reuses `GROQ_API_KEY` with word-boundary `<= 198`-char clipping), **Cartesia Sonic** (`sonic-3`/`sonic-3.6`/`sonic-turbo`, 20,000 free monthly credits), and **ElevenLabs** (`eleven_flash_v2_5`/`eleven_multilingual_v2`, 10,000 free monthly credits).
  - Removed `browser` (`Browser OS`) from TTS, surfaced masked vault `key_previews` and `clear_key_slot` in `/api/voice/config`, and replaced raw `<select>` controls with themed `ZenkoSelect` menus.
- **Minimal Questionnaire Variants & Composer Streaming Toggle (`crates/zenko-core/src/studio_schema/mod.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`, `webui/src/components/chat/{AskUserMinimalVariants,AskUserCard,FabricKitMoreMenu,PromptComposer}.tsx`):**
  - Added 5 minimal Questionnaire styles (`minimal_hairline`, `minimal_rail`, `minimal_sheet`, `minimal_pills`, `minimal_terminal`), fixed `(optional)` field requirement inference in `ask_user`, and added a live Streaming On/Off switch to the composer three-dots menu.
- **Redesigned Settings Panels & Monochrome Provider Marks (`webui/src/components/views/{ProvidersSettingsPanel,ToastSettingsPanel,ZModeSettingsPanel,TokenEconomyPanel,ProviderLogo,settingsPrimitives,SetupView}.tsx`):**
  - Redesigned **Providers & Models** (showing masked configured keys and fallback configuration), **Notifications**, **ZMode**, and **Token Economy** with crisp offline monochrome SVG provider marks and strict 60/30/10 theme tokens.

### Fixed & Improved
- **Zero-Blink Agent Activity Trace & Smooth Transitions Across All 3 Modes (`webui/src/App.tsx`, `webui/src/components/chat/{ChatStream,AgentResponseFlow}.tsx`, `webui/src/components/{transitions/TransitionsPack,aicss/AiCssKit,kokonutui/ai-extended}.tsx`):**
  - Eliminated the mid-turn and end-of-turn "close-eye & open" trace blink by keeping `turn_completed` from wiping live SSE state mid-run and having `session_updated` (`idle`) atomically commit final events, `isRunning = false`, and live-buffer cleanup via `loadSession`.
  - Removed the 160 ms `<AnimatePresence mode="wait">` blank transition between live and completed work drawers, auto-folded open live drawers cleanly when final markdown streams, auto-collapsed completed `Thought process` blocks in interleaved mode, moved resolved clarifications into Agent Trace as `Asked` steps, and upgraded all trace/thought/tool disclosures to smooth GPU-friendly height+opacity animations.
- **Flicker-Free Code Block & Incremental Markdown Streaming (`webui/src/components/ui/chatcn/{markdown,code-block}.tsx`, `webui/src/hooks/use-chatcn-cadence.ts`):**
  - Added deterministic zero-regex streaming block splitting (`splitStreamingMarkdownBlocks` + memoized `CompletedMarkdownBlock`) so finished blocks never re-parse, re-highlight, or show blinking carets while subsequent blocks stream.
  - Added `InsidePreContext` for language-less fences, fence-aware cadence boundary snapping (`snapPastMarkdownFence`), partial opening/closing fence normalization, `!streaming` shell-snippet guarding, a streaming header indicator dot, and recent-stream collapse retention so freshly streamed >24-line blocks do not snap shut on completion.
- **Borderless Questionnaires & Theme-Adaptive Prompt Shell (`webui/src/lib/zenko-styles.ts`, `webui/src/index.css`, `webui/src/components/beui-kit/components/agents/{clip-resize-frame,approval-card/{index,types}}.tsx`, `webui/src/components/{uistacks/chat-primitives,beui-pro/index,kobra/index,chatcn/tools-and-traces}.tsx`):**
  - Removed external card boxes, outer borders, filled outer backgrounds, and shadows from all Questionnaire components and switched `chatcn_questionnaire` default chrome to `BORDERLESS_TRANSPARENT`.
  - Replaced hardcoded black shadow/blur values on the Prompt Input Shell with theme-adaptive `color-mix` tokens so light and custom themes render cleanly.

## [0.1.194] - 2026-12-16

Hardened `zsearch` anti-bot decoy filtering & SafeSearch forwarding, fixed the ephemeral SQLite web-cache relaxed-OR tier-index shift leak, salvaged misplaced top-level arguments in `invoke_tool`, rejected non-HTTP URI schemes (`tel:`, `sms:`, etc.) during HTML-to-Markdown link resolution, and surfaced sanitized HTTP timing & headers in `web_fetch`.

### Fixed & Improved
- **Hardened `zsearch` Anti-Bot Decoy Guard, Domain-Stem Matching & Bing SafeSearch (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/zsearch/{fusion,connectors,mod}.rs`):**
  - Added centralized URL-boilerplate (`ZSEARCH_URL_BOILERPLATE_TOKENS`), adult anti-bot decoy domain/title/intent tables, and poisoned-SERP batch thresholds (`>= 80%` decoy rejection on batches of `>= 3` items) in `zenko-core`, while preserving technical terms (`http`, `https`, `html`, `php`) for topic extraction (`similar_to_url`).
  - Stripped `http(s)://` prefixes on query terms, excluded URL boilerplate tokens (`.com`, `www`, etc.) from result URL haystacks so TLD overlaps never bypass the decoy filter, enforced explicit domain-stem matching (including hyphenated hosts like `rust-lang.org` and multi-part TLDs like `bbc.co.uk`), and blocked unintended adult anti-bot decoy SERPs when SafeSearch is active.
  - Forwarded `adlt=off|moderate|strict` and `Cookie: SRCHHPGUSR=ADLT=...` (defaulting to strict) in `BingWebConnector::search` and passed `req.safesearch != Some(0)` into `fuse_ranked_results_with_safesearch`.
- **Fixed Ephemeral Web-Cache Recall Overlap & Tier-Index Shift (`crates/zenko-memory/src/sqlite/{web_research,tests}.rs`):**
  - Replaced `.flatten().enumerate()` tier indexing with explicit `(is_relaxed_or, tier_mult, fts_q)` tuples so relaxed-OR queries always execute the lexical overlap gate even when `plan.split_and` is `None`.
  - Excluded `ZSEARCH_URL_BOILERPLATE_TOKENS` from result URL tokens, stripped `http(s)://` on query terms, and scaled recency bonuses by `tier_mult` to prevent unrelated `.com` cached pages from leaking into domain research recalls.
- **Tool Reliability & HTTP Performance Telemetry (`crates/zenko-tools/src/{batch,html_md,web}.rs`):**
  - Salvaged misplaced non-reserved top-level sibling keys into `target_args` inside `InvokeToolTool::execute` when not already set in `args`.
  - Added deterministic RFC 3986 `has_explicit_non_http_scheme` filtering in `resolve_href` so `tel:`, `sms:`, `mailto:`, `javascript:`, `data:`, and other non-HTTP schemes return `None` instead of being concatenated with `base_origin`.
  - Captured and surfaced sanitized `FetchHttpMeta` (`ttfb_ms`, decoded `raw_bytes`, `content_encoding`, `cache_control`, `hsts`) inline on `web_fetch` response headers.

## [0.1.193] - 2026-12-16

Fixed the duplicate rate-limit banner overlapping behind the floating chat composer on 429/interrupted turns, merged **Rate Limit Banner** into **Error State, Rate Limits & Stopped Run** in Appearance Studio with a **`Retry`** action on every style, and changed the user message bubble inline editor's **`Save`** button to **`Send`** (dispatching edited branches immediately).

### Changed & Fixed
- **Eliminated Duplicate Rate-Limit Banner Behind Composer & Merged Appearance Studio Component (`webui/src/App.tsx`, `webui/src/components/chat/{ChatStream,ZenkoActivityBadges}.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`, `webui/src/lib/{api,types,zenko-styles}.ts`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`):**
  - Removed the duplicate bottom `<ChatCnRateLimitBanner>` rendered in normal flow behind `floating-composer-dock` in `App.tsx`, keeping the clean inline `Agent turn interrupted` card inside `<ChatStream />`.
  - Removed the duplicated `Rate Limit Banner` (`chatcn_rate_limit_banner`) entry from Appearance Studio and merged its inline/docked styles (`rate_limit_inline`, `rate_limit_docked`) into the unified **`Error State, Rate Limits & Stopped Run`** (`chatcn_error_state`) component defaulting to `beui_alert`.
  - Added a theme-consistent **`Retry`** action (with `Retrying…` spinner state, plus **`Switch model`** on 429 rate limits) across all 7 merged `Agent turn interrupted` styles, and updated `onRetryTurn` to retry from the failed user turn's parent event without stacking duplicate user bubbles.
- **Inline Message Bubble Editor — `Send` Button (`webui/src/components/ui/chatcn/message-edit.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/App.tsx`):**
  - Replaced the inline user message editor's `Save` button with a **`Send`** button (`submitLabel = "Send"`, allowing re-send of unchanged text as well) and wired `onEditBranch` directly to `sendMessage(text, parentId)` so editing and clicking **Send** (or pressing `Enter`) dispatches immediately.

## [0.1.192] - 2026-12-16

Aligned default permission mode to **`autonomous`** across SQLite session schemas, example configs, and MCP schemas, and delivered a comprehensive **P0 Security & Correctness Hardening** release across WebUI, SSRF/DNS-pinning, ExecPolicy, subagents, Landlock sandboxing, SQLite/Memory/Knowledge Graph, and `zenko-webkit` FFI safety.

### Changed
- **Autonomous Permission Default Alignment (`crates/zenko-memory/src/sqlite/mod.rs`, `crates/zenko-cli/src/mcp.rs`, `config/{zenko,execpolicy}.example.toml`):**
  - Updated the SQLite `sessions.permission_mode` column default, example configuration files, and `zenko_plan_approve` MCP schema enum ordering so `autonomous` is consistently the default permission mode everywhere.

### Security & Guardrails
- **WebUI Attachment Anti-XSS, Fail-Closed Auth, DNS-Rebinding & CSRF Defenses (`crates/zenko-webui/src/{lib.rs,api/{attachments,auth,mcp_lsp,mod,sessions,ui_models}.rs}`):**
  - Verified uploaded raster images via magic bytes (`detect_image_format`), forced `Content-Disposition: attachment` + `application/octet-stream` for active web types (`.svg`, `.html`, `.xml`, `.js`), enforced `Content-Security-Policy: sandbox; default-src 'none'` and `X-Content-Type-Options: nosniff`, and switched background-image serving to async `tokio::fs::read`.
  - Made `require_auth = true` fail closed (`401` + `WWW-Authenticate: Bearer realm="zenko"`) when `WEBUI_ADMIN_TOKEN` is missing or empty, set `; Secure` cookies behind `X-Forwarded-Proto: https`, blocked foreign `Host` headers on non-wildcard binds (`421`), rejected cross-site (`Sec-Fetch-Site: cross-site`) cookie-authenticated state-changing `/api/*` requests (`403`), and added `X-Frame-Options: DENY`, `Referrer-Policy`, COOP, and CORP security headers.
  - Added voice/OpenAI vault keys (`OPENAI_API_KEY`, `GROQ_API_KEY`, `SARVAM_API_KEY`, `DEEPGRAM_API_KEY`, `VOICE_CUSTOM_API_KEY`) to the MCP reserved vault denylist, and jailed + ExecPolicy-gated `POST /api/jobs` commands and workspaces.
- **Unified WHATWG URL Parsing, DNS-Pinning SSRF Resolver & CDP Hardening (`crates/zenko-core/src/{constants,redact}.rs`, `crates/zenko-tools/src/{web,web_search,browser_tool,git,skill_compile/mod,zcrawl/{mod,robots,resilience},zsearch/mod}.rs`, `crates/zenko-browser/src/{ssrf,lib}.rs`, `crates/zenko-gateways/src/telegram.rs`, `crates/zenko-runtime/src/telemetry.rs`):**
  - Standardized URL parsing on `url = "2.5"` to reject backslash authority confusion, userinfo spoofing, octal/hex/short IPs, AWS IMDSv6 (`fd00:ec2::254`), NAT64/SIIT/6to4/Teredo/IPv4-compat ranges, and cloud metadata hostnames (`metadata.goog`, `instance-data`), while enforcing atomic dial-time IP validation via `SsrfSafeResolver` across `WebFetchTool`, `zcrawl`, `ProxyClientPool`, `zsearch`, `web_search`, `browser_tool`, and `SkillCompileTool`.
  - Bounded HTTP response body reads (`read_bounded_response_bytes`), jailed local reads in `git` and `skill_compile`, switched browser storage writes to `write_owner_only_atomic`, expanded CDP denied methods and secret redaction coverage (longest-first secrets, PEM blocks, extended prefixes/headers, SSE telemetry scrubbing, and `.without_url()` on Telegram `reqwest::Error` logs).
- **ExecPolicy, Tool Alias Canonicalization, Subagent Clamping, LSP, MCP & Landlock Hardening (`crates/zenko-runtime/src/{policy,agents,host_launch,runtime/{turn,bridges}}.rs`, `crates/zenko-tools/src/{lsp,mcp_security,sandbox,pty}.rs`):**
  - Canonicalized tool name aliases before argument coercion, permission/phase checks, and batch execution.
  - Extended ExecPolicy to inspect `pty_action` input writes, enforce dangerous-command checks under `Strict` + `always_allowed`, split `(` `)` `{` `}` segments, strip shell control keywords, inspect `env -S`/`eval`/`source`/`.`, fail closed past recursion depth 4, and flag `$'...'`, `$IFS`, `<(...)`, and `>(...)` evasion syntax.
  - Clamped all read-only subagent roles (including built-in `explorer`/`architect`) to `PermissionMode::Plan` and preserved persisted permissions across `resume_subagent`.
  - Sanitized child environments and reaped detached GUI children in `host_launch`, sanitized LSP environments + fixed same-offset insertion order and `Rename` error propagation, removed `$CARGO_HOME`/`~/.cargo` from default Landlock writable roots with fail-closed enforcement, and made MCP schema scanning/sanitization/TP4 fingerprinting fail closed past nesting/node caps.

### Fixed
- **SQLite, Memory, Knowledge Graph & Skill Security Gates (`crates/zenko-memory/src/{brain,knowledge_graph,packs,snapshot,sqlite/{memories,research_vault,sessions,web_research}}.rs`):**
  - Fixed 5-column `bm25(web_research_fts, 0.0, 0.0, 3.0, 2.0, 1.0)` argument count and replaced raw transaction batches with RAII `rusqlite::Transaction`.
  - Hydrated `category` and `owner_scope` across all `memory_entries` queries, resolved the col-14 `vec_blob` collision (shifted to col 16), and kept `category`/`owner_scope` synced on `kind` updates.
  - Stripped `[[...]]` brackets/aliases/anchors when resolving Brain wikilink edges in the Knowledge Graph, retained newest timeline entries past `BRAIN_MAX_TIMELINE_ENTRIES`, deduplicated `research_vault` chunk indices, and added a cycle guard to `find_latest_leaf`.
  - Validated skill subfile path components against symlinks prior to `create_dir_all`, enforced `enforce_skill_security_gate` across subfile writes, `toggle_skill(enabled=true)`, and `rollback_skill_guarded`, and restored pre-existing user skills instead of deleting them on failed capability pack imports.
- **`zenko-webkit` FFI ABI, Re-Entrancy & Lifetime Safety (`crates/zenko-webkit/src/{ffi,engine}.rs`):**
  - Fixed C-variadic FFI ABI signatures (`g_object_set`, `g_object_new`, `webkit_website_data_manager_new`) and `GdkEventKey.is_modifier` bitfield layout (`u8` at offset 51, `size_of == 56`).
  - Made `on_idle_dispatch` re-entrancy-safe via `try_borrow_mut()` returning `G_SOURCE_CONTINUE` during nested `gtk_main_iteration_do(0)`.
  - Upgraded `NavWaiter` and `EnterFallbackCtx` timers to `g_timeout_add_full` with `GDestroyNotify` and balanced `g_object_ref`/`g_object_unref` + live-tab guards to eliminate per-navigation leaks and closed-tab UAFs.

## [0.1.191] - 2026-12-16

Added **Copy Session ID** (`I` shortcut + clipboard fallback + toast confirmation) to the left sidebar per-chat `...` menu, and expanded **Themes & Colors** with **11 iconic editor themes** — **Tokyo Night** (enkia), **Aura Theme** (Dalton Menezes), **Dobri Next** (sldobri), **Deepdark Material** (Nimda), **Lunar Pink** (Nícolas D. Schmidt), **Light Pink** (mgwg), **Spirited Away** (Maxfield Walker), **Celestial** (Varun A P), **Vesper** (Rauno Freiberg), **Houston** (Astro), and **Ubuntu** (Thiago Lúcio Bittencourt) — each crafted with **both Dark and Light 60/30/10 palettes**, subtle creator attribution, and one-click Dark/Light switches directly on every theme card.

### Added & Improved
- **Left Sidebar Per-Chat Menu — Copy Session ID (`webui/src/components/chat/{SidebarChatExplorer,Sidebar}.tsx`, `webui/src/App.tsx`):**
  - Added a `Copy Session ID` item (`data-action="copy-session-id"`, `Copy` icon, `I` keyboard shortcut) to the portaled per-chat three-dots (`...`) action menu across all sidebar frame styles (`flush_border`, `responsive_sidebar`, `motion_brew_nav`).
  - Copies the full session UUID via `navigator.clipboard.writeText` with an automatic non-secure HTTP `textarea` fallback, clamps floating menu height cleanly near the viewport bottom, and displays a toast confirmation (`Copied session ID (...)`).
- **11 Editor Themes with Full Dark & Light Mode Palettes (`crates/zenko-core/src/ui.rs`, `webui/src/lib/types.ts`, `webui/src/components/ui/ThemeSelector.tsx`, `webui/src/components/views/AppearanceStudio.tsx`):**
  - Expanded `THEME_FAMILIES` from 8 to 19 declarative theme families, adding `tokyo_night`, `aura_theme`, `dobri_next`, `deepdark_material`, `lunar_pink`, `light_pink`, `spirited_away`, `celestial`, `vesper`, `houston`, and `ubuntu_vscode`, with authentic Dark palettes and matching Light counterparts (and a dedicated Dark companion for Light Pink) adhering strictly to Zenko's 60/30/10 contrast system.
  - Added creator attribution (`author`) on `ThemePresetMeta`, subtle `by <author>` subtitles and monochrome per-card Dark (`Moon`) / Light (`Sun`) quick-apply controls on `ThemeSelector`, plus a segmented `Dark | Light` mode switch in Appearance Studio's Themes & Colors header.
  - Added Rust unit test `all_theme_families_define_distinct_dark_and_light_swatches` verifying hex validity, unique IDs, distinct Dark/Light backgrounds, and `preset_with_mode` roundtrips across all 19 theme families.

## [0.1.190] - 2026-12-16

Added **Thoughts Live Visibility** controls (`Show While Thinking → Auto-Hide`, `Always Hide (Collapsed)`, `Always Show (Expanded)`) inside Appearance Studio's **Thinking Style**; added the smooth downward fade shadow directly underneath the pinned **Interleaved Trace** `Thinking ...` live state header & auto-scroll viewport (matching Appearance Studio's `Search...` scroll fade); fixed the blank **Text-to-Speech (TTS)** and **Speech-to-Text (STT)** Settings pages caused by `/api/voice/config` blocking on the shared native inference mutex and expanded both panels with complete **Local / Free** + **Online Cloud API** provider, model, voice, and encrypted **OpenAI / Groq / Deepgram / Sarvam** Vault key configurations; dramatically sped up **Built-in Pure-Rust Candle Whisper STT** (**4,685 ms → 742 ms cold / ~350 ms warm** with zero accuracy loss and zero runaway hallucination loops); and promoted the user's current live theme & component styles into Zenko's canonical defaults.

### Added, Changed & Fixed
- **Thoughts Live Visibility Option (`webui/src/components/chat/{AgentResponseFlow,ChatStream}.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/aicss/AiCssKit.tsx`, `webui/src/components/kokonutui/ai-extended.tsx`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`):**
  - Added `components.chat_page.chatcn_reasoning_live_visibility` (`auto_collapse`, `always_hide`, `always_show`) to Appearance Studio -> **Thinking Style** (`chatcn_reasoning`) with live preview badge and full wiring across Interleaved Trace (`ThoughtTreeRow`), Vertical Stream (`VerticalReasoningStream`), `TransitionsReasoningStream`, `AiCssThinkingReasoning`, `KokonutReasoning`, and `BeuiAgentActivity`.
  - Users can now keep `Thought process` cleanly collapsed even while the agent is actively thinking (`always_hide`), auto-expand while thinking and fold when finished (`auto_collapse`, default), or keep thoughts expanded (`always_show`) — with manual click-to-toggle always available.
- **Interleaved Trace Soft Bottom Fade Shadow (`webui/src/components/chat/{ChatStream,AgentResponseFlow}.tsx`):**
  - Added a downward theme-background fade skirt (`data-slot="live-interleaved-header-shadow"`) directly underneath the sticky live `Thinking ...` (`LiveInterleavedHeaderRow`) header plus a responsive top scroll-fade shadow (`data-slot="interleaved-top-scroll-shadow"`) and 22px feather mask inside `InterleavedAutoScrollViewport`, matching Appearance Studio's soft fade beneath `Search... (/)`.
- **Complete TTS & STT Settings Panels + Online Cloud Providers, Models, Voices & OpenAI Vault Key (`webui/src/lib/voice.ts`, `webui/src/components/views/{TtsSettingsPanel,SttSettingsPanel}.tsx`, `crates/zenko-webui/src/api/voice.rs`, `crates/zenko-providers/src/voice.rs`):**
  - Eliminated the silent blank-panel failure mode by hydrating both panels immediately from declarative fallback catalogs (`DEFAULT_TTS_PROVIDERS`, `DEFAULT_STT_PROVIDERS`, `DEFAULT_EDGE_VOICES`, `DEFAULT_KOKORO_VOICES`, `DEFAULT_LOCAL_VOICE_MODELS`) and showing a clean theme-matched `Retry Sync` banner on daemon hiccups.
  - Organized providers cleanly into **Local & Free Engines** and **Online Cloud API Providers & Custom Endpoint**, adding **Online Model** pickers, provider-specific **Voice / Speaker** selectors, **Tamil Voice + Auto-Detect Tamil** controls, and encrypted **OpenAI API Key** Vault support (`openai_api_key` -> `VAULT_KEY_OPENAI`) alongside Groq, Deepgram, Sarvam, and Custom Endpoint.
  - Wired `crates/zenko-providers/src/voice.rs` so OpenAI (`gpt-4o-mini-tts`/`tts-1`/`tts-1-hd`, `gpt-4o-mini-transcribe`/`gpt-4o-transcribe`/`whisper-1`), Groq (`whisper-large-v3-turbo`/`whisper-large-v3`/`distil-whisper-large-v3-en`), Deepgram (`aura-2-*`, `nova-3`/`nova-2`), and Sarvam (`bulbul:v2`/`v1`, `saarika:v2.5`/`saaras:v2`) all honor user-selected online models and voices cleanly.
- **6.3× Faster Pure-Rust Candle Whisper STT & Lock-Free `/api/voice/config` (`crates/zenko-providers/src/native_voice.rs`, `crates/zenko-core/src/constants.rs`, `Cargo.toml`, `scripts/build.sh`):**
  - Decoupled `tts_cache_cell()`, `stt_cache_cell()`, and non-blocking `status_snapshot_cell()` so `GET /api/voice/config` and `native_voice_status()` always respond in `< 1 ms` and never block on in-flight STT/TTS inference (fixing the 754s config hang during active STT runs).
  - Replaced Candle's 30-second zero-padded recursive Vec-allocating FFT with a pure-Rust zero-alloc-per-frame **16 × 25 Cooley-Tukey FFT** (`compute_whisper_mel_fast`, verified `< 1e-3` parity against Candle's reference mel), sparse non-zero mel filter spans, **RMS silence trimming** (`trim_pcm_silence`), and **compact `audio_ctx` framing** (`compact_whisper_mel_frames`, 448 frames vs 3,000 frames for short dictations).
  - Fixed Step-0 `no_speech_prob` slicing to project a single prompt token (3× less vocab matmul) with immediate early exit (`> 0.88`), added **duration-proportional decode token caps** + a **1–12 token N-gram repetition loop breaker** (`detect_ngram_repeat_trim`) to prevent runaway multi-minute hallucination loops, raised warm idle cache default to `300s` (5 min), removed 3 stale `rustfft` Cargo profile warnings, and enabled `--llvm` on runnable `just build`/`just dev`/`just release` Forge builds (`ZENKO_BUILD_LLVM=1`) for full SIMD/AVX2 Whisper & Kokoro speed (**4,685 ms → 742 ms cold on `whisper-tiny-en-q4` & `q8`**).
- **User's Live Theme & Styles Promoted to Canonical Zenko Defaults (`crates/zenko-core/src/ui.rs`, `webui/src/lib/{api,zenko-styles}.ts`, `webui/src/components/views/AppearanceStudio.tsx`):**
  - Synced `ChatPageSlotConfig::default()`, `DEFAULT_COMPONENT_SLOTS`, `SIGNATURE_COMPONENT_CHROME`, and the default `Zenko Signature` flavor 1:1 with the user's current live workspace styling (`interleaved` mode, `arrow_up` send icon, `beui_agent_activity` reasoning stream, `minimal` Worked For thoughts box, `custom` `#ea5829` composer focus border, `accent_thin` 3px chat scrollbar with `heroui_scroll_shadow`, `accent_edge` chat tooltips, `chevron_down` scroll-to-bottom icon, and FabricKit/Effort chrome overrides).

## [0.1.189] - 2026-12-16

Split **FabricKit More Menu & 3-Dots** into two clean independent Appearance Studio components (**FabricKit 3-Dots Trigger** and **FabricKit More Menu**) and expanded both the **3-Dots Trigger** and **Send Button** with themed **Icons**, **ASCII**, and **Kaomoji** variants; rebuilt **Breeze Dot Slider** into the authentic **3-row × 36-column LED dot-matrix capsule bar** while removing **UIStacks Effort Heat**; renamed **Inbuilt Zenko Styles** to **Inbuilt Zenko Flavors** (expanded to 11 curated flavors that strictly preserve the user's active theme colors and dark/light mode); fixed **Dashboard** right-edge overlap under the floating vertical dock; added silky-smooth **Temporary / Incognito Chat** canvas, veil, floating pill & empty-state transitions; and fixed **Prompt Input Shell** variants (`breeze_glow_prompt`, `mvpblocks_v0_chat`, `floating`, `tweenly_ai_input`, `easyui_prompt_input`, `beui_prompt_input`, `uistacks_docked`, `motion_brew_prompt`, `beui_pro_input`) that were previously masked by default `prompt_input` component chrome overrides.

### Added, Changed & Fixed
- **Separated FabricKit 3-Dots Trigger & More Menu + Icons, ASCII & Kaomoji Variants (`webui/src/components/chat/FabricKitMoreMenu.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`):**
  - Split `prompt_fabrickit_more` into two dedicated Studio components (`prompt_fabrickit_more_trigger` and `prompt_fabrickit_more_menu`), each with its own focused preview and single Border, Corner Radius & Background panel.
  - Added 9 new trigger variants alongside the 5 dot grips: Icons (`icon_sliders`, `icon_sparkles`, `icon_command`), ASCII (`[::]`, `[≡]`, `^··`), and Kaomoji (`(･ω･)`, `(•‿•)`, `ฅ^•ﻌ•^ฅ`), exporting themed `Command` and `WandSparkles` in `themed-lucide.tsx`.
- **Expanded Send Button Variants — Icons, ASCII & Kaomoji (`webui/src/components/ui/chatcn/send-button.tsx`, `crates/zenko-core/src/studio_schema/mod.rs`):**
  - Added 9 new Send Button options: Icons (`rocket`, `wand`), ASCII (`↑`, `>>`, `↵`, `>_`), and Kaomoji (`(ﾉ´ヮ`)ﾉ`, `(•̀ᴗ•́)و`, `(★‿★)`), with clean auto-width sizing so multi-character glyphs never clip while preserving the cross-fading Stop/Spinner morph.
- **3-Row LED Dot Matrix Breeze Dot Slider & Removal of UIStacks Effort Heat (`webui/src/components/chat/{EffortSliders,ThinkingControl}.tsx`, `crates/zenko-core/src/studio_schema/mod.rs`):**
  - Rebuilt `BreezeDotEffortSlider` into a crisp 3-row × 36-column rounded-square LED dot-matrix capsule lit in Zenko's global theme accent with deterministic per-cell luminosity texture, drag/click/keyboard tracking, and clickable `Auto / Fast / Balanced / Deep / Max` stop labels below.
  - Removed `uistacks_effort_heat` from Reasoning Effort options while keeping a graceful fallback to `breeze_dot_slider` for existing saved configs.
- **Inbuilt Zenko Flavors — Theme-Color Preserving & Expanded to 11 Flavors (`webui/src/lib/zenko-styles.ts`, `webui/src/components/views/AppearanceStudio.tsx`):**
  - Renamed **Inbuilt Zenko Styles** → **Inbuilt Zenko Flavors** across Appearance Studio navigation, headers, badges, and toasts.
  - Updated `applyZenkoFlavor()` so switching flavors strictly preserves the user's active `preset_id`, `mode`, and `colors` palette — only applying structural components, composer shells, typography, motion, skins, and graph styles.
  - Expanded from 6 to 11 distinct flavors (`Zenko Signature`, `Breeze Luminous`, `v0 Minimal Studio`, `Editorial Reading`, `Tactical Terminal`, `Paper Atelier`, `Frosted Flow`, `Kinetic Craft`, `Cyber Circuit`, `Kaomoji Atelier`, and `Ultra-Minimal Zen`).
- **Dashboard Floating Dock Clearance (`webui/src/components/views/DashboardView.tsx`):**
  - Fixed responsive Tailwind padding (`pl-5 pr-20 sm:pl-8 sm:pr-24 lg:pl-10 lg:pr-24`) where `sm:px-8` / `lg:px-10` previously overrode `pr-20` and let the floating vertical dock overlap the `Refresh` button and right edge of Dashboard cards.
- **Smooth Temporary / Incognito Chat Toggle Animation (`webui/src/App.tsx`, `webui/src/components/chat/{FloatingModeMenu,ChatStream}.tsx`, `webui/src/index.css`):**
  - Added base `.zenko-chat-bg` 420ms cubic-bezier color transitions, animated `AnimatePresence` ambient Incognito veil & background-skin cross-fade, spring-animated `FloatingModeMenu` pill + radial tint entry/exit, and smooth blurred `EmptyState` transition on toggle.
- **Fixed Prompt Input Shell Variants Masked by Default Chrome (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/views/AppearanceStudio.tsx`, `webui/src/lib/zenko-styles.ts`, `crates/zenko-core/src/ui.rs`):**
  - Removed forced `prompt_input` overrides from default signature chrome (moving FabricKit's default glass shell directly into its variant class) and cleared stale `component_chrome.prompt_input` entries whenever the user switches `chatcn_composer_variant` in Appearance Studio.
  - Enhanced structural visual differentiation across `breeze_glow_prompt` (ambient breathing theme-accent glow aura + top luminous rim), `mvpblocks_v0_chat` (recessed toolbar strip + square submit), `floating` (frosted glass capsule), `tweenly_ai_input`, `easyui_prompt_input` (`>_` prompt cue + mono bar), `beui_prompt_input`, `uistacks_docked`, `motion_brew_prompt` (double-bezel recessed well), and `beui_pro_input`.

## [0.1.188] - 2026-12-16

Streamlined **FabricKit Minimal + More Menu** by removing duplicated Model, Attach, Voice, and Context Meter items from the 3-dots popover and adding an independent **FabricKit More Menu & 3-Dots** customizer, fixed live thinking clipping in **Interleaved Trace** auto-scroll (now guarantees >= 3 crisp visible lines) and borderless styling on **Vertical Stream Agent Activity Box**, separated **Chat Background Skins & Wallpaper** into its own Appearance Studio component with 19 new **React Bits** (13) and **Breeze** (6) animated skins, added **Breeze Dot Slider** (removing ChatCN Effort Dial), **Breeze Glow Prompt**, **MVPBlocks v0 Chat**, **Breeze Murmur**, **7 Breeze Greeting Text Animations**, and the exact **OrbUI Context Meter** (`ContextMeter` + `AnimatedNumber`).

### Added, Changed & Fixed
- **FabricKit Lean More Menu & Independent Customizer (`webui/src/components/chat/FabricKitMoreMenu.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`):**
  - Removed duplicate Model, Attach & Workspace, Voice Dictation, and Context Meter rows from the 3-dots More Menu popover (keeping Permission Mode, ZMode, and Stop Run).
  - Added dedicated `prompt_fabrickit_more` customization in Appearance Studio with 5 trigger styles (`corner_dots`, `minimal_pill`, `soft_circle`, `vertical_dots`, `accent_chip`), 3 menu layouts (`clean_stack`, `compact_cards`, `segmented_drawer`), and independent Border, Corner Radius & Background controls for both trigger and popover.
- **Interleaved Trace >= 3-Line Live Thinking Visibility & Vertical Activity Box Borderless Fix (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`):**
  - Upgraded `InterleavedAutoScrollViewport` with content-length-aware `watchKey` + `ResizeObserver` bottom-pinning, generous 284px scroll viewport with bottom breathing padding, and a `68px` streaming floor on `TransitionsReasoningStream` so live thinking always displays at least 3 full lines cleanly.
  - Wired `worked_for_activity` chrome (`zchrome-worked_for_activity`) directly onto `VerticalToolsStream` and stripped default border classes when `border: "none"` is selected so borderless Vertical Stream Agent Activity Box renders cleanly without borders.
- **Separated Chat Background Skins & 19 React Bits / Breeze Skins (`webui/src/components/chat/skins/{ReactBitsSkinsCanvas,BreezeSkinsLayer}.tsx`, `webui/src/components/chat/ChatBackgroundSkin.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`):**
  - Split `Chat Background Skins & Wallpaper` (`chatcn_background_skins`) out from `Chat Canvas & Column` (`chatcn_canvas_layout`) in Appearance Studio.
  - Replaced the previous skins with 13 theme-tokenized **React Bits** Canvas2D skins (`GradientASCII`, `Topography`, `LightTunnel`, `Scanner`, `Antigravity`, `PixelBlast`, `ColorBends`, `Particles`, `PixelSnow`, `Lightning`, `Galaxy`, `Dither`, `LetterGlitch`) and 6 **Breeze** atmospheric skins (`Waves`, `Lagoon`, `Smoke`, `Silk`, `Sky`, `Afterglow`), alongside Custom Image wallpaper uploads and graceful legacy skin migration.
- **Breeze Dot Slider, Glow Prompt, MVPBlocks v0 Chat, Murmur & 7 Breeze Greeting Animations (`webui/src/components/chat/{EffortSliders,ThinkingControl,VoiceMicButton}.tsx`, `webui/src/components/breeze/GreetingTextAnimations.tsx`, `webui/src/components/ui/chatcn/empty-state.tsx`):**
  - Added `@breeze/dot-slider` (`breeze_dot_slider`) with Auto / Fast / Balanced / Deep / Max labels underneath and removed `chatcn_effort_dial`.
  - Added `@breeze/glow-prompt` (`breeze_glow_prompt`) and `mvpblocks/v0-chat` (`mvpblocks_v0_chat`) composer shell variants, plus `@breeze/murmur` (`breeze_murmur`) acoustic voice dictation recorder.
  - Added 7 kinetic Breeze greeting text animations (`breeze_shapeshift`, `breeze_swarm`, `breeze_blur_reveal`, `breeze_blueprint`, `breeze_resolve`, `breeze_roll_reveal`, `breeze_typewriter`) wired live in Empty State and Appearance Studio.
- **Exact OrbUI Context Meter (`webui/src/lib/motion.tsx`, `webui/src/components/orbui/{animated-number,context-meter}.tsx`, `webui/src/components/chat/ContextMeterControl.tsx`, `webui/src/index.css`):**
  - Added OrbUI `AnimatedNumber` (rolling tabular-nums digits) and `ContextMeter` (spring-animated SVG ring with warning/danger thresholds) using pure CSS design-system tokens mapped onto Zenko's global theme variables, wired into both Context Meter Trigger and Context Meter Menu (`orbui_context_meter`).

## [0.1.187] - 2026-12-15

Upgraded **Knowledge Graph** and **Dashboard** to dedicated full-screen pages, split **Appearance Studio → Global Theme** into 4 clean pages (**Inbuilt Zenko Styles**, **Themes & Colors**, **Fonts**, and **Icons**), completed the **FabricKit Minimal + More Menu** composer with inline Attach, Model Picker, Context Meter, Voice Mic, and Send/Enter controls alongside its bottom-right 3-dot More trigger, added **Hover-Expand Icon Triggers** and new minimal trigger variants for Model Picker, Permission Mode, and ZMode, fixed the Knowledge Graph hover card covering node badges and streamlined the HUD, added 8 Odysseus-inspired animated **Chat Background Skins** plus local custom wallpaper uploads, and added **7 Empty State Subtitle Variants** paired with live AI persona greeting (`GET /api/chat/greeting` + `chat_greeting` tool).

### Added, Changed & Fixed
- **Full-Screen Knowledge Graph & Dashboard (`webui/src/App.tsx`, `webui/src/components/views/{DashboardView,KnowledgeGraphView}.tsx`):**
  - Hid the left chat session sidebar on `graph` and `telemetry` views to match Appearance Studio's full-canvas workspace, expanded Dashboard to fluid `max-w-[1680px]` width, and added a clean `← Chat` back button on both pages.
- **Separated Global Theme Pages in Appearance Studio (`webui/src/components/views/AppearanceStudio.tsx`):**
  - Split `Global Theme` into 4 dedicated left-nav pages (`Inbuilt Zenko Styles`, `Themes & Colors`, `Fonts`, and `Icons`) with focused search hits, Next/Prev stepping, and per-section reset.
- **Knowledge Graph Hover Card Placement & Minimal HUD (`webui/src/components/graph/GraphCanvas.tsx`, `webui/src/components/views/KnowledgeGraphView.tsx`):**
  - Anchored the hover inspection card cleanly above the hovered node's screen center (automatically flipping below the node's pill nameplate with clearance near the top edge) so it never hides the node badge.
  - Streamlined the HUD into non-overlapping minimal corners: Top-Left (`←`, expanding Search, `Display` popover with Scope & Layout inside), Top-Center 4-style switcher, Top-Right compact stats + `+ Concept` + refresh, Bottom-Left collapsible `Domains` legend pill, and Bottom-Right floating Zoom/Export dock (removing the colliding bottom-center hint bar).
- **Complete FabricKit Minimal Composer & Hover-Expand Icon Triggers (`webui/src/components/chat/{PromptComposer,ModelPicker,ZModeControl}.tsx`, `webui/src/components/ui/chatcn/permission-mode.tsx`, `webui/src/index.css`, `webui/src/lib/variant-styles.ts`):**
  - Added inline Attach Files, full Model Selection (`ModelPicker`), Context Meter, Voice Dictation, and Send/Enter button along the clean FabricKit minimal bottom strip right beside the bottom-right 3-dot corner More Menu trigger.
  - Added `Trigger Display Mode` (`full`, `icon_hover_expand`, `icon_only`) across **Model Picker**, **Permission Mode**, and **ZMode** — showing only the icon at rest in `icon_hover_expand` and smoothly revealing the full clickable button on hover/focus/open — plus new minimal trigger variants (`glass_pill`, `mono_tag`, `soft_dot`, `icon_circle`, `glass_chip`, `soft_pill`, `minimal_dot`, `icon_capsule`, `dot_badge`).
- **Odysseus-Inspired Chat Background Skins & Local Image Wallpaper (`webui/src/components/chat/ChatBackgroundSkin.tsx`, `webui/src/index.css`, `webui/src/components/views/AppearanceStudio.tsx`, `crates/zenko-webui/src/api/ui_models.rs`, `crates/zenko-webui/src/lib.rs`):**
  - Added 8 GPU-light, theme-token-tinted animated chat background skins (`odysseus_nebula`, `aurora_silk`, `starlight_drift`, `mesh_breathe`, `topo_contours`, `ember_bokeh`, `mono_grain`, `horizon_wave`) plus `custom_image` wallpaper mode with Opacity, Blur, Contrast Scrim, and Motion Speed controls.
  - Added `POST /api/ui/background-image` (6 MB cap, strict PNG/JPEG/WebP/GIF/AVIF magic-byte validation, persisted to `<data_dir>/ui_backgrounds/`) and `GET /api/ui/background-image/{filename}` with inline device upload, preview, URL paste, and clear controls in Appearance Studio.
- **Customizable Empty State Subtitles & Live AI Persona Greeting (`crates/zenko-memory/src/greeting.rs`, `crates/zenko-tools/src/ui_greeting_tool.rs`, `crates/zenko-webui/src/api/ui_models.rs`, `webui/src/components/ui/chatcn/empty-state.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/App.tsx`):**
  - Added 7 customizable subtitle styles (`classic`, `persona_dynamic`, `minimal_mono`, `status_pill`, `editorial_italic`, `rotating_hints`, `hidden`), `persona_adaptive` greeting mode, and an `empty_greeting_allow_agent` toggle.
  - Exposed `GET /api/chat/greeting` (deterministically deriving personalized greetings from `USER.md`, `SOUL.md`, active UI profile, and recent projects/sessions) and registered the deferred `chat_greeting` AI tool so Zenko's agent can personalize the user's greeting and subtitle whenever appropriate.

## [0.1.186] - 2026-12-15

Promoted the user's active **Pure OLED** Signature theme and component configuration as Zenko's canonical default, introduced 6 one-click **Inbuilt Zenko Styles** in Appearance Studio, fixed clipped custom Color Pickers with viewport-clamped portals, unified Toast placement and top-edge visibility across every toast renderer, removed the horizontal center line inside the chat composer, redesigned **FabricKit Minimal + More Menu** into a pure minimal rounded textarea with a bottom-right 3-dot corner trigger, and upgraded the **Knowledge Graph** to hover-only animated connected labels with 4 selectable visual styles.

### Added, Changed & Fixed
- **Canonical Zenko Signature Defaults & Inbuilt Zenko Styles (`crates/zenko-core/src/{constants,ui}.rs`, `webui/src/lib/{types,api,zenko-styles}.ts`, `webui/src/components/views/AppearanceStudio.tsx`):**
  - Promoted the user's live `pure_oled` (`#ff5a26`, `obel_mono` + `jetbrains`, `itshover`, `vertical_stream`, `fabrickit_textarea`, `inline_aui_merged`, `rareui_animated_icon`, `beui_reasoning_cascade`, `beui_agent_activity`, `beui_meter`, `kokonut_dithered`, `libraries_border_beam`, `easeui_bubble`, `editorial_warm`, `aui_data_table`, `aimran_copy_command`, `uistacks_citation`, `motion_brew_nav`, `glass_pill`, `beui_toast_stack` + `SIGNATURE_COMPONENT_CHROME`) as Zenko's default configuration across Rust core, CLI setup, and WebUI.
  - Added 6 curated full-workspace **Inbuilt Zenko Styles** (`zenko_signature`, `obsidian_editorial`, `tactical_terminal`, `warm_atelier`, `arctic_flow`, `monochrome_zen`) selectable in one click at the top of Appearance Studio while keeping every component 100% customizable afterwards.
- **Unclipped Portaled Color Picker (`webui/src/components/motion/color-picker.tsx`):**
  - Portaled `ColorPickerContent` into `document.body` (`z-[600]`) with live viewport-clamped `position: fixed` placement, automatic top/bottom flipping, and scroll/resize reflow so custom color panels are never clipped by `overflow-hidden` Studio cards.
- **Unified Toast Placement & Top-Edge Visibility (`webui/src/App.tsx`, `webui/src/components/beui-kit/components/motion/animated-toast-stack.tsx`, `webui/src/components/easeui/toast.tsx`, `webui/src/components/views/BeuiFoundationPreviews.tsx`):**
  - Wired all toast stacks (`beui_toast_stack`, `spectrum_toast_stack`, `easeui_toast`, default/custom) to strictly honor `ui.surface.toast_position` at `z-[550]` with safe viewport insets (`top-5`/`bottom-5`/`left-5`/`right-5`, `max-w-[calc(100vw-2.5rem)]`) and fixed `BeuiAnimatedToastStack` props (`fixed`, `position`, `status`) so top-center/top-left/top-right toasts render fully unclipped.
- **Borderless Chatbox Center + FabricKit Minimal Corner-Dot Redesign (`webui/src/components/ui/chatcn/prompt-input.tsx`, `webui/src/components/chat/PromptComposer.tsx`):**
  - Removed the `border-t` horizontal center divider from `PromptInputToolbar` across composer variants.
  - Redesigned `fabrickit_textarea` to remove the bottom toolbar entirely and place only a subtle 3-dot triangular corner trigger (`fabrickit-corner-dock`) at the bottom-right corner of the minimal rounded textarea, opening a themed More Menu popover with Model & Effort, Attach & Live Workspace Search, Voice Dictation, Permission Mode, ZMode, Context Meter, and Send/Stop controls.
- **Knowledge Graph Hover-Connected Labels & 4 Visual Styles (`webui/src/components/graph/GraphCanvas.tsx`, `webui/src/components/views/{KnowledgeGraphView,StudioPreviews}.tsx`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`):**
  - Defaulted `label_mode` to `hover_connected` so resting graph nodes stay clutter-free and hovering/selecting any node smoothly animates connected neighbor halos, energized edges, and crisp pill nameplates for only the hovered node and its direct connections.
  - Added 4 Knowledge Graph visual styles (`universe` Cosmic Universe, `flowchart` Graph Flowchart, `obsidian` Obsidian Minimal, and `neural_circuit` Neural Circuit) selectable both live in the Knowledge Graph HUD and inside Appearance Studio.

## [0.1.185] - 2026-12-15

Fixed the chat composer corner gap in floating blur + ambient elevation shadow with a seamless 360° corner-to-corner feathered halo and diagonal corner shadows, separated **Tool Header Output & Status** (`chatcn_tool_status`) into its own independent Appearance Studio customization component, and added React Bits Micro (`CallChip`, `StatusMark`, and `ContextMeter`) across Tool Headers, Trailing Tool Status, Context Meter Trigger, and Context Meter Menu.

### Fixed & Added
- **Seamless 360° Corner + Edge Composer Blur & Shadow (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/index.css`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Replaced the 4 disconnected edge strips (which left all 4 corner quadrants uncovered) with a single continuous 360° rounded-rect outer halo (`composer-halo-blur`, `composer-halo-veil`, `composer-halo-shadow`) masked via 2D intersected feathered gradients (`mask-composite: intersect` / `-webkit-mask-composite: source-in`) so backdrop blur, theme `--bg` veil fade, and ambient shadow flow continuously around every edge and every rounded corner with zero seams.
  - Enhanced `.zenko-composer-float-shadow` (`soft`, `deep`, `subtle`, `crisp`) with omnidirectional ambient bloom and all 4 diagonal corner shadows (`-14px -14px`, `14px -14px`, `-14px 16px`, `14px 16px`), plus end-feathered directional edge accents.
- **Separated Tool Header Output & Status (`webui/src/components/chat/ToolHeaderStatus.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`):**
  - Split the trailing right-side status & latency readout (`412ms ✓`) into its own dedicated Appearance Studio entry (**Tool Header Output & Status** / `chatcn_tool_status`) right below **Tool Header**, with `chatcn_tool_status_style` (9 styles: `duration_check`, `reactbits_status_mark`, `reactbits_call_chip`, `chatcn_run_status`, `chatcn_run_status_plain`, `status_pill`, `dot_duration`, `duration_only`, `hidden`), `chatcn_tool_status_show_duration`, and independent Border / Corner Radius / Background chrome (`component_chrome.tool_status`).
  - Wired `<ToolHeaderStatusIndicator>` across all Tool Header rows in `ToolTreeRow` and Studio previews so any Tool Header style combines freely with any trailing status indicator.
- **React Bits Micro Kit (`webui/src/components/reactbits/ReactBitsMicroKit.tsx`, `webui/src/components/chat/ContextMeterControl.tsx`, `webui/src/index.css`):**
  - Added **`ReactBitsStatusMark`** (`@react-bits/StatusMark-TS-TW`) circular morphing SVG status glyph (dashed idle ring → spinning progress arc → drawn checkmark / error cross, respecting `prefers-reduced-motion`).
  - Added **`ReactBitsCallChip`** (`@react-bits/CallChip-TS-TW`) inline tool-call chip with live horizontal fill-wipe, tabular millisecond timer, accent completion wash, and error shake + retry cue — wired as both a Tool Header style (`reactbits_call_chip`) and a compact trailing pill status style.
  - Added **`ReactBitsContextMeterTrigger`** & **`ReactBitsContextMeterMenu`** (`@react-bits/ContextMeter-TS-TW`) precision instrument context gauge (8-tick graduated micro-bar + tabular `%`) and portaled breakdown menu (pressure badge, 20-notch graduated ruler track, segmented occupancy rows, and headroom footer) wired independently into both **Context Meter Trigger** and **Context Meter Menu** (`reactbits_context_meter`).

## [0.1.184] - 2026-12-15

Integrated **[Forge](https://github.com/0xtlt/forge)** (`0xtlt/forge` zero-LLVM Rust backend & content-addressed shared build store) as Zenko's default Cargo driver with transparent fallback to standard `cargo`.

### Added & Changed
- **Forge-Powered Build Driver (`scripts/build.sh`, `scripts/cargo_pretty.py`, `justfile`, `onpkg.json`):**
  - Auto-selects `forge` (discovering `PATH` and `${FORGE_HOME:-~/.forge}/bin/forge`) with automatic `cargo` fallback, controllable via `ZENKO_CARGO_DRIVER=auto|forge|cargo`.
  - Updated `scripts/cargo_pretty.py` to spawn the active resolved driver (`ZENKO_CARGO_BIN` / auto-detected `forge`), show `forge ...` in interactive TTY status headers, and pass `--fast` straight through to Forge's parallel process-isolated runner.
  - Added Forge-native recipes to `justfile` and `scripts/build.sh`: `just test-fast` (`forge test --fast --workspace`), `just watch`, `just timings`, `just audit`, `just bloat`, `just forge-doctor`, and `just forge-store`.
  - Updated `prune_test_binaries()` to also prune compiled `zenko_*` test executables inside Forge/Cargo 1.100+ `target/debug/build/zenko-*/<hash>/out/` directories, and extended `just disk` to display the active driver and `~/.forge/store/` size.
- **First-Class Forge Support Inside Zenko Runtime & Core (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/quality_hooks.rs`, `crates/zenko-runtime/src/read_less/command_shapers.rs`):**
  - Preserved `FORGE_HOME`, `FORGE_STORE`, `FORGE_BACKEND`, `FORGE_POWER`, and `ZENKO_CARGO_DRIVER` in `SAFE_SHELL_ENV_KEYS` and added read-only/verification `forge` subcommands (`forge check`, `forge test`, `forge build`, `forge doctor`, `forge du`, `forge store status`, `forge audit`, `forge unused`, `forge outdated`) to `DEFAULT_ALLOWED_SHELL_PREFIXES`.
  - Upgraded `post_edit.stack_check` (`quality_hooks.rs`) to prefer `forge check` on Rust projects when installed (falling back cleanly to `cargo check`) and extended Read-Less `classify_tool_command` to shape `forge` compiler/test output identically to `cargo`.

## [0.1.183] - 2026-12-15

Fixed the Light-Mode dark Model Picker menu readability bug with automatic theme-mode contrast adaptation in `chrome.ts`, consolidated the 4 matrix thinking loaders into one phase-adaptive matrix loader (`matrix_adaptive`) alongside phase-choreographed BeUI Agent Progress, animated Global Icon Pack, Knowns Agent Loader, and Dissolve Thinking Orb, removed the circle border on AI Elements Chain-of-Thought rail icons and added vertical timeline rail styles & animations, extended composer backdrop blur + shadow to all 4 sides, added FabricKit Minimal composer with nested More menu, expanded the docked Todo Drawer with 5 new inside styles, wired BeUI Approval Card into Questionnaire, added Left/Right placement and BeUI Message Scroller to the Chat Page Vertical Scrollbar, and added ChatCN Attachment, ChatCN Dictation Button, RunStatus Tool Headers, Assistant-UI Math Block, Breeze Blur Reveal streaming, and Tweenly Notification Feed.

### Fixed, Added & Changed
- **Light-Theme Dark Model Picker Menu Fix (`webui/src/lib/chrome.ts`, `webui/src/lib/api.ts`, `webui/src/components/chat/ModelPicker.tsx`, `webui/src/components/chatcn/conversation-and-markdown.tsx`):**
  - Added deterministic neutral-hex mode adaptation in `buildComponentChromeCss()` & `resolveComponentChromeStyle()`: low-saturation dark custom background/border overrides saved in Dark Mode automatically flip to `var(--surface)` / `var(--border)` with `var(--fg)` under `:root[data-mode="light"]` (and symmetrically for light neutral fills in Dark Mode) while leaving chromatic colors intact.
  - Resolved `mode: "system"` cleanly in `applyUiCustomization()` and replaced hardcoded dark popup drop-shadows with theme-adaptive `shadow-chatcn-lg`.
- **Phase-Adaptive Thinking Loaders (`crates/zenko-core/src/{ui,studio_schema/mod}.rs`, `webui/src/components/chat/ThinkingActivityKit.tsx`, `webui/src/components/beui-kit/components/agents/loading-states/agent-progress.tsx`, `webui/src/index.css`):**
  - Merged `matrix_scan`, `matrix_twinkle`, `matrix_orbit`, and `matrix_pulse` into a single phase-adaptive `matrix_adaptive` loader (`Matrix Dot Loader (Adaptive)`) that automatically switches 4×4 matrix patterns per work phase (`thinking`, `planning`, `searching`, `reading`, `editing`, `running`, `analyzing`, `working`, `writing`), with automatic migration for saved configs.
  - Upgraded `BeuiAgentProgress` (`beui_progress`) with 9 distinct phase-specific 3×3 matrix choreographies (`diagonal_wave`, `row_scan`, `perimeter_orbit`, `column_sweep`, `center_pulse`, `rapid_twinkle`, `cross_lattice`, `serpentine`, `rising_cascade`).
  - Added `zenko_themed_icon` (animated Global Icon Pack glyphs), `knowns_agent_loader` (phase-reactive dual-ring orbital satellite), and `dissolve_thinking_orb` (layered dissolving aura orb).
- **Agent Tree Rail Borderless CoT Icons & Vertical Progress/Timeline Animations (`webui/src/components/chat/AgentResponseFlow.tsx`, `crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/index.css`):**
  - Removed the rounded circle border on `ai_elements_cot` rail icons so step icons render cleanly and borderless directly on the spine.
  - Added 3 theme-tokenized vertical progress/timeline rails (`dissolve_progress`, `lp_check_timeline`, `lp_route_pulse`) plus an independent `agent_tree_rail_animation` control (`none`, `dissolve_flow`, `progressive_fill`, `pulse_travel`, `check_pop`) that animates `curved`, `hierarchy_line`, `ai_elements_cot`, and timeline rails alike.
- **4-Side Composer Blur + Shadow & FabricKit Minimal Composer (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/chat/ComposerFocusFrame.tsx`, `webui/src/index.css`):**
  - Added feathered Left & Right backdrop blur strips (`composer-edge-blur-left`, `composer-edge-blur-right`) and matching horizontal ambient elevation shadows alongside Top & Bottom strips.
  - Added `fabrickit_textarea` (`FabricKit Minimal + More Menu`): streamlined composer toolbar showing Attach, Model Picker, Voice Mic, a bottom-right Three-Dots (`MoreHorizontal`) overflow menu, and Send — with in-menu drilldown panels for Permission Mode, ZMode, and Context Meter.
- **Todo Drawer Inside Styles, Questionnaire, Chat Scrollbar, Attachments, Voice, Tool Headers, Math, Streaming & Toasts:**
  - Added 5 inside-drawer item styles to `ComposerTodoDrawer.tsx` (`beui_todo`, `originui_checkbox` using `radix-ui` `OriginUiCheckbox` + strikethrough `Label`, `aui_todo_list`, `microkit_ring_check` animated SVG ring-to-checkmark, and `kokonut_ai_todo`) while preserving the uniform 1px top/side hairline docked drawer shell.
  - Added `beui_approval_card` (`@beui/approval-card`) option to Questionnaire (`AskUserCard.tsx`, `ChatStream.tsx`, and Appearance Studio preview).
  - Added `chatcn_scrollbar` (`Chat Page Vertical Scrollbar`) with `beui_message_scroller` capsule rail style and Left/Right edge placement (`chat_scrollbar_side`) wired through `ConversationContent` & `CompactScrollOverlay`.
  - Added `chatcn_attachment` to Composer Attachments & File Card, `chatcn_dictation_button` with live concentric acoustic ring to Voice Dictation (`VoiceMicButton.tsx`), 3 ChatCN `<RunStatus>` Tool Header variants (`inline_run_status`, `inline_aui_run_status`, `beui_aui_run_status`), `aui_math_block` (`Assistant-UI Math Block` with Source/Rendered toggle & Copy), `breeze_blur_reveal` streaming reveal, and `tweenly_notification_feed` (`TweenlyNotificationFeedItem`) for live toasts & Appearance Studio preview.

## [0.1.182] - 2026-12-14

Fixed composer top/bottom backdrop blur & elevation shadows (removing CSS `isolate` and nested-mask backdrop roots), replaced dots in Agent Tree Rail with real step/tool icons and aligned `Thought process` flush with tool rows, fixed global chatbox menu opening animations by separating Radix positioning from Framer Motion transforms, split Model Picker/Permission/ZMode triggers from their menus for independent customization, streamlined Read Aloud, added Very Thin (`0.5px`) borders across all components, added customizable Empty State greetings & smart resume Starter Suggestions, and curated component variants across Appearance Studio.

### Fixed, Added & Changed
- **Real Composer Top & Bottom Blur + Elevation Shadows (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/index.css`):**
  - Removed `isolate` on `composer-dock-shell` and nested parent mask wrappers so `backdrop-filter: blur(...)` renders directly over scrolling conversation messages above and below the chat input box with feathered edge fades and theme-aware top/bottom elevation shadows (visible on pure `#000000` OLED dark and light themes) while keeping sides transparent.
- **Agent Tree Rail Step Icons & Flush Thought Alignment (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/aicss/AiCssKit.tsx`):**
  - Replaced accent/hollow dots in `ai_elements_cot` and `step_nodes` tree rails with the real per-step icon (`Brain`, `FileText`, `Search`, `Terminal`, `Gauge`, etc.) rendered directly on the rail node while suppressing duplicate inline row icons.
  - Added `flush` mode to `TransitionsReasoningStream` and `AiCssThinkingReasoning` so `Thought process` lines up pixel-flush with `Read`, `Search`, and `Context compacted` rows.
- **Worked For Summary & Agent Activity Styles + Custom Wording (`crates/zenko-core/src/{ui,studio_schema/{mod,tree}}.rs`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/AppearanceStudio.tsx`):**
  - Removed `Compact Pill`, `Hairline Bar`, and `Collapsible Card` summary styles and added animated icon styles (`Icon Shimmer`, `Pulse Chevron`, `Timeline Spark`, `Sliding Badge`).
  - Added `ControlKind::Text` in Appearance Studio plus preset and custom wording controls to rename `"Worked for"` and `"Agent Activity"` freely.
- **Global Chatbox Menu Opening Animations Fixed (`webui/src/components/ui/chatcn/{popover,menu}.tsx`, `webui/src/lib/api.ts`):**
  - Removed `asChild` from `PopoverPrimitive.Content` and `MenuPrimitive.Content` so Radix Popper's `translate3d(...)` positioning container never collides with the inner `<motion.div>` entrance transform.
  - Fixed `resolveGlobalMenuOpenAnimation()` so `surface.menu_open_animation` is never overridden by stale legacy composer settings when set to `transitions_dropdown`.
- **Independent Trigger & Menu Splits + Model Effort Display (`crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/chat/{ModelPicker,PromptComposer}.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Split **Model Picker** + **Model Picker Menu**, **Permission Mode Trigger** + **Permission Mode Menu**, and **ZMode Trigger** + **ZMode Menu** into separate Studio items with independent per-component Border, Corner Radius & Background chrome.
  - Added `model_picker_effort_display` (`hidden` default — no text or badge on button; optional `icon_only` signal glyph or `icon_and_label`).
- **Streamlined Read Aloud, Scroll To Bottom, Bubbles, Avatars, Send Icons, Caret & Global Tooltips:**
  - Removed `0:06 / 0:24` elapsed timer and `1×` speed toggle from Read Aloud Speaking/Preparing states, and removed the bar equalizer during Preparing.
  - Replaced Scroll To Bottom's removed `Assistant-UI Conversation Map` and `BeUI Message Scroller` options with customizable Button Style (6 variants), Button Icon (5 icons), and Horizontal Placement (`center`, `left`, `right`).
  - Replaced color-only User Message Bubble variants (`kryptonite_bubble`, `accent_tint`, `solid_accent`) with 3 structurally distinct shapes (`Notched Tail`, `Offset Editorial`, `Beveled Corner`); removed 6 redundant Agent Avatars; removed `UIStacks Restore Points` from Checkpoint, `UIArc Usage Arc Telemetry` from Context Meter Menu, and the orange dot from Conversation Divider `accent_hairline`; removed `In-Chat Search Bar` completely.
  - Replaced native browser `title=` tooltips in Left Sidebar (`SidebarChatExplorer.tsx`) and `PromptComposer.tsx` with global themed `<ZenkoTooltip>`.
  - Narrowed `Terminal Block Glide` caret width (`0.58em` -> `0.34em`); replaced Attach Trigger text-pill styles with clean icon-only frames + 6 selectable trigger icons; replaced Send Button Shape with 6 selectable Send Icons (while keeping Corner Radius for button rounding); added `Very Thin` (`0.5px`) border preset across all components.
- **Customizable Empty State Greetings & Smart Resume Starter Suggestions (`webui/src/components/chat/ChatStream.tsx`, `webui/src/App.tsx`, `webui/src/lib/themed-lucide.tsx`):**
  - Added Greeting Style (`Default`, `Time of Day`, `Personal Welcome`, `Minimal Focus`, `Custom`), Show Display Name toggle, Display Name, and Custom Headline/Subtitle (`{name}` & `{time_greeting}` placeholders) editable by users or agents.
  - Upgraded Empty State Starter Suggestions with `Smart Resume` (default) suggesting `"Continue: <last chat>"`, `"Continue project: <name>"`, and `"Continue research: <title>"` that click straight into recent sessions and projects.

## [0.1.181] - 2026-12-14

Restored the floating composer's top & bottom feathered blur + elevation shadow (`soft_blur_shadow` default) while eliminating the full-width surrounding background box around the chatbox UI, fixed live Reasoning Style & Reasoning Stream updates (including auto-healing legacy removed `kobra_reasoning` saved configs), and removed accent bullet dots across reasoning components.

### Fixed & Changed
- **Scoped Top & Bottom Composer Blur + Elevation Shadow (Zero Surrounding Box) (`crates/zenko-core/src/{ui,studio_schema/mod}.rs`, `webui/src/lib/api.ts`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/index.css`):**
  - Restored `composer_backdrop_style` default to `"soft_blur_shadow"` (`Soft Blur + Shadow`) with feathered top (`composer-edge-blur-top`) and bottom (`composer-edge-blur-bottom`) rim blur + `.zenko-composer-edge-top` / `.zenko-composer-edge-bottom` ambient shadow bands strictly anchored to the composer column instead of a full-width `inset-x-0` surrounding slab.
  - Replaced opaque `--bg`-mixed `--composer-shadow-color-top/bot` tokens with pure translucent shadows and moved `.zenko-composer-float-shadow` onto an un-chromed `composer-elevation-shell` wrapper so custom `Prompt Input Shell` borders no longer wipe out top & bottom floating elevation shadows.
- **Live Reasoning Style & Reasoning Stream Updates + Legacy Config Auto-Healing (`webui/src/lib/api.ts`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added declarative `normalizeReasoningVariant()` and `normalizeReasoningStreamStyle()` helpers wired into `normalizeUiCustomization()`, `ThoughtTreeRow`, `VerticalScrollableThinkingStream`, `WorkedForThoughtsStreamBody`, and Studio previews so previously saved removed values (such as `kobra_reasoning`) automatically heal to `"minimal"` instead of locking live chat onto `KobraReasoningSteps`.
  - Fixed `ThoughtTreeRow` so all 5 active **Thinking Style** variants (`minimal`, `inline`, `card`, `kokonut_reasoning`, `terminal_monologue`) and all 5 active **Reasoning Stream** styles (`transitions_reasoning`, `beui_agent_activity`, `aicss_thinking_reasoning`, `accent_rail_scroll`, `terminal_monologue`) reflect immediately in live and completed turns, and stopped legacy `vertical_stream_style = "aicss_scroll"` from overriding `chatcn_reasoning_stream_style` in Vertical Stream mode.
- **Removed Accent Dots Across Reasoning Styles (`webui/src/components/kobra/index.tsx`, `webui/src/components/aicss/AiCssKit.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Removed the accent bullet dot markers in `KobraReasoningSteps`, replaced the dot/orb marker in `AiCssThinkingReasoning` and the `accent_rail_scroll` Reasoning Stream header with a clean theme `Brain` icon, and verified zero dot glyphs across all reasoning renderers.

## [0.1.180] - 2026-12-14

Upgraded Left Sidebar project creation/editing into a centered portaled floating dialog with a blurred backdrop, redesigned the Dashboard **Runtime & Budget Usage** and **zenko_vault Security & Inventory** widgets into balanced, high-density visual components with zero dead space, transformed **Temporary Chat** into a Chrome-Incognito–inspired full chat page color shift derived dynamically from the active theme, removed the default dark surrounding background slab around the floating chat input box, capped Vertical Stream Agent Activity vertical scrollbars to a crisp compact pill, decoupled **Live State Animation** from **Thinking Loader** with customizable unique agent phase words & animated RareUI phase icons, moved **AI Elements Chain of Thought** into **Agent Tree Rail & Steps**, and cleanly separated **Tool Header** (adding two merged Assistant-UI styles) from multi-step trace and Worked For activity headers.

### Added & Changed
- **Floating New / Edit Project Dialog with Blurred Backdrop (`webui/src/components/chat/SidebarChatExplorer.tsx`):**
  - Replaced the cramped inline sidebar project form with a portaled centered modal over a full-screen `backdrop-blur-md` scrim, live project preview footer, 4-column labeled icon grid, Escape/backdrop dismissal, and spring Framer Motion transitions.
- **Redesigned Dashboard `Runtime & Budget Usage` & `zenko_vault Security & Inventory` (`webui/src/components/uiarc/usage-meter.tsx`, `webui/src/components/views/DashboardView.tsx`):**
  - Upgraded `UiArcUsageMeter` into a balanced telemetry cockpit combining a 24-tick radial budget gauge with headroom readout, 2×2 segmented LED-style KPI metric tiles (Daily Spend Budget, KV Cache Reuse, Daemon Memory, Active Skills), and a 4-column bottom runtime summary strip (`Budget Left`, `Uptime`, `Sessions`, `Tokens`).
  - Redesigned `zenko_vault Security & Inventory` with a 3-tile security posture strip, structured AEAD Encrypted Key Slot rows (with auto-classified Provider/Gateway/Auth badges and sealed fingerprints), and a 3×2 visual Workspace Asset Inventory grid with proportional fill bars and icons — eliminating empty vertical void via `items-start` grid alignment.
- **Theme-Aware Full-Canvas Temporary Chat (Incognito Mode) (`webui/src/index.css`, `webui/src/App.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/chat/FloatingModeMenu.tsx`):**
  - Added `[data-temp-chat="true"]` CSS variable scoping using pure `color-mix()` against active dark and light theme tokens (`--bg`, `--surface`, `--card`, `--border`, `--accent`) so the entire chat page canvas shifts cleanly like Chrome Incognito while honoring the selected theme palette.
  - Added a dedicated Incognito Empty State (`EyeOff` emblem + `"Incognito Chat"` heading + privacy summary) and harmonized `FloatingModeMenu` styling.
- **Removed Surrounding Background Around Chatbox UI (`crates/zenko-core/src/{ui,studio_schema/mod}.rs`, `webui/src/lib/api.ts`, `webui/src/components/chat/{PromptComposer,ComposerRimLoader}.tsx`):**
  - Changed default `composer_backdrop_style` to `"none"` (`None (Clean Float)`), removed opaque `var(--bg)` rectangle slabs and `.zenko-composer-edge-top/bottom` bands from `soft_blur_shadow` / `deep_frosted_veil`, and guarded `ComposerRimLoader` (`boardui_composer_loader` `surface={active}`, `conic_sweep` transparent idle container) so zero extra background wraps the chat input when idle.
- **Compact Vertical Stream Agent Activity Scrollbar (`webui/src/components/ui/CompactScrollThumb.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/beui-kit/components/agents/agent-activity/index.tsx`):**
  - Added strict upper-bound clamping (`strictMax`, defaulting on for `chatScoped` overlays) in `CompactScrollOverlay` so chat scroll drawers strictly cap thumb height (`8–14px`) instead of inheriting tall global page thumb heights, and attached the compact overlay to `BeuiAgentActivity`.
- **Decoupled Live State Animation, Custom Phase Words, RareUI Icon Loaders & Curated Thinking Styles (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/components/chat/ThinkingActivityKit.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/rareui/ai-status.tsx`, `webui/src/components/beui-kit/components/agents/loading-states/reasoning-text.tsx`, `webui/src/components/views/{AppearanceStudio,ChatCnStudioPreviews}.tsx`, `webui/src/index.css`):**
  - Removed `Glass Status Ribbon` (`floating_ribbon`) from **Live State Animation**, defaulted `chatcn_run_status_show_loader` to `false` so Live State animates independently from loaders, and expanded live phases (`Thinking`, `Planning`, `Searching`, `Reading`, `Editing`, `Running`, `Analyzing`, `Writing`).
  - Added 6 curated **Action & Phase Words** vocabulary packs (`Zenko Crisp`, `Atelier & Craft`, `Systems Telemetry`, `Zen Minimal`, `Playful & Expressive`, plus `Custom Words` with an inline per-phase word editor in Appearance Studio).
  - Added `Transitions.dev Horizontal Slide-Swap`, `Transitions.dev Focus-Scale Swap`, `Kinetic Word Flip`, and moved **BeUI Reasoning Text** (`Cascade`, `Swap`, `Scramble` with loader detached) from Thinking Style into Live State Animation.
  - Added **RareUI Animated Phase Icon** (`rareui_animated_icon`) and **Contextual Phase Icon** (`phase_icon_pulse`) to **Thinking Loader**, plus `RareUI Animated Icon + Shimmer` (`rareui_icon_shimmer`) and `Animated Phase Icon Only` (`icon_only_phase`) to **Thinking Animation**.
  - Removed `AIMRAN Stretchtext`, `Kobra Reasoning Steps`, `BeUI Reasoning Text`, and `AI Elements Chain of Thought` from **Thinking Style**, moving `AI Elements Chain of Thought` (`ai_elements_cot`) into **Agent Tree Rail & Steps**.
- **Pure `Tool Header` Split, Two Merged Assistant-UI Styles & Trace / Worked-For Activity Headers (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/{ChatCnRichPreviews,ChatCnStudioPreviews}.tsx`):**
  - Renamed `Tool Header, Trace & Activity` to pure **Tool Header**, removed multi-step trace/group options (`chatcn_trace_group`, `shadcn_trace`, `aui_tool_timeline`, `aui_run_activity`, `kokonut_tool_calls`, `beui_activity`) from `OPT_CHATCN_TOOL_VARIANT`, and added **`Inline + Assistant-UI Tool Call`** (`inline_aui_merged`) and **`BeUI + Assistant-UI Tool Call`** (`beui_aui_merged`).
  - Moved multi-step trace controls (`chatcn_trace_variant`, `chatcn_trace_density`, `chatcn_trace_grouping`) onto **Agent Tree Rail & Steps** and added `ChatCN Trace Group`, `shadcn Trace Card`, `Assistant-UI Tool Timeline`, and `Assistant-UI Run Activity` headers to **Worked For: Agent Activity Box**.

## [0.1.179] - 2026-12-13

Refined the composer-docked **Todo Drawer** (`ComposerTodoDrawer`) into a calm, ultra-minimal aesthetic with a uniform 1px top/side hairline border (removing the thick top progress bar and noisy row highlights), curated 5 dedicated minimal drawer styles (`Minimal Rings`, `Accent Ring`, `Numbered Steps`, `Minimal Checklist`, `Compact Mono`), stripped all duplicate kit cards and checkbox cards out of the Todo Drawer Studio preview so it renders only the docked drawer itself, and moved Markdown Checklist Checkboxes cleanly into the **Markdown** customization card.

### Changed & Fixed
- **Uniform 1px Top Border & Calm Minimal Aesthetics (`webui/src/components/chat/ComposerTodoDrawer.tsx`):**
  - Removed the `2px` top progress track bar that distorted the rounded top corners, leaving a single uniform `1px` top/left/right hairline border seamlessly attached to the composer shell.
  - Replaced loud row background fills and `• active` pills with a crisp 14px partial-arc spinning ring (`MinimalSpinningRing`), dashed pending circles, and clean muted check-circles with strikethrough for done items — defaulting to **Minimal Rings**.
  - Added 5 dedicated minimal styles (`minimal_rings`, `minimal_accent_arc`, `minimal_numbered`, `minimal_checklist`, `minimal_compact_mono`) with transparent fallback mapping for legacy saved values.
- **Single-Component Todo Drawer Studio Preview & Curated Options (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Replaced the 13 mismatched third-party todo presets with the 5 curated minimal drawer styles and set `minimal_rings` as default.
  - Removed the duplicate second `Session Tasks` kit card and `Markdown Checkboxes` card from `chatcn_todo_list` preview so it shows strictly the interactive docked Todo Drawer (`Complete Next` / `Reset`).
  - Moved **Markdown Checklist Checkboxes** (`chat_checkbox_style`) into **Markdown** (`chatcn_markdown`) with live `- [x]` / `- [ ]` sample lines in `MarkdownPreview`.

## [0.1.178] - 2026-12-13

Upgraded all chatbox and workspace menus to Framer Motion–driven opening animations (eliminating Radix Popper's `animation: none` positioning race so `Transitions.dev Dropdown` and all 6 other global menu animations play reliably on every open), rebuilt Chat Input Box focus animations as a dedicated cross-browser DOM overlay (`ComposerFocusFrame`) separated into its own standalone **Composer Focus Effect** customization card, and replaced the old detached chat-page Todo list with a sticky, composer-attached 4-line sliding **Todo Drawer** (`ComposerTodoDrawer`) where completed todos glide upward and hide while upcoming items rise cleanly into view.

### Added & Fixed
- **Reliable Motion-Driven Global Menu Animations Across All Chatbox Menus (`webui/src/lib/menu-motion.ts`, `webui/src/components/ui/chatcn/{popover,menu}.tsx`, `webui/src/index.css`, `webui/src/App.tsx`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Created declarative `resolveMenuOpenMotion` + `resolveMenuTransformOrigin` covering all 7 global presets (`transitions_dropdown`, `spring_pop`, `blur_rise`, `gooey_morph`, `slide_glide`, `unfold_clip`, `instant`) anchored to the exact trigger corner (`side` + `align`).
  - Upgraded `PopoverContent`, `MenuContent`, and `MenuSubContent` to use Radix `asChild` + `<motion.div data-motion-driven="true">` so Framer Motion drives opening choreography independently of Radix Popper's initial `style={{ animation: !isPositioned ? 'none' : undefined }}`, while keeping CSS exit animations intact on close.
  - Updated `App.tsx` and `StudioPreviews.tsx` (`OverlaysPreview`) to resolve global animations via `resolveGlobalMenuOpenAnimation(ui.surface, ui.components.chat_page)` so Studio previews match live chatbox menus 1:1.
- **Reliable Cross-Browser `ComposerFocusFrame` & Standalone `Composer Focus Effect` Card (`webui/src/components/chat/ComposerFocusFrame.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/index.css`, `crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Replaced fragile `<form>::after` focus CSS with a dedicated `ComposerFocusFrame` wrapper tracking React `onFocusCapture` / `onBlurCapture` and rendering a real non-clipped `data-slot="composer-focus-layer"` overlay outside `ComposerRimLoader` — immune to `@container` containment, per-component chrome `!important` rules, and Firefox/WebKit CSS `@property` gaps (`conic_orbit` now uses a cross-browser animated SVG perimeter beam).
  - Separated focus customization (`composer_focus_style`, `composer_focus_color`, `composer_focus_width_px`, `composer_focus_intensity`) out of **Prompt Input Shell** into its own standalone **Composer Focus Effect** card under **Composer & Controls** with a dedicated interactive live preview, `Focus preview: ON/OFF` toggle, and `Replay` button.
- **Sticky Composer-Attached 4-Line Sliding Todo Drawer & Old Chat-Page Todo Removal (`webui/src/components/chat/ComposerTodoDrawer.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/App.tsx`, `crates/zenko-core/src/{ui,studio_schema/tree}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Built `ComposerTodoDrawer` docked seamlessly along the top rim of the floating chat input box (`PromptComposer`), staying sticky as messages scroll, displaying up to 4 active/upcoming lines (`todo_drawer_max_rows`, range `2–6`), gliding completed items upward and out of sight (`todo_drawer_auto_hide_done`) while upcoming tasks rise smoothly from below, with a top hairline progress bar, `N done` peek toggle, collapse/expand chevron, and `×` close control (with a compact re-open chip and automatic re-open on new todos).
  - Removed the old detached in-stream `Session Tasks` Todo list from `ChatStream.tsx` (eliminating duplicate todo UI) and expanded bottom scroll clearance (`pb-72`) when the docked drawer is active.
  - Updated **Todo Drawer (Composer-Docked)** in Appearance Studio with **Visible Stack Lines**, **Slide Up & Hide Completed Todos**, all existing drawer skins + per-component chrome, and an interactive `"Complete Next"` live stack demo preview.

## [0.1.177] - 2026-12-13

Unified Interleaved Trace's live loader and phase animation directly into the pinned sticky header (removing the detached bottom `Thinking` orphan), pinned Vertical Stream's `Thinking` / `Thoughts` row into its sticky header to match Interleaved Trace, replaced wide native horizontal scrollbars across Code Blocks, Tables, and Snippets with a globally customizable compact horizontal pill scrollbar, expanded Chat Input Box focus animations to 9 distinct non-colliding variants with thickness/intensity controls and live Studio preview, and unified Global Menu Opening Animations across ZMode, Permission Mode, Model Selector (including RareUI Morph Picker), Attachments, Context Meter, and all workspace popovers.

### Added & Fixed
- **Unified Live Loader + Phase Sticky Header in Interleaved Trace (`webui/src/components/chat/{AgentResponseFlow,ChatStream}.tsx`):**
  - Replaced plain `Working for …` in `LiveInterleavedHeaderRow` with a unified pinned toggle row combining the user's `ThinkingLoaderGlyph` + dynamic animated phase verb (`Thinking`, `Fetching…`, `Running…`, `Searching…`, `Editing…`, `Writing…`) + live elapsed timer + step summary + collapse chevron, pinned immediately from turn start.
  - Removed the detached trailing `Thinking` row at the bottom of `InterleavedAutoScrollViewport` so no broken/unconnected indicator appears below the Agent Tree Rail.
- **Sticky Vertical Stream `Thinking` / `Thoughts` Header (`webui/src/components/chat/{AgentResponseFlow,ChatStream}.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/aicss/AiCssKit.tsx`):**
  - Exported `LiveVerticalThinkingHeaderRow` and pinned it inside `data-slot="live-agent-header"` for Vertical Stream mode, with `externalHeader` / `hideHeader` suppression on `VerticalScrollableThinkingStream`, `TransitionsReasoningStream`, `AiCssThinkingReasoning`, and BeUI thought stream so the thinking header stays flush-pinned at the top while thoughts and tools scroll cleanly beneath it.
- **Compact Horizontal Scrollbars & Global Horizontal Scrollbar Theme Control (`crates/zenko-core/src/{ui,studio_schema/tree}.rs`, `webui/src/lib/{api,types}.ts`, `webui/src/index.css`, `webui/src/components/ui/CompactScrollThumb.tsx`, `webui/src/components/ui/chatcn/{code-block,table,snippet}.tsx`, `webui/src/components/ui/shadcn-variants.tsx`, `webui/src/components/easeui/code-block.tsx`, `webui/src/components/rareui/code-block.tsx`, `webui/src/components/beui-kit/components/agents/code-block.tsx`, `webui/src/components/kobra/index.tsx`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Built reusable zero-idle-CPU `CompactHorizontalScrollOverlay` (click-to-jump + pointer drag scrubbing, obeying global `--scrollbar-h-thumb-width`, `--scrollbar-size`, and `--scrollbar-thumb`) and wired it across all 6 Code Block styles, Tables, and Snippets.
  - Added `surface.scrollbar_horizontal_thumb_width_px` (`16–120px`, default `36px`) under **Foundation & Primitives → Global Scrollbars (Vertical & Horizontal)** with a live vertical + horizontal Studio preview (keeping Right Dock isolated).
- **Rich Chat Input Box Focus Animations & Zero-Collision Overlay (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/index.css`, `webui/src/components/ui/chatcn/prompt-input.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Expanded `composer_focus_style` to 9 variants (`accent_border`, `glow_halo`, `breathe_ring`, `lift_elevate`, `sweep_border`, `conic_orbit`, `top_accent_bar`, `corner_brackets`, `none`) plus **Focus Border Thickness** (`1–3px`) and **Focus Glow Intensity** (`subtle`, `balanced`, `vivid`).
  - Moved focus rings and animations onto a dedicated `::after` pseudo-element layer and suppressed conflicting default `focusRing` / `zenko-composer-skiper-focus` styles so per-component Border/Radius/Background chrome overrides never suppress `@keyframes` focus animations.
  - Added an interactive **Focus preview: ON/OFF** toggle (default ON) with automatic replay in `ChatCnPromptInputPreview`.
- **Unified Global Menu Opening Animation Across All Chatbox & Workspace Menus (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/lib/api.ts`, `webui/src/index.css`, `webui/src/components/ui/chatcn/{popover,menu}.tsx`, `webui/src/components/chat/{PromptComposer,ModelPicker}.tsx`, `webui/src/components/rareui/model-picker.tsx`, `webui/src/components/views/{AppearanceStudio,StudioPreviews,ChatCnStudioPreviews}.tsx`, `webui/src/App.tsx`):**
  - Added canonical global `surface.menu_open_animation` with 7 direction-aware animations (`transitions_dropdown`, `spring_pop`, `blur_rise`, `gooey_morph`, `slide_glide`, `unfold_clip`, `instant`), exposed in **Foundation & Primitives → Popovers & Menu Animations**, **Composer Menus & Animations**, and **Context Meter Menu** (synced automatically).
  - Wired `PopoverContent`, `MenuContent`, `MenuSubContent`, `PromptComposer`, `ModelPicker` (including `RareModelPicker`), `ZModeControl`, `PermissionMode`, `ContextMeterControl`, and `@Context` attachments directly to the global `data-menu-open-anim` / `data-composer-menu-anim` choreography with `[data-side]` direction awareness.

## [0.1.176] - 2026-12-13

Stopped unsolicited turn-finished toasts by default and added a dedicated **Toast Notifications** Settings page with granular per-category toggles, pinned Header + Badges + `Working for ...` together as one flush sticky block in Interleaved Trace mode, fixed multi-line Command Snippet clipping by routing multi-line blocks to `<CodeBlock>` and hardening `<Snippet>`, unified global vertical scrollbar customization (width, pill thumb height, style, and color) across the entire website while excluding Right Dock, and placed the explicit **Show Routing / Cache Badge (`Standard · Cached`)** toggle directly inside **Assistant Header & Model Badge**.

### Added & Fixed
- **Toast Notifications Settings Page & Quiet Turn Finish (`crates/zenko-core/src/{config,studio_schema/mod}.rs`, `crates/zenko-webui/src/{api/setup_gateways,lib}.rs`, `webui/src/components/views/{ToastSettingsPanel,SetupView}.tsx`, `webui/src/lib/{elements,types}.ts`, `webui/src/App.tsx`):**
  - Added persisted `ToastNotificationsConfig` (`notifications` in `zenko.toml`, exposed via `GET/PATCH /api/notifications/config`) with `turn_completed: false` by default so normal thinking/reply completion no longer emits a "Task completed" toast.
  - Added **Settings → Core & Models → Toast Notifications** (`ToastSettingsPanel`) with Master Switch, Essential Only / Defaults presets, Test Toast button, and 9 independent toggles (Agent Finished Thinking/Reply, Session Task Completed, Clarifying Questions, Tool Approval Required, Skills/Workflows/Loops, Memory/Knowledge Graph, Research Vault, Workspace/UI Actions, Errors/Interruptions).
- **Sticky Header + Badges + `Working for ...` in Interleaved Trace Mode (`webui/src/components/chat/{AgentResponseFlow,ChatStream}.tsx`):**
  - Exported `LiveInterleavedHeaderRow` and rendered it directly inside the flush `sticky top-0` `live-agent-header` block for Interleaved Trace mode (with `externalInterleavedHeader={true}` on `AgentResponseFlow`) so `Zenko · Model`, under-header badges, and `Working for ...` all stay pinned together while thoughts and tools auto-scroll smoothly underneath.
- **Multi-Line Command / Snippet Rendering Fix (`webui/src/components/ui/chatcn/{markdown,snippet}.tsx`, `webui/src/components/aimran/copy-command.tsx`, `webui/src/components/ai-elements/code-and-inspectors.tsx`):**
  - Updated `SPECIALIZED_FENCE_RENDERERS.snippet` so multi-line `snippet` fences fall through to the full multi-line `<CodeBlock language="bash">` instead of clipping inside a single-line command pill.
  - Hardened `<Snippet>`, `<CopyCommand>`, and `<AiElementsSnippet>` so direct multi-line commands expand vertically (`min-h-11 items-start py-2.5`) with per-line `$` prompts instead of slicing top/bottom lines inside `h-11 overflow-hidden`.
- **Unified Global Vertical Scrollbar Across Entire Website Except Right Dock (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/lib/api.ts`, `webui/src/index.css`, `webui/src/components/ui/{CompactScrollArea,CompactScrollThumb}.tsx`, `webui/src/components/beui/FloatingDock.tsx`, `webui/src/components/ui/FloatingActivityMonitor.tsx`, `webui/src/components/views/{AppearanceStudio,StudioPreviews,ChatCnStudioPreviews}.tsx`, `webui/src/components/chat/ChatStream.tsx`):**
  - Added `surface.scrollbar_thumb_height_px` (`10–64px`, default `20px`) and `surface.scrollbar_color` / `surface.scrollbar_custom_color` (`theme_accent`, `muted_neutral`, `foreground`, `border_strong`, `custom` hex picker) under **Foundation & Primitives → Global Vertical Scrollbar**.
  - Removed redundant per-chat scrollbar settings and bound `CompactScrollOverlay`, `CompactScrollArea`, and CSS scrollbar tokens globally across the entire website with live `zenko-scrollbar-updated` updates, while isolating Right Dock (`FloatingDock` & `FloatingActivityMonitor`) via `data-scrollbar-scope="right-dock"`.
- **Explicit `Standard · Cached` Hide Toggle in Assistant Header (`crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Moved `components.chat_page.chatcn_show_orchestrator_strip` (**Show Routing / Cache Badge (`Standard · Cached`)**) directly into **Chat Page → Assistant Header & Model Badge** with instant live preview support.

## [0.1.175] - 2026-12-13

Shrunk vertical scrollbar thumb heights across the Model Picker, ZMode Menu, and Vertical Stream Agent Activity / Thoughts panels to ultra-compact `10px–18px` pill thumbs, fixed the flush top-pinned sticky live agent header (eliminating top gap and fade overlap), and unified live Interleaved Trace around a clean `Working` header above an auto-scrolling Agent Tree Rail.

### Improved & Fixed
- **Ultra-Compact Vertical Scrollbars for Model Picker, ZMode Menu & Vertical Stream Tools (`webui/src/components/ui/CompactScrollArea.tsx`, `webui/src/components/chat/ModelPicker.tsx`, `webui/src/components/chat/ZModeControl.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/chatcn/conversation-and-markdown.tsx`, `webui/src/components/kokonutui/ai-extended.tsx`, `webui/src/components/beui-pro/index.tsx`, `webui/src/components/rareui/model-picker.tsx`, `webui/src/components/ui/extra-registry-variants.tsx`):**
  - Added configurable `minThumbPx`, `maxThumbPx`, and `insetPx` props to `CompactScrollArea`.
  - Replaced tall native `overflow-y-auto` scrollbars in the Model Picker popover (and all 7 model picker panel variants), ZMode popover, Vertical Stream `Agent Activity` tools box (`VerticalScrollableToolsFeed`), `WorkedForActivityScrollBody`, `InterleavedAutoScrollViewport`, `TransitionsReasoningStream`, and `WorkedForThoughtsStreamBody` with `scrollbar-hide` + `CompactScrollOverlay` (`minThumbPx={10}`, `maxThumbPx={18}`).
- **Flush Zero-Gap Sticky Live Agent Header (`webui/src/components/chat/ChatStream.tsx`, `webui/src/components/ui/chatcn/conversation.tsx`):**
  - Moved `pt-6` from `ConversationContent`'s scrolling viewport onto the inner content column and added `disableTopFade={isRunning}` so neither `chatcn-scroll-fade` nor `HeroScrollShadow` masks or leaves blank space above the `sticky top-0` live agent header while working.
  - Grouped under-header activity badges (`ZenkoActivityBadgesBar`) inside the single opaque `bg-[var(--bg)]` `live-agent-header` block (`-mt-1 pt-1 pb-2`) so the full header pins cleanly at `y = 0` across Interleaved, Vertical Stream, and Calm Status modes.
- **Unified Interleaved Live Working Header + Auto-Scroll Rail (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Replaced nested per-phase accordions inside live Interleaved auto-scroll with `LiveInterleavedWorkSection`: a single collapsible `Working for <elapsed> · <summary>` disclosure header outside and directly above `InterleavedAutoScrollViewport`, matching the clean visual layout of completed `Worked for` drawers.
  - Synced `ChatCnRichPreviews` orchestrator strip preview default (`=== true`) with the live chat default (`false`).

## [0.1.174] - 2026-12-13

Polished the sticky live agent header and `Worked for` scroll fade/thumb sizing, strictly decoupled Context Meter Trigger from Context Meter Menu with portaled viewport-safe rendering, removed the redundant `Standard · Cached` orchestrator badge from the header by default, assigned distinct semantic icons to Permission Mode and ZMode, added full Chat Input Box focus animation & color customization, unified all 5 composer dropdown/popover menus under Zenko's global menu animation system, and fixed New Chat Model Picker top clipping and close-reopen flicker.

### Added & Improved
- **Solid Sticky Live Agent Header & Thoughts-Style Vertical Fade (`webui/src/components/chat/ChatStream.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Replaced the translucent `backdrop-blur-md` sticky live header with an opaque `bg-[var(--bg)]` surface so scrolled `Thinking` text never bleeds behind `Zenko · Model`.
  - Added the same top/bottom vertical fade mask used by Thoughts (`linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)`) on `InterleavedAutoScrollViewport`.
- **Compact `Worked for` Scrollbar & Height (`webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Trimmed `Worked for` scroll viewport height (`320px → 236px` expanded, `280px → 228px` live) and replaced the tall native scrollbar inside `InterleavedAutoScrollViewport` and `WorkedForActivityScrollBody` with `scrollbar-hide` + `CompactScrollOverlay` (`minThumbPx={18}`, `maxThumbPx={30}`).
- **Decoupled Context Meter Trigger & Viewport-Safe Portaled Context Meter Menu (`webui/src/components/chat/ContextMeterControl.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/kokonutui/ai-context-meter.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`):**
  - Extracted `<ContextMeterControl>` and `<ContextMeterMenuContent>` so all 10 Context Meter Trigger variants act strictly as trigger buttons wrapped in a single portaled Radix `<Popover>` (`collisionPadding={12}`, `avoidCollisions={true}`, global `data-composer-menu-anim`).
  - Moved all 8 breakdown menus (`detailed_breakdown`, `compact_bars`, `minimal_summary`, `kokonut_dithered`, `aui_breakdown`, `ai_elements_panel`, `beui_segmented`, `uiarc_arc_panel`) exclusively under **Context Meter Menu** (`context_meter_menu_style`), eliminating both trigger/menu coupling and clipped popovers inside the composer shell.
- **Cleaner Agent Header (`crates/zenko-core/src/ui.rs`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/lib/api.ts`):**
  - Defaulted `chatcn_show_orchestrator_strip` to `false` so the redundant `Standard · Cached` / `Standard · Boost` orchestrator routing pill is hidden by default next to the active model badge while remaining toggleable in Studio.
- **Distinct Themed Icons for Permission Mode & ZMode (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/chat/ZModeControl.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Replaced duplicate `Zap` icons with semantic global-themed icons: `ShieldCheck` / `SlidersHorizontal` / `ShieldAlert` / `ListChecks` for Permission Mode and `Gauge` (plus per-level `Sparkles` / `Gauge` / `Flame` / `Zap`) for ZMode.
- **Chat Input Box Focus Animation & Focus Border Color (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `crates/zenko-core/src/ui.rs`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/views/AppearanceStudio.tsx`, `webui/src/index.css`, `webui/src/lib/{api,types}.ts`):**
  - Added 6 selectable composer focus animations (`accent_border`, `glow_halo`, `breathe_ring`, `lift_elevate`, `sweep_border`, `none`) and 4 focus border color choices (`theme_accent`, `border_strong`, `foreground`, `custom` with hex picker) wired directly to `<PromptInput>`.
- **Unified Global Composer Menu Animations & Responsive Flicker-Free Model Picker (`webui/src/components/chat/ModelPicker.tsx`, `webui/src/components/chat/ZModeControl.tsx`, `webui/src/components/ui/chatcn/{popover,menu}.tsx`, `webui/src/index.css`):**
  - Migrated `ModelPicker` and `ZModeControl` onto the same portaled Radix `<Popover>` used by Attachments, Permission Mode, and Context Meter, with `avoidCollisions={true}`, `collisionPadding={12}`, viewport-clamped `max-h-[min(460px,calc(var(--radix-popover-content-available-height)-8px))]`, and global `data-composer-menu-anim`.
  - Scoped `[data-composer-menu-anim]` open keyframes to `:not([data-state="closed"])`, added crisp `zenko-dropdown-out` exit motion, and suppressed conflicting legacy `popupMotion` transitions — fixing both top clipping on the New Chat greetings screen and the close-reopen flicker glitch.

## [0.1.173] - 2026-12-13

Fixed memory/graph/workflow activity badges and live operational toasts, unified circular website favicons, switched Read Aloud to seamless single-clip full-output playback, added full customization for Markdown inline code badges, pinned the live agent header across all 3 working modes, added Interleaved auto-scroll, deduplicated trailing markdown sources & wired all 5 inline citation styles, and eliminated double-nested tool headers with a clean **Unified Tool Header + Per-Tool Drawer** Studio architecture.

### Added & Improved
- **Memory, Graph, Skill & Workflow Badges + Live Event Toasts (`webui/src/lib/elements.ts`, `webui/src/App.tsx`):**
  - Expanded internal tool badge extraction to cover `memory_manage`, `save_memory`, `update_memory`, `forget_memory`, `delete_memory`, `memory_add`, `memory_write`, `memory_read`, `knowledge_graph`, `kg_tool`, `graph_tool`, `skill_compile`, and `skill_load`, including `fact`/`memory`/`note`/`summary`/`content` payload fields.
  - Added deduplicated live toast notifications whenever the agent runs or performs CRUD on **Skills, Workflows, Knowledge Graph, Memory, or Research Vault**, completes a session task / turn, or asks a clarifying question (`clarification_requested`).
- **Circular Website Favicons Everywhere (`webui/src/components/ui/SiteFavicon.tsx`, `webui/src/components/ui/chatcn/sources.tsx`, `webui/src/components/kokonutui/ai-citations.tsx`, `webui/src/components/{beui-kit/components/,}agents/citations.tsx`):**
  - Standardized all website favicons across inline citations, sources triggers, and expanded source drawers to circular `rounded-full object-cover` avatars.
- **Seamless Full-Output Markdown Read Aloud (`webui/src/hooks/use-chatcn-read-aloud.ts`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Switched `useChatcnReadAloud` from choppy sentence-by-sentence pauses back to synthesizing the entire cleaned output markdown (`extractSpokenMarkdown`) in a single continuous cached audio playback, while preserving the animated 5-bar theme-accent equalizer (`ReadAloudWave`).
- **Markdown Inline Code Badge Customization (`webui/src/index.css`, `webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/lib/types.ts`):**
  - Scoped `.zenko-prose code:not([data-slot="inline-code"])` so hardcoded orange no longer overrides `<InlineCode>`, added 5 selectable inline code badge variants (`pill`, `accent`, `accent_solid`, `outline_chip`, `plain`) with full border/radius/background chrome, and exposed the selector directly in Markdown & Inline Code Studio panels.
- **Sticky Live Agent Header & Interleaved Auto-Scroll (`webui/src/components/chat/ChatStream.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Pinned the active agent header (`Zenko · Model · Stage`) with `sticky top-0 z-20` and a subtle translucent theme veil while working across all 3 Agent Working Modes (`interleaved`, `calm_status`, `vertical_stream`).
  - Added `InterleavedAutoScrollViewport` so Interleaved mode auto-scrolls smoothly to the latest thought/tool call while live and inside expanded `Worked for` drawers, pausing cleanly when the user scrolls up.
- **Deduplicated Trailing Sources & Wired All 5 Inline Citation Styles (`webui/src/lib/elements.ts`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/ui/chatcn/markdown.tsx`):**
  - Added deterministic zero-regex `stripTrailingSourcesBlock` to remove redundant trailing `Sources: [1] [2] ...` or `### Sources` link blocks when the bottom collapsible Sources drawer renders, preserving all inline citations inside body prose.
  - Upgraded `MarkdownLink` via a declarative renderer table to genuinely dispatch all 5 `OPT_INLINE_CITATIONS_STYLE` presets (`aicss_inline_citations`, `uistacks_citation`, `kokonut_citations`, `beui_inline_badge`, `minimal_pills`) with circular favicons and per-component chrome.
- **Drawer-Only Expanded Tools & Consolidated Studio Tool Customization (`webui/src/components/ui/chatcn/tool-call.tsx`, `webui/src/components/chat/ChatCnToolRenderer.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Added `drawerOnly?: boolean` to `ToolCall` and `ChatCnToolRenderer` and passed `drawerOnly={true}` from all expanded `ToolTraceRow` panels, eliminating double-nested collapsible tool headers so clicking any tool row opens straight to its drawer body on a single click.
  - Unified all tool header row customization under **Tool Header, Trace & Activity** (`chatcn_tool_call`), removed duplicate `Container Variant` header pickers from specialized tools, and consolidated specialized tools into clean **Drawer-Only** Studio customizers (`Drawer: Bash / Shell`, `Drawer: Code Exec`, `Drawer: File Edit & Diff`, `Drawer: File Read & Write`, `Drawer: Web Search & Fetch`, `Drawer: Search Code`, `Drawer: Browser / Computer Use`, `Drawer: Memory, MCP & Generic Tools`).

## [0.1.172] - 2026-12-12

Upgraded Zenko Read Aloud TTS to **fast sentence-by-sentence pipelined output-markdown synthesis** (zero wait for full-message rendering), replaced the horizontal progress line with a **live theme-accent animated soundwave equalizer**, ensured Read Aloud stays cleanly visible in the WebUI, and widened assistant message bubbles to align pixel-for-pixel with the chat input box.

### Improved
- **Sentence-by-Sentence Pipelined Output Markdown TTS (`webui/src/lib/voice.ts`, `webui/src/hooks/use-chatcn-read-aloud.ts`, `crates/zenko-providers/src/{native_voice,voice}.rs`, `Cargo.toml`):**
  - Added deterministic `extractSpokenMarkdown` & `splitSpokenSentences` cleaners that extract **only the final output markdown** (stripping `<thought>`/`<thinking>` blocks, fenced code blocks, pipe tables, raw `http(s)://` URLs, and markdown syntax) into crisp short sentences (~40–190 chars).
  - Upgraded `useChatcnReadAloud` to synthesize **one sentence at a time with automatic 1-sentence lookahead prefetch** — the first sentence starts speaking immediately while the next sentence synthesizes in parallel for gapless playback, with clean `AbortController` cancellation and automatic `blob:` URL revocation.
  - Made Kokoro `g2p_us` / `g2p_gb` lazy-initialized, tightened `KOKORO_MAX_CHUNK_TOKENS` (`450 → 260`), and added `opt-level = 3` for `misaki-rs`, `rustfft`, `candle-nn`, and `candle-transformers` across build profiles.
- **Animated Soundwave Read Aloud UI & Visibility (`webui/src/components/ui/chatcn/read-aloud.tsx`, `webui/src/index.css`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Removed the legacy horizontal progress bar line (`h-[3px]`) and replaced it with a live 5-bar theme-accent equalizer (`ReadAloudWave`) with distinct `Preparing`, `Speaking`, and `Paused` states plus live sentence counter (`1/5`), elapsed clock, and speed toggle.
  - Integrated all 4 Read Aloud trigger variants directly into `ReadAloud` with crisp theme-bordered surfaces and ensured Read Aloud renders in `ChatStream` even when message actions are toggled off, plus bumped bottom transcript clearance (`pb-48`).
- **Full-Width Assistant Message Alignment (`webui/src/components/ui/chatcn/{message,message-error}.tsx`):**
  - Removed the hardcoded `max-w-[68ch]` clamp from assistant `MessageContent` and `MessageError` (`w-full max-w-none`) so assistant replies span the exact same right-edge width as the chat input box across all width presets and custom widths.

## [0.1.171] - 2026-12-12

Upgraded Zenko's Chat Composer voice message & dictation UI with **5 new modular, theme-synchronized voice recorder styles** (`Morph Voice Input`, `BeUI Voice Note`, `Full-Composer Voice Deck`, `Assistant-UI Composer Voice`, and `Tweenly AI Recorder`), powered by a shared live Web Audio `AnalyserNode` recording controller and full Appearance Studio customization.

### Added
- **Unified Live Voice Recorder Engine (`webui/src/components/chat/voice/useVoiceRecorder.ts`):**
  - Centralized dual-engine STT (`native_rust` 4-bit Whisper, `browser` live `SpeechRecognition` with interim transcript streaming, `groq`, `sarvam`, `deepgram`, `openai`, `local_server`) with real-time Web Audio `AnalyserNode` frequency bins and scrolling amplitude history.
  - Added full recording controls including **Pause / Resume**, **Discard (`Escape` or Trash/X without transcribing)**, post-transcription confirmation checkmark flash, and optional **Scrubbable Playback Review** before transcribing.
- **5 New Chat Composer Voice Recorder UIs (`webui/src/components/chat/voice/VoiceComposerDeck.tsx`, `webui/src/components/chat/VoiceMicButton.tsx`, `webui/src/components/chat/PromptComposer.tsx`):**
  - **Morph Voice Input (`morph_voice_pill`):** Circular mic pill that smoothly morphs via `motion/react` `layout` into a rotating accent stop square, 12-bar reactive frequency visualizer, `MM:SS` timer, and quick discard button.
  - **BeUI Voice Note (`beui_voice_note`):** Spring-unfolding full-composer recording bar with discard (`Trash2`), pulsing accent dot + timer, left-fading scrolling live waveform strip, and accent send/transcribe trigger.
  - **Full-Composer Voice Deck (`composer_deck_recorder`):** Swaps the composer textarea cleanly into a centered pulsing timer + full-width 32-bar reactive waveform deck with live interim preview and discard/stop controls.
  - **Assistant-UI Composer Voice (`assistant_ui_composer_voice`):** Minimal inline 14-bar voice composer row with pulsing accent dot, live interim transcript, ink-pill stop control, and shimmering `Transcribing…` settling state.
  - **Tweenly AI Recorder (`tweenly_ai_recorder`):** Morphing spring capsule with live waveform, timer, pause/resume, cancel & check, transitioning into an interactive scrubbable playback review row before transcribing.
- **Appearance Studio Wiring (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `webui/src/lib/types.ts`):**
  - Exposed all 9 voice dictation & recorder styles under **Chat Page → Composer & Controls → Voice Dictation & Recorder (`prompt_voice_mic`)** with live single-frame Idle, Recording, Transcribing, and Playback Review previews plus independent Border, Corner Radius & Background chrome.
  - Strict 60/30/10 global theme inheritance across all variants (zero hardcoded hex/palette tokens, deterministic SSR-safe waveform curves, unified `Tooltip`).

## [0.1.170] - 2026-12-12

Optimized Zenko's built-in pure-Rust Candle Voice engine for **ultra-low RAM usage**: switched default local STT to **4-bit `Whisper Tiny EN (Q4_0 GGUF)` (`25 MB` on disk, ~95 MB active RAM)**, added **one-time Kokoro `.pth → mmap .safetensors` caching** (eliminating the ~650 MB Pickle load spike and halving cold reload latency), and added **per-engine automatic RAM unload policies** (`Immediate 0 MB idle` / `30s` / `1m` / `5m`).

### Improved
- **4-Bit Pure-Rust STT & Kokoro `mmap` Safetensors Cache (`crates/zenko-providers/src/native_voice.rs`, `crates/zenko-core/src/{config,constants}.rs`):**
  - Defaulted built-in local STT to `whisper-tiny-en-q4` (24.5 MB Q4_0 GGUF, ~1.49 s cold on CPU) while keeping `whisper-tiny-en-q8` (42 MB) and `whisper-base-en` (145 MB) selectable in Settings.
  - Added automatic one-time conversion of `kokoro-v1_0.pth` to flat memory-mapped `kokoro-v1_0.safetensors` (deleting the legacy `.pth` after atomic rename so disk stays ~317 MB, slashing cold reload time by 2× and removing the Pickle temporary RAM spike).
  - Added `tts_idle_unload_secs` & `stt_idle_unload_secs` (default `30s`, supports `0` for immediate post-call drop to **0 MB idle RAM**) backed by zero-polling one-shot Tokio timers.
- **Minimal Settings RAM Policy Controls (`crates/zenko-webui/src/api/voice.rs`, `webui/src/{lib/voice,components/views/{TtsSettingsPanel,SttSettingsPanel}}.tsx`):**
  - Added a compact **RAM Unload** dropdown (`Immediate (0 MB idle)`, `After 30 seconds`, `After 1 minute`, `After 5 minutes`) inside both **Text-to-Speech (TTS)** and **Speech-to-Text (STT)** Settings pages.

## [0.1.169] - 2026-12-12

Replaced the temporary Python local voice sidecar with **100% Pure-Rust In-Process Candle TTS & STT** compiled directly into Zenko (zero Python, zero `espeak-ng`, zero FFmpeg, zero OpenSSL) and split Settings into two minimal, focused **Text-to-Speech (TTS)** and **Speech-to-Text (STT)** pages.

### Added
- **In-Process Pure-Rust Candle Voice Engine (`crates/zenko-providers/src/native_voice.rs`, `crates/zenko-providers/src/voice.rs`):**
  - **Built-in English TTS (`native_rust`):** Pure-Rust **Kokoro-82M** via `any-tts` on `candle 0.10.2` with in-tree pure-Rust English G2P (zero `espeak-ng`, 8 US/UK voices: `af_heart`, `af_bella`, `af_sarah`, `af_nova`, `am_michael`, `am_adam`, `bf_emma`, `bm_george`).
  - **Built-in English STT (`native_rust`):** Pure-Rust **Whisper Tiny EN** (`Q8_0` ~42 MB / `Q4_0` ~24 MB GGUF) and **Whisper Base EN** (~145 MB Safetensors) on `candle-transformers 0.10.2`, with deterministic Slaney Mel filterbank math, pure-Rust PCM/float WAV decoder, and repetition loop guard.
  - **Zero-Idle-RAM Lazy Cache:** Weights load on first request, auto-evict after 5 minutes idle, and expose instant in-process **Unload RAM** via `POST /api/voice/local/control`.
  - **Multi-File `rustls` Model Downloader (`crates/zenko-core/src/registry.rs`, `crates/zenko-webui/src/api/voice.rs`):** One-click download/delete of complete Hugging Face model bundles directly into `<data_dir>/models/voice/<id>/`.
- **Browser-Side 16 kHz Mono WAV Capture (`webui/src/lib/voice.ts`):**
  - Converts browser `MediaRecorder` recordings to clean 16 kHz mono PCM WAV via `AudioContext` + `OfflineAudioContext` so the Rust backend needs zero FFmpeg or C codec bindings.
- **Minimal Separated Settings Pages (`webui/src/components/views/{TtsSettingsPanel,SttSettingsPanel,SetupView}.tsx`, `crates/zenko-core/src/studio_schema/mod.rs`):**
  - Split **Voice (TTS & STT)** into two focused minimal Settings pages: **Text-to-Speech (TTS)** (with **Test Voice**, Voice + Speed controls, contextual local model download, and contextual single-provider API key) and **Speech-to-Text (STT)** (with live inline **Test Mic** recorder, tiny 24–42 MB local Whisper selector, and contextual API key).

### Removed
- Removed temporary Python local voice sidecar scripts (`scripts/zenko_voice_server.py`, `scripts/install_local_voice.sh`) and merged `VoiceSettingsPanel.tsx` to preserve Zenko's single-binary Zero-Python architecture.

## [0.1.168] - 2026-12-12

Shipped the unified **Local CPU Voice Engine** (zero-PyTorch ONNX + CTranslate2 for **English & Tamil (`தமிழ்`)**) with automated installation, `systemd --user` service wiring, idle RAM eviction, and live WebUI status & controls.

### Added
- **Unified Local CPU Voice Server & Installer (`scripts/zenko_voice_server.py`, `scripts/install_local_voice.sh`):**
  - OpenAI-compatible local HTTP engine on `127.0.0.1:8880` serving `GET /health`, `POST /v1/audio/speech`, `POST /v1/audio/transcriptions`, and `POST /v1/unload`.
  - **English TTS:** `kokoro-onnx` (`kokoro-v1.0.int8.onnx` + `voices-v1.0.bin`) with selectable voices (`af_heart`, `af_bella`, `af_sarah`, `af_nova`, `am_michael`, `am_adam`, `bf_emma`, `bm_george`).
  - **Tamil (`தமிழ்`) TTS:** `sherpa-onnx` VITS (`mms-tts-tam` ONNX) plus deterministic mixed English+Tamil Unicode segmentation stitched cleanly at 24 kHz WAV.
  - **English/Auto/Tanglish STT:** `faster-whisper` (`Systran/faster-whisper-small`, CTranslate2 INT8 + Silero VAD + ffmpeg/PCM 16 kHz decoder).
  - **Dedicated Tamil STT:** `abishek-aiml/ada-stt-tamil-74m` (CTranslate2 INT8, `without_timestamps=True`, sub-second CPU transcription, auto-routed on `ta`/`ta-IN` or detected Tamil speech).
  - **Low-RAM Discipline:** Lazy model loading (~71 MB idle RSS), automatic 5-minute idle weight eviction, and `malloc_trim(0)` heap trimming back to Linux.
  - Auto-generates and enables `~/.config/systemd/user/zenko-voice.service` when `systemd --user` is active.
- **Zenko Local Engine Wiring (`crates/zenko-core/src/{constants,config,registry}.rs`, `crates/zenko-providers/src/voice.rs`, `crates/zenko-webui/src/{api/voice,lib}.rs`, `webui/src/{lib/voice,components/views/VoiceSettingsPanel}.tsx`):**
  - Unified local default TTS & STT endpoints on `http://127.0.0.1:8880`, added `VOICE_KOKORO_VOICES` registry, `faster-whisper-small` catalog entry, recursive bundle disk-size detection, and direct WAV requests for zero-transcode local TTS playback.
  - Added `GET /api/voice/local/status` and `POST /api/voice/local/control` (`start`, `stop`, `unload`, supporting both `systemd --user` and PID-file lifecycles).
  - Added the live **Local CPU Voice Engine** status & control card inside **Settings Studio → Voice (TTS & STT)** showing online/RAM status, per-model EN/தமிழ் readiness badges, one-click **Use Local TTS + STT**, **Start/Stop/Unload RAM**, and Kokoro voice selector.

## [0.1.167] - 2026-12-12

Added full **Voice (TTS + STT)** support for **English & Tamil (`தமிழ்`)** across the Chat Composer Mic button, assistant **Read Aloud**, Appearance Studio, and a dedicated **Settings Studio → Voice (TTS & STT)** panel with free cloud providers, pure-Rust **Microsoft Edge Neural TTS**, encrypted vault API keys, and a curated **Local Small CPU Model** Hugging Face download manager.

### Added
- **Pure-Rust Voice Synthesis & Transcription Engine (`crates/zenko-providers/src/voice.rs`, `crates/zenko-core/src/{config,constants,registry}.rs`, `crates/zenko-webui/src/api/voice.rs`):**
  - **Text-to-Speech (TTS):** Pure-Rust `rustls` WebSocket **Microsoft Edge Neural TTS** (100% free, zero API key, automatic Tamil script `U+0B80..=U+0BFF` voice routing between `en-US-AriaNeural` / `en-IN-NeerjaNeural` and `ta-IN-PallaviNeural` / `ta-IN-ValluvarNeural`), **Sarvam AI Bulbul** (`bulbul:v2` Tamil + Indian EN), **Deepgram Aura-2**, **Local CPU Server** (`/v1/audio/speech`), **OpenAI TTS**, and **Browser Web Speech**.
  - **Speech-to-Text (STT):** **Browser Live Dictation** (EN + `ta-IN`), **Groq Whisper Turbo** (`whisper-large-v3-turbo`, free tier), **Sarvam AI Saarika/Saaras** (Tamil & Tanglish), **Deepgram Nova-3**, **Local CPU Server** (`/v1/audio/transcriptions`), and **OpenAI Whisper**.
  - **Local Small CPU Model Manager (`VOICE_LOCAL_MODEL_CATALOG`):** Curated Hugging Face links, disk install detection under `<data_dir>/models/voice/`, and one-click direct download/removal for **Kokoro-82M ONNX INT8**, **Kyutai Pocket-TTS**, **Meta MMS-TTS Tamil (VITS)**, **Ekam Libra-TTS**, **Whisper Small GGML q5_1**, **AI4Bharat IndicConformer INT8**, and **Ada STT Tamil 74M**.
  - Added `GET/PATCH /api/voice/config`, `POST /api/voice/tts`, `POST /api/voice/stt`, `POST /api/voice/models/{id}/download`, and `DELETE /api/voice/models/{id}` endpoints with encrypted ChaCha20-Poly1305 vault key storage (`GROQ_API_KEY`, `SARVAM_API_KEY`, `DEEPGRAM_API_KEY`, `VOICE_CUSTOM_API_KEY`).
- **Chat Composer Dictation Mic & Upgraded Read Aloud (`webui/src/lib/voice.ts`, `webui/src/components/chat/{VoiceMicButton,PromptComposer,ChatStream}.tsx`):**
  - Added dual-engine `<VoiceMicButton>` inside the composer (live Browser SpeechRecognition or `MediaRecorder` → `/api/voice/stt` with pulsing waveform & recording timer, optional auto-send, and themed `Mic`/`MicOff` icons).
  - Wired `<ReadAloud>` in `ChatStream` to synthesize audio via `/api/voice/tts` (stripping markdown fences/links cleanly) whenever a server/neural/local TTS provider is selected, with Tamil auto-detection for Browser Speech mode too.
- **Voice Settings & Appearance Studio Controls (`webui/src/components/views/{VoiceSettingsPanel,SetupView,ChatCnStudioPreviews}.tsx`, `crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`):**
  - Added **Settings Studio → Intelligence & Economy → Voice (TTS & STT)** with live **Test EN** and **Test தமிழ்** synthesis playback buttons, provider cards, voice selectors, encrypted key inputs, and the Local CPU Model Manager.
  - Added **Voice Dictation Mic** (`prompt_voice_mic`) under **Appearance Studio → Chat Page → Composer & Controls** with 4 variants (`Ghost Mic Icon`, `Labeled Voice Pill`, `Accent Tint Orb`, `Live Waveform Pill`) and independent Border, Corner Radius & Background chrome.

## [0.1.166] - 2026-12-12

Built **ZenkoSuggest** — an ultra-fast, offline-first 2-Tier Hybrid **Inline Ghost-Text Autocomplete** system for the Chat Composer with Appearance Studio customization and a dedicated Settings Studio control panel.

### Added
- **ZenkoSuggest Rust Engine (`crates/zenko-runtime/src/suggest.rs`, `crates/zenko-memory/src/sqlite/sessions.rs`, `crates/zenko-core/src/{config,constants}.rs`, `crates/zenko-webui/src/api/suggest.rs`):**
  - **Tier-1 Local Engine (<3 ms, <5 MB RAM, 100% offline):**
    1. **Recency + Frequency + Workspace-Weighted History Prefix Matcher** (`source: "history"`) over recent SQLite user prompts.
    2. **Parameterized `<file>` Workspace & Knowledge Graph Slot Templates** (`source: "workspace_slot"`) completing live workspace paths, basenames, and Knowledge Graph titles.
    3. **Interpolated Kneser-Ney Phrase Graph** (`source: "phrase_graph"`, order 4 → 3 → 2 backoff with distinct-left-context diversity) supporting both mid-word and natural multi-word continuations without random word-salad.
  - **Tier-2 Optional Fast AI Pause Fallback (`source: "fast_ai"`):** In `Hybrid` or `AiOnly` mode, triggers a bounded 32-token / 4-second fast-model continuation only after a typing pause when Tier-1 confidence is low.
  - Added `POST /api/suggest`, `GET /api/suggest/config`, and `PATCH /api/suggest/config` endpoints plus persisted `[autocomplete]` config in `zenko.toml`.
- **Inline Ghost-Text Composer & Zero-Flicker UX (`webui/src/components/chat/{SmoothCaretTextarea,PromptComposer}.tsx`, `webui/src/components/ui/chatcn/prompt-input.tsx`):**
  - Added subpixel-aligned inline ghost-text mirror layer synced with textarea scroll & caret-at-end state, zero-flicker synchronous prefix slicing while typing, **`Tab`** full-accept, **`→` / `Alt+→`** word-by-word accept, and **`Esc`** dismiss.
- **Appearance Studio & Settings Studio Integration (`crates/zenko-core/src/{ui,studio_schema/mod,studio_schema/tree}.rs`, `webui/src/components/views/{ChatCnStudioPreviews,AutocompleteSettingsPanel,SetupView}.tsx`):**
  - Added **`Ghost-Text Autocomplete`** (`composer_autocomplete`) in **Appearance Studio → Chat Page → Composer & Controls** with 5 styles (`Muted Ghost`, `Italic Whisper`, `Accent Tint`, `Shimmer Sweep`, `Dashed Underline`), opacity slider (`25%–80%`), 4 hint keycap styles (`Tab`, `→`, `Tab · Source`, `Hidden`), and independent Border, Corner Radius & Background chrome.
  - Added **`ZenkoSuggest Autocomplete`** page in **Settings Studio → Intelligence & Economy** with live index telemetry, engine mode selector (`ZenkoSuggest Local`, `2-Tier Hybrid`, `Fast AI Only`, `Off`), layer toggles, history depth slider, fast-model override, and an interactive live tester.

## [0.1.165] - 2026-12-12

Added full **Chat Composer Attachments** (`Ctrl+V` clipboard image/file paste, OS file & folder upload pickers, drag-and-drop, live workspace file & folder search, click-to-zoom lightbox, end-to-end multimodal vision & document backend wiring, and dedicated Appearance Studio customization based on **Assistant-UI `elements/composer-attachments`**) and unified **Global Tooltips** so the Chat Input Box and Chat Page strictly inherit Foundations -> Tooltips & Hover Hints.

### Added
- **Assistant-UI `elements/composer-attachments` & Multi-Variant Attachment Strip (`webui/src/components/assistant-ui/elements/composer-attachments.tsx`, `webui/src/components/chat/{PromptComposer,ChatStream}.tsx`):**
  - Added `ComposerAttachmentsStrip` with click-to-zoom image lightbox, MIME/extension icon badges, byte-size & workspace-path metadata, remove pills, and 4 Studio-customizable variants: **`Assistant-UI Composer Attachments`** (default), **`ChatCN Compact File Cards`**, **`UIStacks Attachment Strip`**, and **`Minimal Inline Pills`**, plus independent Border, Corner Radius & Background chrome (`composer_attachments` under Chat Page -> Composer & Controls).
  - Enabled **`Ctrl+V` paste** of screenshots/images/files (reading both `clipboardData.files` and `clipboardData.items`), **drag-and-drop**, **Upload Files**, **Upload Folder** (`webkitdirectory`), and **live Workspace Files & Folders Search** (`All` / `Files` / `Folders` filter tabs) inside the composer Attach popover.
  - Displayed sent user attachments cleanly above/inside user message bubbles in `ChatStream` (allowing attachment-only turns even with empty text).
- **End-to-End Backend Attachments & Workspace File Search (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`, `crates/zenko-webui/src/api/{attachments,sessions}.rs`, `crates/zenko-webui/src/lib.rs`):**
  - Added `UserAttachment` / `UserAttachmentKind`, bounded attachment persistence under `<data_dir>/attachments/<session_id>/`, canonical path-traversal checks for workspace picks, `GET /api/sessions/{id}/attachments/{file}` preview serving, and bounded BFS `GET /api/workspace/files` search (skipping `.git`, `target`, `node_modules`, `dist`).
  - Wired user-attached images directly into `ChatMessage.images` (`zenko_core::ImageAttachment`, capped to the latest 4 images per turn) for vision-capable models and injected structured `<attached_files>` metadata & bounded UTF-8 excerpts for text/code/workspace attachments.

### Fixed
- **Global Tooltip Inheritance on Chat Box & Chat Page (`webui/src/App.tsx`, `webui/src/components/ui/chatcn/tooltip.tsx`, `webui/src/lib/api.ts`, `crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Removed the nested chat-scoped `<ZenkoTooltipProvider override={...}>` wrapper and duplicate `chatcn_tooltips` Studio subcomponent so every tooltip on the Chat Input Box (including `ZMode`, `Attach`, `Model Picker`, and `Send`) and Chat Page inherits the single Global Tooltip settings (`surface.tooltip_style`, `tooltip_shape`, `tooltip_motion`, `show_hover_hints`, and `hover_hints` chrome).

## [0.1.164] - 2026-12-12

Fixed **Sources** trigger label wrapping (`Source\ns`), removed the redundant `TurnResearchProgress` block under `Worked for`, eliminated horizontal scrolling & duplicate target labels in **Assistant-UI Tool Call** inside Vertical Stream `Worked For: Agent Activity`, restored full per-row **Agent Tree Rail** connector lines across all 14 tool call variants (`BeautifulUI Tool Chips`, `BeUI Agent Activity`, `KokonutUI Tool Calls`, `ChatCN Trace`, `shadcn Trace`, `Assistant-UI Timeline/Run Activity`, etc.), removed nested `"Ran N tools"` / `"Used N tools"` click gates inside tool lists, and promoted **`BeUI "Ran N tools"`** and **`KokonutUI "Used N tools"`** into dedicated **`Worked For: Agent Activity Box`** customization styles.

### Added
- **Dedicated `Worked For: Agent Activity Box` Trigger Styles (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/lib/types.ts`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Added `OPT_WORKED_FOR_ACTIVITY_STYLE` with **`BeUI "Ran N tools"`** (`beui_ran_tools`) and **`KokonutUI "Used N tools"`** (`kokonut_used_tools` with overlapping circular tool icons from the turn) alongside `Structured Box`, `Minimal Line`, `Compact Pill`, `Accent Left Rail`, and `Subtle Glass` — customizable directly on `Worked For: Agent Activity Box` and echoed in Vertical Stream's live activity header.

### Changed & Fixed
- **Per-Tool Agent Tree Rail Across All 14 Tool Call Variants (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/beautifului/BeautifulUiKit.tsx`):**
  - Updated `buildFlatRailItems` to emit one `TreeRailRow` per individual tool call across every `chatcn_tool_variant`, restoring crisp curved/hierarchy/straight/dotted/node connector lines for `beautifului_tool_chips` (with new `inline` prop), `beui_activity`, `kokonut_tool_calls`, `chatcn_trace`, `chatcn_trace_group`, `shadcn_trace`, `aui_tool_timeline`, and `aui_run_activity`.
  - Removed nested collapsible `"Ran N tools"` (`BeuiAgentActivity`) and `"Used N tools"` (`KokonutAIToolCalls`) wrappers inside tool lists so every tool call renders directly on the rail and expands on a single click.
- **Zero Horizontal Overflow & Deduplicated `Assistant-UI Tool Call` Labels (`webui/src/components/assistant-ui/elements/tool-call.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Passed `label={desc.verb}` (instead of repeating `target.text` in both label and query pill) to `<AuiToolCall>`, constrained trigger & query pill width with `min-w-0 max-w-full overflow-hidden truncate`, and enforced `overflow-x-hidden` on `WorkedForActivityScrollBody`, `VerticalScrollableToolsFeed`, `WorkedForThoughtsStreamBody`, and `TreeRailRow`.
- **Sources Label Single-Line Fix (`webui/src/components/beui-kit/components/agents/citations.tsx`, `webui/src/components/chat/ChatStream.tsx`):**
  - Added `whitespace-nowrap shrink-0 [overflow-wrap:normal]` to `BeuiCitations`'s `"Sources"` trigger and `[overflow-wrap:normal]` on `turn-sources-drawer` so `MessageContent`'s `[overflow-wrap:anywhere]` can never split `"Sources"` onto two lines.
- **Removed Redundant Research Progress Block (`webui/src/components/chat/{AgentResponseFlow,ZenkoActivityBadges}.tsx`, `crates/zenko-core/src/studio_schema/{tree,mod}.rs`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Removed `<TurnResearchProgress>`, the `chatcn_research_progress` Studio entry, and dead `webui/src/components/ui/chatcn/research-progress.tsx` so web searches and fetches appear cleanly once as specialized tool calls inside `Agent Activity`.

## [0.1.163] - 2026-12-12

Wired the remaining high-value live **ChatCN** components (`ResearchProgress`, `AgentCard`, `FileCard`) plus full Studio variant and independent per-component chrome dispatch across every specialized tool renderer, and decluttered Appearance Studio & the WebUI codebase by removing **16 duplicated or preview-only Studio entries** and **11 dead zero-import ChatCN component files**.

### Added & Wired Live
- **Live Multi-Step `ResearchProgress` (`webui/src/components/chat/{ZenkoActivityBadges,AgentResponseFlow}.tsx`):**
  - Added `<TurnResearchProgress>` automatically surfacing live phase tracking (`Searching` -> `Reading` -> `Writing` -> `Complete`), discovered/read source counts, and expandable search/read activity during multi-step web research turns (`zsearch`, `web_search`, `zcrawl`, `web_fetch`, `research_vault`) and inside expanded `Worked for` drawers.
  - Honors `chatcn_research_variant` (`card`, `plain`, `ai_elements_cot` -> `AiElementsChainOfThought`) and independent `component_chrome.chatcn_research_progress` border/radius/background overrides.
- **Live `AgentCard` & `FileCard` Tool Renderers (`webui/src/components/chat/ChatCnToolRenderer.tsx`):**
  - Wired `agent_list`, `agent_wait`, `agent_kill`, `agent_worktree`, and `orchestrate_control` to `<AgentCard>` / `<AiElementsAgent>` (with deterministic multi-agent roster parsing, `card` / `row` / `ai_elements_agent` variants, and `component_chrome.chatcn_agent_card`).
  - Wired `desktop_open` / `open_file` / `export_file` and deliverable non-code artifacts written by `file_write` (`.pdf`, `.png`, `.svg`, `.csv`, `.xlsx`, `.zip`, `.docx`, `.pptx`, `.html`, etc.) to `<FileCard>` / `<UiStacksAttachment>` / `<BeuiFileTree>` with inline text preview dialogs and `component_chrome.chatcn_file_card`.
- **Full Studio Variant & Per-Component Chrome Propagation Across Specialized Tools (`webui/src/components/chat/{ChatCnToolRenderer,AgentResponseFlow}.tsx`):**
  - Passed `chatSlot` directly into `ChatCnToolRenderer` so live `TestResults` (`chatcn`, `ai_elements_tests`, `compact`), `StackTrace` (`card`, `compact`, `ai_elements_stack`), `RetrievedChunks` (`score`, `aui_retrieval_chunks`, `rank`, `compact`), `BackgroundRun` (`card`, `row`, `ai_elements_queue`), `Handoff` (`card_banner`, `arrow_pill`, `timeline_step`, `minimal_inline`), `CommitCard` (`chatcn`, `ai_elements_commit`), and every `Tool:*` card immediately reflect their selected Studio variant and independent border/radius/background chrome.

### Removed (Deduplication & Dead-Code Cleanup)
- **Removed 16 Duplicated or Unwired Preview-Only Studio Entries (`crates/zenko-core/src/studio_schema/{tree,mod}.rs`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews}.tsx`):**
  - Deduplicated and removed `chatcn_message_parts`, `chatcn_mention_menu`, `chatcn_slash_menu`, `chatcn_mode_switcher`, `uistacks_prompt_attachments`, `uistacks_mention_prompt`, `uistacks_redacted_text`, `chatcn_follow_ups`, `chatcn_confirmation_card` (covered by `Tool Approval & Approval Card`), `chatcn_generation_stats` (covered by `Turn Telemetry & Metadata` + `Cost Display`), `ai_elements_file_tree` (covered by `Changed Files & File Tree`), `uistacks_review_stack`, `ai_elements_artifact`, `ai_elements_schema`, `ai_elements_env`, and `ai_elements_package`.
- **Deleted 11 Dead Zero-Import ChatCN Component Files (`webui/src/components/ui/chatcn/`):**
  - Removed unused `attachment.tsx`, `citation.tsx`, `model-picker.tsx`, `reasoning-effort.tsx`, `message-parts.tsx`, `mention-menu.tsx`, `slash-menu.tsx`, `mode-switcher.tsx`, `follow-ups.tsx`, `confirmation-card.tsx`, and `generation-stats.tsx`.

## [0.1.162] - 2026-12-12

Fixed live streaming Markdown alignment & formatting across all streaming styles, bundled offline **KaTeX Math** with full inline `$...$` / `\( ... \)` and display `$$...$$` / `\[ ... \]` rendering plus Tier-1 agent formatting guidance, eliminated the "eye-close" transition blink across all 3 **Agent Working Modes**, fixed **Model Picker** popover clipping via `document.body` portal and added trigger button customization (**Button Style**, **Show Provider Name**, **Show Model Icon**), wired **Interleaved** mode to respect the selected **Reasoning Stream** (`Transitions.dev`), unified **User Message Bubble** Copy/Edit actions on the same row as the timestamp, fixed sticky table header overlap with opaque theme surface fills, replaced tall native scrollbars on tables and the chat viewport with compact draggable pill scrollbars, fixed **Left Menubar** customization across all 5 frame styles & collapsed rail while removing the unused **Workspace Profile Menu**, and wired 5 additional **ChatCN** components (`TestResults`, `StackTrace`, `RetrievedChunks`, `BackgroundRun`, `Handoff`) plus real Zenko tool mappings.

### Added
- **Deterministic Offline KaTeX Math Engine (`webui/src/lib/markdown-math.ts`, `webui/src/main.tsx`, `webui/src/components/ui/chatcn/{math,markdown}.tsx`):**
  - Added zero-regex deterministic `normalizeBlockMathFences` + `remarkZenkoMath` plugin parsing inline `$...$` (currency-safe, skips code blocks & spans), `\( ... \)`, display `$$...$$`, and `\[ ... \]` alongside ```math``` / ```latex``` / ```tex``` fences.
  - Bundled `katex/dist/katex.min.css` directly into `webui/dist` (`configureMath({ stylesheet: false })`) with synchronous module caching so formulas render offline on the very first frame without external CDN latency or flicker.
  - Added `RICH_UI_FORMATTING_POLICY` (`crates/zenko-core/src/constants.rs`, `crates/zenko-memory/src/snapshot.rs`) to Zenko's Tier-1 `<environment>` so the agent naturally formats math in LaTeX, diagrams in ```mermaid```, structured comparisons in GFM tables, typed code fences, and inline numbered web citations.
- **Model Picker Trigger Button Customization (`crates/zenko-core/src/{ui.rs,studio_schema/tree.rs}`, `webui/src/lib/{types,api}.ts`, `webui/src/components/chat/{ModelPicker,PromptComposer}.tsx`):**
  - Exposed `model_trigger_chrome` (**Model Button Style**), `model_picker_show_provider` (**Show Provider Name**), and `model_picker_show_icon` (**Show Model Icon**) directly inside Appearance Studio's **Model Picker & Menu** panel and wired them into the live composer trigger pill and Studio preview.
- **Reusable Compact Vertical Scrollbar Pill (`webui/src/components/ui/CompactScrollThumb.tsx`):**
  - Added zero-idle-CPU `<CompactScrollOverlay>` clamping vertical pill thumb height (`22–36px` on tables, `28–44px` on the main chat viewport) with pointer dragging and track click-to-jump, replacing oversized native browser scrollbars on both Markdown tables (`table.tsx`) and the website right-side chat viewport (`conversation.tsx`, `message-scroller.tsx`).
- **Live ChatCN Tool Renderers (`webui/src/components/chat/ChatCnToolRenderer.tsx`):**
  - Wired `TestResults` (`cargo test`/`vitest`/`jest`/`pytest` suites), `StackTrace` (failed command stack traces), `RetrievedChunks` (`zsearch_recall`, `knowledge_catalog`, `project_brain`, `research_vault`, `session_search`), `BackgroundRun` (`job_*`, `goal_loop`), and `Handoff` (`agent_message`), plus mapped Zenko's native `hash_edit`, `code_search`, `memory_tool`, `spawn_agent`, and `script_block` tool names to their dedicated specialized cards.

### Changed & Fixed
- **Structured Streaming Markdown & Zero-Glitch Agent Working Modes (`webui/src/components/chat/{AgentResponseFlow,ChatStream}.tsx`, `webui/src/index.css`):**
  - Kept `<Markdown>` continuously mounted across every `streaming_style` (`aui_streaming_text`, `rareui_streaming`, `transitions_stream`, `aicss_streaming_text`, `smoothui_response`, `interior_stream`, `kobra_stream`, `easeui_stream`, `beui_streaming`, `chatcn_streaming_text`) with smooth GPU arrival animations so headings, lists, math, code blocks, and tables never flatten or split word-by-word while streaming.
  - Eliminated the "eye-close" blink across all 3 Agent Working Modes (`interleaved`, `calm_status`, `vertical_stream`) by disabling `starting:opacity-0` on assistant `<Message>` remounts, keeping the final-answer `<Markdown>` anchored in a stable tree slot, and adding smooth `motion` height/opacity transitions on `PhaseWorkBlock`, `CompletedWorkedForDrawer`, and `WorkedForSubgroup`.
  - Restricted single-line snippet rendering in `markdown.tsx` to shell languages/commands so single-line plain-text math fences never render as `$ ` terminal commands.
- **Model Picker Portal & Unclipped Rim Loader (`webui/src/components/chat/{ModelPicker,ComposerRimLoader}.tsx`):**
  - Portalled `ModelPicker`'s dropdown to `document.body` with viewport-clamped fixed anchoring and isolated `overflow-hidden` inside `ComposerRimLoader` (`conic_sweep`, `shimmer_top_bar`) strictly to decorative overlay spans so the provider/model list is never clipped down to just the bottom Reasoning Effort footer.
- **Interleaved Mode Reasoning Stream (`webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Wired `ThoughtTreeRow` in `interleaved` mode to honor `chatcn_reasoning_stream_style` (defaulting to `transitions_reasoning`) during live thinking and when Thinking Style is `minimal`.
- **User Bubble Same-Row Actions & Opaque Sticky Table Headers (`webui/src/components/chat/ChatStream.tsx`, `webui/src/components/ui/chatcn/table.tsx`, `webui/src/components/easeui/table.tsx`, `webui/src/components/halaska/halaska-kit.tsx`, `webui/src/components/uistacks/chat-primitives.tsx`):**
  - Placed user message Copy, Edit, Branch, and Checkpoint actions inline on the same horizontal row alongside `"Just now"` (`data-slot="user-message-footer"`).
  - Replaced semi-transparent table header fills with opaque theme-surface fills (`color-mix(in srgb, var(--fg) 5%, var(--surface))`) across ChatCN, EaseUI, Halaska, and UIStacks tables so scrolled body rows never bleed through sticky headers.
- **Left Menubar Customization & Removal of Unused Workspace Profile Menu (`webui/src/components/chat/Sidebar.tsx`, `webui/src/components/views/StudioPreviews.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Propagated `sidebar_frame` chrome, border, and background overrides to ALL 5 sidebar frame layouts (`flush_border`, `floating_card`, `compact_rail`, `motion_brew_nav`, `responsive_sidebar`) and `inlinePreview`, added a dedicated `left_menubar_collapsed` Studio preview for **Collapsed Rail**, and removed the unused **Workspace Profile Menu** (`profile_menu`) from Appearance Studio and `Sidebar.tsx`.

### Verified
- `npx tsc --noEmit` (0 errors), `cargo test -p zenko-core studio_schema` (3/3), 88/88 SSR smoke tests (covering structured streaming Markdown + KaTeX math + currency/snippet guards, unclipped portalled Model Picker + trigger hide toggles, Interleaved Transitions.dev Reasoning Stream, single-row user bubble footer, opaque sticky table headers + compact scrollbars, Left Menubar all 5 frames + collapsed rail + Profile Menu removal, and all 5 newly wired ChatCN tool cards), and full `just verify`.

## [0.1.161] - 2026-12-11

Added full theme customization and scrollable stream viewports for the nested **Thoughts** and **Agent Activity** boxes inside completed **Worked for** drawers, upgraded live **Vertical Stream** mode so newer interim agent words cleanly replace earlier interim updates while working and reveal every interim note inside **Worked for** once complete, and removed the horizontal divider line beneath the `Thinking` header across all **Reasoning Stream** styles.

### Added
- **Customizable `Worked For: Thoughts Box` (`chatcn_worked_for_thoughts`) & `Worked For: Agent Activity Box` (`chatcn_worked_for_activity`) (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/lib/{types.ts,api.ts}`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added `worked_for_thoughts_style` and `worked_for_activity_style` with 5 declarative box styles (`card`, `minimal`, `pill`, `accent_rail`, `glass`) plus independent per-component Border, Corner Radius & Background chrome (`component_chrome.worked_for_thoughts` & `component_chrome.worked_for_activity`) in Appearance Studio under **Agent Work Flow & Canvas**.
  - Added dedicated `WorkedForThoughtsStreamBody` and `WorkedForActivityScrollBody` scrollable viewports: expanding **Thoughts** inside `Worked for` directly renders the user's scrollable **Reasoning Stream** (defaulting to Transitions.dev masked mono stream with left accent bar — zero double disclosure buttons), and expanding **Agent Activity** renders a smoothly scrollable **Tool Calls** list with soft vertical edge fade.

### Changed & Fixed
- **Live Vertical Stream Interim Agent Words Replacement (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - While the agent is working in `vertical_stream` mode, only the **latest** interim agent message displays below the tools feed — when new interim words arrive, earlier interim words are hidden automatically; once the turn completes, all interim notes collapse inside **Worked for** alongside `Thoughts` and `Agent Activity`, leaving only the final markdown output visible outside, and expanding **Worked for** reveals all interim notes in chronological order.
  - Updated Appearance Studio's `vertical_stream` mode preview with 3 interactive states (`Working (Note 1)`, `Working (Note 2)`, `Completed (Worked for)`) demonstrating live replacement and full disclosure.
- **Dividerless Reasoning Stream Headers (`webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/aicss/AiCssKit.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Removed the horizontal `border-t`/`border-b` divider lines beneath the `Thinking` header across all 5 **Reasoning Stream** styles (`transitions_reasoning`, `beui_agent_activity`, `aicss_thinking_reasoning`, `accent_rail_scroll`, `terminal_monologue`) as well as the vertical stream Tools feed and `WorkedForSubgroup` containers.

### Verified
- `npx tsc --noEmit` (0 errors), `cargo test -p zenko-core studio_schema` (3/3), 83/83 SSR smoke tests (including all 106 `chat_page` Studio previews, dividerless Reasoning Stream verification, live interim note replacement + complete `Worked for` disclosure, and all 5 `Worked For: Thoughts` / `Agent Activity` styles), and full `just verify`.

## [0.1.160] - 2026-12-11

Upgraded **Vertical Stream** mode into a bounded 5-line auto-scrolling **Thoughts** stream + 5-latest-calls auto-scrolling **Agent Activity** feed + interim agent words with completed work nested cleanly inside **Worked for** (`Thoughts` & `Agent Activity` disclosures), separated **Reasoning Stream** (defaulting to **Transitions.dev Reasoning Stream**) from **Thinking Style**, curated and deduplicated option lists across **User Message Bubble**, **Thinking Animation**, **Thinking Loader** (moving **BeUI Agent Progress** into Loader), **Live State Animation**, **Tool: Web Search**, **Subagent**, **Trace / Trace Group / Tool Call**, **Plan / Todo / Task / Checkboxes**, **Code Block / Command Block**, and **Tool: Code Exec**, and fixed **RareUI StreamingResponse** plus all specialized tool Studio previews.

### Added
- **Separated Reasoning Stream (`chatcn_reasoning_stream`) & Transitions.dev Default (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added independent `chatcn_reasoning_stream_style` (default `transitions_reasoning` — Transitions.dev Reasoning Stream) and per-component `component_chrome.reasoning_stream` alongside `Thinking Style` (`chatcn_reasoning` / `chatcn_reasoning_variant`) so live reasoning streams and collapsible thought disclosures customize independently.
  - Enhanced `TransitionsReasoningStream` with `headerNode` integration and a crisp 5-line (`104px`) auto-scrolling viewport with soft vertical fade mask that pauses auto-scroll when the user scrolls up/down.
- **Dedicated `Tool: Code Exec` Variant Selector (`chatcn_tool_code_exec_variant`):**
  - Separated `Tool: Code Exec` (`chatcn`, `chatcn_card`, `aui_code_runner`) cleanly from generic tool-result cards and command snippets, wired in both live `ChatCnToolRenderer` and Appearance Studio.

### Changed & Fixed
- **Vertical Stream Mode & Nested `Worked for` (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Bounded `VerticalScrollableThinkingStream` to 5 visible lines (`104px`) and `VerticalScrollableToolsFeed` to 5 latest tool calls (`146px`), both auto-scrolling smoothly while letting the user scroll freely up/down, followed by interim agent words below tools.
  - Updated `CompletedWorkedForDrawer` for `vertical_stream` so completed turns collapse all work inside **Worked for**, with thoughts tucked inside a collapsible **Thoughts** group and tool calls/compactions tucked inside a collapsible **Agent Activity** group, showing only clean final output markdown outside.
- **Curated Option Lists & Component Deduplication (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/chat/ThinkingActivityKit.tsx`, `webui/src/components/beui-kit/components/agents/loading-states/agent-progress.tsx`):**
  - **User Message Bubble:** Removed redundant border/fill duplicates (`chatcn_message`, `minimal_border`, `background_only`, `borderless_minimal`), keeping 6 distinct silhouettes.
  - **Thinking Animation:** Removed `uistacks_thinking_state`, `beautifului_thinking_state`, `kokonut_loading`, `aui_thinking_indicator`, and `typewriter_reveal`.
  - **Thinking Loader & Progress Bar:** Removed `aicss_orb`, `libraries_thinking_orb`, `halaska_orb`, `chatcn_motif`, `orbital_ring`, `beui_pro_thinking`, `kokonut_loading`, `bar_indeterminate`, `bar_pulse`, and `bar_segmented` (plus unused `thinking_orb_state`), and moved **BeUI Agent Progress** (`beui_progress`) here with compact 3×3 pulse matrix + tabular timer support.
  - **Live State Animation:** Removed `phase_stepper`, `terminal_status`, `aui_run_activity`, `uistacks_thinking_state`, `uistacks_generation_progress`, `badge`, `live_bar`, and moved `beui_progress` to Thinking Loader.
  - **Tool Call, Trace & Activity:** Merged standalone `Trace` and `Trace Group` into unified **Tool Call, Trace & Activity** (`chatcn_tool_call`) with live `chatcn_trace`, `chatcn_trace_group`, `shadcn_trace`, and `aui_run_activity` rendering.
  - **Code Block vs Command Block / Snippet:** Separated single-line command snippets (`aimran_copy_command`, `halaska_copy_input`) out of **Code Block** and **Tool: Bash**, keeping them cleanly under **Command Block / Snippet** (`chatcn_snippet`), and removed hardcoded `#22c55e` in favor of `var(--accent)`.
  - **Tool: Web Search:** Removed `uistacks_web_search`.
  - **Plan & Todo List:** Removed duplicated standalone `Task` and `Task Checkboxes` entries, merging `chatcn_task`, `ai_elements_task`, and Markdown checklist checkbox styles cleanly into **Todo List** (`chatcn_todo_list`) beside **Plan** (`chatcn_plan`).
  - **Subagent:** Kept strictly collapsible card presentation and removed extra variant options.
- **Studio Preview Fixes (`webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Fixed **RareUI StreamingResponse** preview mounting in `'done'` state instead of `'streaming'` so its word-by-word sharpen animation plays live on load and Replay.
  - Added shared declarative `renderSpecializedToolPreview` so **Tool: Web Fetch**, **Tool: Web Search**, **Tool: Browser / Computer Use**, **Tool: Memory Update**, **Tool: File Read**, **Tool: File Write**, **Tool: Search Code**, **Tool: Bash**, **Tool: MCP**, and **Tool: Fallback** all visibly switch across every single `OPT_CHATCN_TOOL_VARIANT` option.

## [0.1.159] - 2026-12-11

Fixed **Prompt Input Shell** Studio preview bugs for **Composer Variants** and **Top & Bottom Blur + Shadow**, cleanly reorganized **Thinking Animation**, **Thinking Loader & Progress Bar**, **Live State Animation**, and **Reasoning** so every animation and loader lives in its proper component (with new handcrafted text animations, loaders, live phase tracks, and reasoning containers), expanded **Chat Page Width** presets + added a **Custom Max Width (`640–1680px`)** slider, added **7 Streaming Caret** styles, and crafted custom style variants for **every remaining single-option Chat Page component** (0 zero-variant Chat Page components left).

### Added
- **Expanded Chat Page & Composer Width Controls (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/components/chat/{ChatStream,PromptComposer}.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Expanded `content_width` (`OPT_CONTENT_WIDTH`) with `xl` (`1160px`), `ultra` (`1360px`), `full` (`100%`), and `custom` backed by a new `chat_page_max_width_px` slider (`640–1680px`, step `20px`) under **Chat Page -> Agent Work Flow & Canvas -> Chat Canvas & Column**.
  - Expanded `chatcn_composer_width` (`OPT_CHATCN_COMPOSER_WIDTH`) with `xl` (`1080px`), `ultra` (`1280px`), and `match_stream` syncing seamlessly to exact custom pixel widths.
- **7 Streaming Caret Style Variants (`webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/index.css`):**
  - Added `chatcn_streaming_caret_style` (`pulse_dot`, `vertical_beam`, `terminal_block`, `accent_bar`, `orb_spark`, `underscore_blink`, `gradient_pill`) wired live onto streaming Markdown prose and showcased in Appearance Studio.
- **Handcrafted Variants for All 9 Previously Single-Option Chat Page Components (`webui/src/lib/variant-styles.ts`, `webui/src/components/chat/{ChatStream,PromptComposer,AgentResponseFlow}.tsx`, `webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews}.tsx`):**
  - `chatcn_read_aloud_variant` (`icon_button`, `pill_player`, `waveform_mini`, `minimal_label`).
  - `prompt_attach_variant` (`ghost_icon`, `labeled_pill`, `dashed_chip`, `accent_soft`).
  - `prompt_permission_variant` (`chatcn_dropdown`, `compact_pill`, `outline_chip`, `accent_badge`).
  - `chatcn_math_variant` (`clean_block`, `card_framed`, `accent_rail`, `centered_paper`).
  - `chatcn_mermaid_variant` (`card_toolbar`, `clean_canvas`, `blueprint_grid`, `compact_frame`).
  - `chatcn_json_viewer_variant` (`tree_card`, `compact_mono`, `accent_gutter`, `borderless_tree`).
  - `chatcn_ansi_output_variant` (`terminal_card`, `minimal_console`, `accent_header`, `framed_log`).
  - `chatcn_subagent_variant` (`card`, `compact_row`, `timeline_rail`, `status_pill`).
  - `chatcn_handoff_variant` (`card_banner`, `arrow_pill`, `timeline_step`, `minimal_inline`).

### Changed & Fixed
- **Prompt Input Shell Preview Fixes (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/ui/chatcn/prompt-input.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added `isolate` + `z-0` stacking context on `composer-dock-shell` / `composer-floating-backdrop` (replacing `-z-10`, which hid the blur+shadow veil behind Studio's preview stage) over high-contrast sample chat lines so every **Top & Bottom Blur + Shadow** preset, blur radius, and shadow toggle renders unmistakably live.
  - Added `suppressDefaultSurface` on `<PromptInput>` so all 6 custom kit Composer Variants (`beui_prompt_input`, `uistacks_docked`, `tweenly_ai_input`, `easyui_prompt_input`, `motion_brew_prompt`, `beui_pro_input`) no longer clash with default ChatCN surface utilities and render distinct silhouettes.
- **Clean Categorization of Thinking Animation, Thinking Loader, Live State & Reasoning (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/chat/{ThinkingActivityKit,AgentResponseFlow}.tsx`, `webui/src/index.css`):**
  - **Thinking Animation (`chatcn_thinking_indicator`):** Removed misplaced orb/pixel spinners from the picker (preserving backwards-compatible fallbacks) and added 4 pure text animations (`typewriter_reveal`, `wave_bounce`, `blur_focus`, `gradient_accent`) alongside Shimmer, Transitions.dev Blur-Swap, UIStacks, BeautifulUI, KokonutUI Wave, Assistant-UI, Timer, and Pulse Glow.
  - **Thinking Loader & Progress Bar (`chatcn_thinking_loader`):** Houses all 23 visual glyphs, matrices, orbs & progress bars including new `chatcn_motif` and `orbital_ring`.
  - **Live State Animation (`chatcn_run_status`):** Removed orb-only duplicates from the picker and added 3 live multi-phase status animations (`phase_stepper`, `terminal_status`, `floating_ribbon`).
  - **Reasoning (`chatcn_reasoning`):** Removed misplaced thinking-indicator label from the picker and added `accent_rail_scroll` and `terminal_monologue` reasoning containers.
- **Verification:** Expanded SSR verification suite to 75/75 passing tests and verified zero remaining zero-variant Chat Page subcomponents.

## [0.1.158] - 2026-12-11

Fixed the **chat input upper-div focus border bug** so active focus cleanly wraps the entire composer shell, added customizable **top & bottom floating backdrop blur + elevation shadow** around the sticky chat input box, and completed a **full end-to-end customization audit** fixing every unwired live setting, missing CSS animation rule, and hardcoded color discovered across Rust schemas, CSS, and WebUI components.

### Added
- **Customizable Floating Composer Top & Bottom Blur + Shadow (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `webui/src/index.css`):**
  - Added `composer_backdrop_style` (`soft_blur_shadow`, `deep_frosted_veil`, `top_bottom_vignette`, `crisp_shadow`, `none`), `composer_backdrop_blur_px` (`0–28px`, default `12px`), and `composer_backdrop_shadow` (`true`/`false`) under **Chat Page -> Composer & Controls -> Prompt Input Shell**.
  - Renders a feathered top-and-bottom `backdrop-filter` blur veil + theme-canvas vignette and dual top/bottom floating elevation shadow behind the sticky composer (with a live scrolling-text backdrop preview inside Appearance Studio).

### Fixed
- **Chat Input Upper-Div Focus Border Bug (`webui/src/components/chat/{SmoothCaretTextarea,PromptComposer}.tsx`, `webui/src/index.css`):**
  - Removed the inner `ring-1 ring-[var(--accent)]/40` from `SmoothCaretTextarea` (which previously drew an orange border only around the upper textarea div above the toolbar) and moved `zenko-composer-skiper-focus` onto the outer `<PromptInput>` shell so the accent focus ring cleanly hugs the full composer border radius while preserving floating top/bottom elevation shadows.
- **Full Customization System Audit Fixes (`webui/src/index.css`, `webui/src/components/chat/{ComposerRimLoader,AgentResponseFlow,ChatStream,EffortSliders}.tsx`, `webui/src/components/boardui/BoardUiKit.tsx`, `webui/src/components/ui/{Tooltip,GlobalQuickSearch,chatcn/{markdown,tooltip}}.tsx`, `webui/src/components/motion/center-morph-modal.tsx`, `webui/src/components/views/{KnowledgeGraphView,ChatCnStudioPreviews,ChatCnRichPreviews}.tsx`, `webui/src/components/uistacks/extensions.tsx`, `webui/src/App.tsx`):**
  - **Dynamic Theme Accent in `ComposerRimLoader`:** Replaced hardcoded `#ea5829` / `#fb923c` / `#f97316` in `theme_accent` (and hardcoded `#a1a1aa` in `mono`) with dynamic `var(--accent)` / `color-mix(...)` tokens and upgraded `BoardUiComposerLoader` to blend CSS custom properties directly so rim loaders follow any active global theme.
  - **All 15 Chat Page Link Hover Animations:** Added complete theme-token-driven `.zenko-link-*` CSS rules in `webui/src/index.css` for all 15 `OPT_LINK_HOVER_STYLE` presets (`zenko_underline`, `skiper40_bracket`, `skiper40_arrow_shift`, `skiper40_highlight_fill`, `slide`, `double`, `grow`, `strike`, `fade`, `pulse`, `swap`, `sweep`, `bounce`, `arc`, `scribble`) and wired `chatcn_link_hover` chrome in `markdown.tsx`.
  - **Live Markdown Checkboxes, Inline Code, Snippets & Rich Block Chrome:** Fixed `MarkdownInput` checkbox value mismatch (`native_crisp`, `rounded_pill`, `beui_checkbox`), and wired `chatcn_inline_code_variant` (`pill` | `accent` | `plain`), `chatcn_snippet_variant` (`chatcn` | `aimran_copy_command` | `halaska_copy_input` | `ai_elements_snippet`), plus `chatcn_checkbox`, `chatcn_inline_code`, `chatcn_snippet`, `chatcn_math`, `chatcn_mermaid`, `chatcn_json_viewer`, and `chatcn_ansi_output` chrome live in `AgentResponseFlow` -> `Markdown`.
  - **Chat-Scoped Tooltips:** Added override & chrome support to `ZenkoTooltipProvider`, wrapped the live Chat view with `chat_tooltip_style`, `chat_tooltip_shape`, `chat_tooltip_motion`, `chat_show_hover_hints`, and `zchrome-chatcn_tooltips`, and connected `chatcn/tooltip.tsx` to `useZenkoTooltipConfig()`.
  - **Live ChatStream, Foundations & Workspace Wiring:** Wired `chatcn_empty_state`, `chatcn_suggestions`, `chatcn_message_feedback`, `chatcn_read_aloud`, `chatcn_scrollbar`, `chatcn_agent_notification` chrome + `chatcn_agent_notification_variant` in `ChatStream.tsx`; wired `uistacks_prompt_attachments_style` and `uistacks_mention_prompt_style` in `UiStacksPromptAttachments` / `UiStacksMentionPrompt` & Studio previews; wired `surface.command_palette_style` + `command_palette` chrome in `GlobalQuickSearch.tsx`, `surface.modal_style` + `modal` chrome in `CenterMorphModalContent`, and `knowledge_graph.hud_style` in `KnowledgeGraphView.tsx`.
  - **Hardcoded Color Elimination:** Replaced hardcoded hex / `text-white` / `bg-black/*` colors with active global theme CSS variables (`var(--accent)`, `var(--warning)`, `var(--destructive)`, `var(--primary-fg)`, `var(--bg)`) in `EffortSliders.tsx`, `rareui/code-block.tsx` (now dynamically reads computed `--accent`), `rareui/web-search.tsx`, `kokonutui/ai-tool-approval.tsx`, `halaska/halaska-kit.tsx`, `assistant-ui/elements/terminal-block.tsx`, `GlobalQuickSearch.tsx`, `ChatCnRichPreviews.tsx`, and `App.tsx`.
  - **Verification:** Expanded SSR verification suite to 70/70 passing tests covering whole-shell focus rings, top/bottom floating blur + shadow, dynamic `theme_accent` rim loader, all 15 `.zenko-link-*` styles, live Markdown checkboxes/inline code/snippets, Chat-scoped tooltips, and hardcoded color regression guards.

## [0.1.157] - 2026-12-11

Added **Skiper106 Smooth Caret & Input Animation** customization (`chatcn_composer_cursor`) for the chat input box, integrated **Great-UI** View Transitions (`blur_fade`, `circular_reveal`, `swipe`), **HeroUI v3 `ScrollShadow`**, **BeUI Pro** (`agent-chat-credits`, `model-picker`), and **BeautifulUI** (`approval-card`, `tool-chips`, `thinking-state`) component variants, fixed the **`Transitions.dev` Reasoning Stream** duplicated-text animation bug, replaced Sources/Citations letter monograms with real website favicons while eliminating the duplicate bottom sources pill and splitting **Sources Drawer** vs **Inline Citations** into independently customizable components, added **In Header** placement for **Turn Activity**, made the chat input box cleanly **sticky floating** without an opaque outer background bar, and added independent **Gradient** and **Neon Glow** OFF toggles to the **Active Rim Loader**.

### Added
- **Chat Input Cursor & Input Animation (`webui/src/components/chat/SmoothCaretTextarea.tsx`, `webui/src/components/ui/chatcn/prompt-input.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`):**
  - Added `chatcn_composer_cursor` under **Composer & Controls** with `composer_cursor_style` (`skiper106_smooth` default, `block_glide`, `underline_glide`, `beam_pulse`, `native`), `composer_cursor_speed` (`snappy`, `smooth`, `elastic`), `composer_input_animation` (`skiper106_focus`, `keystroke_bloom`, `placeholder_slide`, `none`), independent `composer_cursor` border/radius/background chrome, and a live interactive typing preview in Appearance Studio.
- **Great-UI Theme Transitions (`webui/src/lib/theme-transitions.ts`, `webui/src/components/motion/theme-toggle.tsx`, `webui/src/App.tsx`):**
  - Added `greatui_blur_fade`, `greatui_circular_reveal` (pointer-origin tracked via `trackThemeTransitionPointer()`), and `greatui_swipe` to `motion.theme_transition` alongside BeUI and Skiper26 reveals.
- **HeroUI v3 `ScrollShadow` (`webui/src/components/ui/HeroScrollShadow.tsx`, `webui/src/components/ui/chatcn/conversation.tsx`, `webui/src/components/views/{ChatCnStudioPreviews,StudioPreviews}.tsx`):**
  - Added `heroui_scroll_shadow` to Chat Page Scrollbars (`chat_scroll_indicator`) and Workspace Foundations Scrollbars (`scroll_indicator`) with background-agnostic linear-gradient edge masks and `data-*-scroll` attributes wired directly onto the live chat transcript viewport.
- **BeUI Pro & BeautifulUI Component Variants (`webui/src/components/beui-pro/index.tsx`, `webui/src/components/beautifului/BeautifulUiKit.tsx`, `webui/src/components/chat/{AgentResponseFlow,ThinkingActivityKit,ModelPicker,ChatStream,ChatElements}.tsx`):**
  - Added `@beui-pro/agent-chat-credits` (`beui_pro_credits` on Cost Display) and `@beui-pro/model-picker` (`beui_pro_model_picker` on Model Picker), completing all 6 `@beui-pro/*` component variants.
  - Added `beautifului.dev` variants: `beautifului_approval_card` on Approvals, `beautifului_tool_chips` on Tool Calls, and `beautifului_thinking_state` on Reasoning & Thinking Animation.
- **Active Rim Loader Gradient & Neon Glow OFF Toggles (`webui/src/components/chat/ComposerRimLoader.tsx`, `webui/src/components/boardui/BoardUiKit.tsx`):**
  - Added `composer_loader_gradient` and `composer_loader_glow` booleans under **Active Rim Loader** so users can disable multi-color gradient sweeps and/or neon bloom/drop-shadow halos independently across all 7 animated rim styles.
- **Turn Activity In-Header Placement (`webui/src/components/chat/{ZenkoActivityBadges,ChatStream}.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Added `in_header` to `activity_badges_position` (`in_header` | `under_header` | `above_footer` | `below_footer` | `hidden`) with compact single-row inline rendering alongside the `Zenko [Model] [Tier]` header.

### Fixed
- **Sources & Citations Real Favicons, Zero Duplication, Chrome & Split (`webui/src/components/ui/SiteFavicon.tsx`, `webui/src/lib/favicon.ts`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/ui/chatcn/{sources,markdown}.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Replaced hardcoded letter monograms (`C G`, `U A C X`) across all 7 Sources & Citations kits (`ChatCN Sources`, `BeUI Citations`, `AI Elements Sources`, `UIStacks Citation Row & Inline Citation`, `SmoothUI Sources`, `KokonutUI Citations`, `AICSS Inline Citations`) with real website favicons via `<SiteFavicon>` (`Google S2` -> `DuckDuckGo ip3` -> letter fallback only on load error).
  - Removed the duplicated bottom `N sources` pill from `AssistantMessageFooter` (`citations={[]}`) so each turn renders a single clean Sources Drawer.
  - Split **Sources Drawer** (`chatcn_sources`, `chatcn_sources_variant`, chrome `sources`) and **Inline Citations** (`chatcn_citations`, `citations_style`, chrome `citations`, also styling live Markdown `[1](https://...)` links) so both customize independently with full Border, Corner Radius & Background control.
- **`Transitions.dev` Reasoning Stream Duplicated Animation (`webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Eliminated the duplicate `{text}` copy and infinite vertical loop in `TransitionsReasoningStream`; streaming now renders a single smooth bottom-pinned masked viewport and collapses cleanly to a `Thought process` disclosure when complete.
- **Sticky Floating Chat Input Box (`webui/src/App.tsx`, `webui/src/components/chat/{PromptComposer,ChatStream}.tsx`):**
  - Floated the Prompt Composer over the bottom of `<ChatStream>` inside a transparent `pointer-events-none` overlay dock (removing the opaque bottom background bar), increased transcript bottom clearance (`pb-44`), and lifted `ScrollToBottom` (`bottom-36 z-30`) cleanly above the floating composer.

## [0.1.156] - 2026-12-11

Upgraded **Vertical Streaming** reasoning text and live tool activity to use **`@beui/agent-activity`** spring-gliding scrollable streams (selectable in Appearance Studio alongside the classic scrollable viewport), added customizable **Under Header / Below Footer / Above Footer** placement and dedicated **Workflows** visibility controls for turn used-resource badges (`skill:`, `workflow:`, `memory:`, `graph:`, `vault:`, `agent:`), installed and themed **`@beui/file-tree`**, and completed variant wiring across all 7 requested **`@beui/*`** components (`agent-activity`, `message-scroller`, `tool-approval`, `tool-result`, `alert`, `animated-toast-stack`, and `file-tree`).

### Added
- **`@beui/agent-activity` Scrollable Reasoning Text & Tool Activity (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`):**
  - Added `vertical_stream_style` (`beui_agent_activity` default | `aicss_scroll`) under **Agent Working Mode**, powering both live reasoning text streaming and live tool activity with `@beui/agent-activity`'s `ResizeObserver` + `SPRING_LAYOUT` upward-gliding viewport and soft fade mask while preserving your configured `ThinkingAnimationRow` / `ThinkingLoaderGlyph` header and per-component chrome.
  - Added `beui_agent_activity` as a selectable option under **Reasoning**, **Trace**, and **Trace Group** (`chatcn_trace_group_variant`).
- **Under-Header / Below-Footer Used Badges (`webui/src/components/chat/{ZenkoActivityBadges,ChatStream}.tsx`, `webui/src/lib/elements.ts`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Added `activity_badges_position` (`under_header` default | `below_footer` | `above_footer` | `hidden`) and `show_workflow_badges` under **Skills, Memory & Activity Badges** in Appearance Studio, displaying used Skills, Workflows, Memory updates, Knowledge Graph, Research Vault, and Subagent badges right beneath the `Zenko [Model] [Tier]` header (or below the footer) with a live placement preview.
  - Added `workflow_run`, `workflow_manage`, `spawn_agent`, and `invoke_subagent` badge extractors and a dedicated `workflow` badge category with `GitBranch` icon.
- **`@beui/file-tree` + Complete 7-Component `@beui/*` Variant Coverage (`webui/src/components/beui-kit/components/motion/{file-tree,shared-layout-bg}.tsx`, `webui/src/components/chat/{AgentResponseFlow,ZenkoActivityBadges,ChatStream}.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Installed and themed `@beui/file-tree` (`FileTree`, `FileTreeFolder`, `FileTreeFile`, `SharedLayoutBg`) strictly using Zenko's 60/30/10 tokens and `@/lib/themed-lucide` icons, wired into **Changed Files & File Tree** (live + preview), **AI Elements: File Tree**, and **File Card**.
  - Upgraded `ToolTreeRow` in `AgentResponseFlow.tsx` to render live `@beui/tool-result` (`BeuiToolResult` + `BeuiToolResultOutput`) when `beui_tool_result` is selected.
  - Added `@beui/alert` (`beui_alert`) variants to **System Notice**, **Safety Notice**, and **Rate Limit Banner** (live + previews), and added `@beui/animated-toast-stack` (`beui_animated_toast_stack`) to **Agent Notification**.

## [0.1.155] - 2026-12-11

Fixed **Vertical Streaming** (`vertical_stream`) thinking to strictly inherit the user's configured **Thinking Animation**, **Thinking Loader & Progress Bar**, **Reasoning** style, and per-component chrome/theme instead of hardcoding `AiCssOrb`, redesigned the **Orchestrator Stage Badge** & activity badges to compact single-line theme-matched chips that never wrap mid-word or overflow, and persisted orchestrator tier/stage metadata across turn completion and reloads so badges remain visible once an agent turn finishes.

### Fixed
- **Vertical Streaming Thinking Style & Theme Inheritance (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/aicss/AiCssKit.tsx`):**
  - Replaced the hardcoded `AiCssThinkingReasoning` call in `vertical_stream` with `VerticalScrollableThinkingStream`, honoring `chatcn_thinking_variant`, `chatcn_thinking_loader_style`, `chatcn_thinking_show_loader`, custom loader dot colors, `chatcn_reasoning_variant` (`minimal`, `inline`, `card`, `aicss_thinking_reasoning`, etc.), `agent_tree_rail_color`, and `zchrome-reasoning` while keeping the bounded auto-scrolling viewport and vertical fade mask.
  - Updated `VerticalScrollableToolsFeed` to respect `chatcn_tool_variant` (`inline` vs framed `card` / `beui_tool_result`) and `zchrome-agent_tree_rail` without forcing an extra box around minimal inline rows.
- **Compact Single-Line Theme-Matched Badges (`webui/src/components/chat/ZenkoActivityBadges.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Fixed `[overflow-wrap:anywhere]` mid-word breaking (`STANDAR` / `D`) and oversized pill height on `LiveOrchestratorPill` by applying `whitespace-nowrap [overflow-wrap:normal] shrink-0`, matching the compact `model_badge_style` height/radius/theme tokens + `zchrome-chatcn_memory_chip`, and humanizing raw internal stage IDs (`prefix_cache` -> `Cached`, `model_booster` -> `Boost`, `triaged` -> `Ready`, `final_synthesis` -> `Summary`).
  - Hardened all 6 `ZenkoActivityBadgesBar` variants (`chatcn`, `aui_memory_chips`, `beui_animated_badge`, `pill_glow`, `minimal_outline`, `segmented_tag`) with `whitespace-nowrap [overflow-wrap:normal]` and bounded label truncation so no badge overflows or breaks mid-word.
- **Keep Orchestrator Badge Visible After Turn Completion (`crates/zenko-runtime/src/runtime/turn.rs`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/App.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Persisted `orchestrator_tier` and `orchestrator_stage` on `EventRole::Assistant` turn events in SQLite and parsed them onto `AssistantGroup` in `ChatStream.tsx`.
  - Removed the `isRunning`-only gate on `LiveOrchestratorPill`, rendered it on completed assistant turn headers alongside `ZenkoAssistantHeader`, and stopped `App.tsx` `loadSession` from clearing `liveOrchestrator` on same-session turn completion.

## [0.1.154] - 2026-12-11

Upgraded **Vertical Streaming** (`vertical_stream`) into an auto-scrolling AICSS thinking stream + auto-scrolling latest tool calls feed + live agent output that collapses cleanly into **Worked for** on completion, added live **Skills / Memory / Knowledge Graph / Research Vault / Subagents** activity badges with full Appearance Studio customization, audited and wired missed Zenko backend turn features directly into the live Chat Page, fixed live Markdown **Table** variant switching across all 7 styles, separated **Active Rim Loader** from Prompt Input Shell with 8 variants and dual-color customization, added **Scrollbar Width** customization across both Foundations and Chat Page, and decoupled **Foundations & Primitives** from Chat Page primitives so Chat Page controls stay completely independent.

### Added
- **Upgraded Vertical Streaming Flow (`webui/src/components/aicss/AiCssKit.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Added bounded scrollable viewport with vertical fade mask and smart auto-scroll (`pinnedRef` pauses cleanly when user scrolls up) to `AiCssThinkingReasoning`.
  - Added `VerticalScrollableToolsFeed` (`data-slot="vertical-tools-stream"`) below the thinking stream to auto-scroll to the latest tool calls as they execute, followed by live agent words, collapsing all thinking, tool calls, interim notes, and compactions inside **Worked for** once the turn completes so only the final markdown answer remains visible.
- **Live Skills, Memory, Knowledge Graph & Vault Activity Badges (`webui/src/components/chat/ZenkoActivityBadges.tsx`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Built `buildTurnActivityBadges` + `ZenkoActivityBadgesBar` rendering labeled per-turn badges for Skills, Memory Updated, Knowledge Graph / Project Brain, Research Vault / Workflows, and Subagents across all 6 selectable styles (`chatcn`, `aui_memory_chips`, `beui_animated_badge`, `pill`, `inline`, `card`) with independent category visibility toggles (`chatcn_show_memory_chips`, `show_skill_badges`, `show_graph_badges`, `show_vault_badges`) and per-component Border/Radius/Background chrome.
- **Wired Missed Backend Turn Features in Live Chat Page (`webui/src/components/chat/{ZenkoActivityBadges,ChatStream}.tsx`, `webui/src/App.tsx`):**
  - Wired `BrainstormSpecCard` (fixing `SYSTEM_NOTE_ATTACHERS` protocol parity with Rust `NOTE_KIND_BRAINSTORM_SPEC` / `NOTE_KIND_EXECUTION_PLAN` / `NOTE_KIND_SKILL_CRUD` persisted events), `TurnChangedFilesManifest` (`card`, `aui_file_tree`, `plain`, `ai_elements_file_tree`), `LiveOrchestratorPill` (live cognitive tier & stage indicator), session-scoped active `subagents` strip, customizable `TurnErrorRenderer` & `StoppedRunRenderer`, live `AskUserCard` questionnaire variant selection, live `chatcn_plan_variant`, `task_list_style`, `citations_style` (`aicss_inline_citations`), and `scroller_style` (`aui_conversation_map`).
- **Separated Active Rim Loader + 8 Variants & Custom Colors (`webui/src/components/chat/ComposerRimLoader.tsx`, `webui/src/components/views/RimLoaderColorPicker.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/index.css`):**
  - Extracted **Active Rim Loader** (`composer_rim_loader`) out of Prompt Input Shell into its own Appearance Studio component with 8 animated variants (`none`, `boardui_composer_loader`, `libraries_border_beam`, `conic_sweep`, `dual_comet`, `pulse_halo`, `dashed_marching`, `shimmer_top_bar`), 8 palettes + custom primary/secondary hex color pickers (`RimLoaderColorPicker`), speed (`fast`/`normal`/`calm`), glow intensity (`0.2`–`1.0`), and independent Border/Radius/Background chrome.
- **Scrollbar Width & Decoupled Chat Page Primitives (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/lib/{types,api}.ts`, `webui/src/index.css`, `webui/src/components/views/{ChatCnStudioPreviews,StudioPreviews}.tsx`):**
  - Added `surface.scrollbar_width_px` (`2`–`12px`) for Foundations Scrollbars and independent `components.chat_page.chat_scrollbar_width_px` (`2`–`12px`) + `chatcn_scrollbar`, `chatcn_tooltips`, `chatcn_link_hover`, `chatcn_checkbox`, and `chat_popover_style` under Chat Page in Appearance Studio.
  - Removed duplicated chat-only controls (`loaders_style`, `link_hover`) from Foundations & Primitives so every Chat Page primitive can be styled independently (140/140 Studio chrome keys wired).

### Fixed
- **Live Chat Page Markdown Table Variant Switching (`webui/src/components/ui/chatcn/{markdown,table}.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Replaced hardcoded `<Table>` rendering in `Markdown` with `MarkdownTable` dispatching all 7 selectable table styles (`default`, `striped`, `bordered`, `aui_data_table`, `halaska_table`, `uistacks_streaming_table`, `easeui_table`) plus `zchrome-chatcn_table` per-component chrome, and wired `linkHoverStyle`, `checkboxStyle`, and remaining code-block variants (`kobra_code_block`, `easeui_code_block`, `halaska_copy_input`, `chatcn_snippet`) live.
- **Persisted System Note Reload Parity & Defensive Tool Unwrapping (`webui/src/components/chat/ChatStream.tsx`, `webui/src/lib/elements.ts`):**
  - Fixed `SYSTEM_NOTE_ATTACHERS` to match Rust backend `note_kind` payloads (`brainstorm_spec` -> `.spec`, `execution_plan` -> `.plan`, `skill_crud` -> `.op`) and guarded `unwrapInternalCalls` against partial tool objects without a `name`.

## [0.1.153] - 2026-12-11

Refined the **Agent Tree Rail** `hierarchy_line` thickness to match the crisp left sidebar dropdown line, restored all missing component variants across Appearance Studio, added all 5 **AICSS (`aicss.dev`)** primitives and all 19 **Assistant-UI (`assistant-ui`)** elements (plus a dedicated **Error State & Stopped Run** section), eliminated extra outer wrapper `div` border bugs on **Context Meter Trigger**, **Prompt Attachments Strip**, and other components, fixed **Streaming Text & Response** preview switching across all 11 options, and achieved 100% (137/137) working per-component **Border, Corner Radius & Background** customization across **Table**, **Sources & Citations**, and every Studio component.

### Added
- **AICSS (`aicss.dev`) Component Kit (`webui/src/components/aicss/AiCssKit.tsx`, `webui/src/index.css`):**
  - Built 5 zero-dependency theme-bound AICSS primitives: `AiCssOrb` (`aicss_orb` for Agent Avatar, Thinking Loader & Live State), `AiCssThinkingReasoning` (`aicss_thinking_reasoning`), `AiCssStreamingText` (`aicss_streaming_text`), `AiCssInlineCitations` (`aicss_inline_citations`), and `AiCssReasoningEffort` (`aicss_reasoning_effort` for Model Mode / Reasoning Effort selection).
- **Complete 19-Element Assistant-UI (`assistant-ui`) Integration (`webui/src/components/assistant-ui/elements/extended-elements.tsx` + existing `elements/*`):**
  - Added the 5 missing elements (`AuiRetrievalChunks`, `AuiAgentPlan`, `AuiApprovalCard`, `AuiConversationMap`, `AuiContextDisplay`) and wired all 19 requested Assistant-UI elements (`streaming-text`, `error-state`, `tool-call`, `run-activity`, `tool-timeline`, `terminal-block`, `code-diff`, `reviewable-diff`, `file-tree`, `web-search`, `retrieval-chunks`, `memory-chips`, `agent-plan`, `approval-card`, `option-list`, `question-flow`, `todo-list`, `conversation-map`, `context-display`, plus `data-table`, `day-separator`, `code-runner`, `stopped-run`) into Appearance Studio and live Chat Page renderers.
  - Added a dedicated **Error State & Stopped Run** (`chatcn_error_state`) component under **Notices, Memory & Telemetry** and variant selector for **Memory Chip** (`chatcn_memory_chip_variant`).
- **Restored All Previously Missing Kit Variants (`crates/zenko-core/src/studio_schema/mod.rs`, `webui/src/components/views/{ChatCnRichPreviews,ChatCnStudioPreviews}.tsx`, `webui/src/components/chat/{AgentResponseFlow,ThinkingActivityKit,PromptComposer,ChatCnToolRenderer}.tsx`):**
  - Exposed all existing Kobra, EaseUI, Interior, Dissolve, BeUI-Pro, AIMRAN, UIArc, Motion Brew, UIStacks, and KokonutUI options that were previously omitted from active `OPT_*` tables in the Rust Studio schema.

### Fixed
- **Slimmer Agent Tree Rail Hierarchy Line (`webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Refined `hierarchy_line` rail geometry (`left-[3px] w-px scale-x-[0.8]`, `pl-3`, subtle `color-mix(in srgb, var(--border) 62%, transparent)` default) to match the fine hierarchy connector line in the left navigation dropdown menu.
- **Eliminated Extra Outer `div` Borders (`webui/src/components/{smoothui/ai-context-meter,uistacks/extensions,kokonutui/{ai-diff-review,ai-tool-approval},views/AppearanceStudio}.tsx`):**
  - Moved `zchrome-*` directly onto visible `<button>` / card / chip elements instead of outer wrapper `<div>` containers on `SmoothUiContextMeter`, `UiStacksPromptAttachments`, `UiStacksReviewStack`, `KokonutAIDiffReview`, and `KokonutAIToolApproval`, and removed the redundant `wrapStageChrome` outer stage wrapper in `AppearanceStudio.tsx`.
  - Added independent `panelClassName` props on `BeuiContextMeter` and `KokonutContextMeter` so Context Meter Trigger and Context Meter Menu style independently.
- **Working Per-Component Border, Corner Radius & Background Across All 137 Components (`webui/src/lib/chrome.ts`, `webui/src/components/ui/chatcn/{table,sources}.tsx`, `webui/src/components/views/StudioPreviews.tsx`, `webui/src/components/chat/{Sidebar,SidebarChatExplorer}.tsx`, `webui/src/components/beui/FloatingDock.tsx`):**
  - Cleared `background-image: none !important` whenever a custom or solid background override is active in `chrome.ts`.
  - Fixed **Table** chrome across all 5 variants (`chatcn`, `aui_data_table`, `halaska_table`, `uistacks_streaming_table`, `easeui_table`) by placing `className` directly on the framed table container and keeping `<th>`/`<td>` backgrounds translucent/transparent so custom frames and backgrounds show cleanly.
  - Fixed **Sources & Citations** chrome across all 8 variants by placing `className` directly on visible trigger pill/card elements instead of unstyled outer wrappers.
  - Wired all remaining unwired `surface_chrome` keys across Studio previews, Left Menubar session items (`SidebarChatExplorer`, `ResponsiveSidebar`, `SidebarNav`), collapsed sidebar rail, and Right Dock indicator (137/137 wired, 0 unwired).
- **Streaming Text & Response Preview Reactivity (`webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Updated `StreamingTextPreview` to reset and re-animate cleanly on every variant change (`[replayTick, styleKey]` + keyed instances) across all 11 streaming styles.

## [0.1.152] - 2026-12-10

Added full **Agent Tree Rail & Steps** connector line color customization (presets + custom hex picker), built two new interactive magnetic **Reasoning Effort** sliders matching both calibrated tick-ruler and thermal flame-capsule designs alongside **Transitions.dev Magnetic Slider**, and wired complete component option sets across **Kryptonite UI**, **AIMRAN Copy Command**, **Transitions.dev Streaming Text**, **SmoothUI**, **Skiper41 Progressive Blur**, **RareUI**, and **KokonutUI** into Appearance Studio and live Chat Page surfaces.

### Added
- **Agent Tree Rail & Steps Color Customization (`webui/src/components/views/TreeRailColorPicker.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`):**
  - Added `agent_tree_rail_color_tone` (`theme_border`, `theme_accent`, `foreground`, `muted`, `emerald`, `cyan`, `amber`, `custom`) and `agent_tree_rail_color` custom hex override with a dedicated interactive `TreeRailColorPicker` in Appearance Studio, applied live across `curved`, `hierarchy_line`, `straight`, `dotted`, and `step_nodes` connectors.
- **Interactive Magnetic Effort Sliders (`webui/src/components/chat/EffortSliders.tsx`, `webui/src/components/chat/ThinkingControl.tsx`):**
  - **`MagneticTickEffortSlider` (`magnetic_tick_slider`):** Calibrated precision major/minor tick ruler with proximity tick animation, translucent magnetic needle thumb, info tooltip, `Auto` toggle, and `Fast` / `Balanced` / `Deep •` / `Max` stops.
  - **`ThermalFlameEffortSlider` (`thermal_flame_slider`):** Full rounded capsule track shifting dynamically from cool slate → warm gold → amber → fiery vermilion with inner detent dots and an animated glowing flame/ember cap on `Max`.
  - **`TransitionsMagneticEffortSlider` (`transitions_magnetic_slider`):** Direct Reasoning Effort integration of Transitions.dev `MagneticSlider` with 1:1 pointer tracking and magnetic spring snapping.
- **Kryptonite UI, AIMRAN & Transitions.dev Options (`webui/src/components/kryptonite/KryptoniteKit.tsx`, `webui/src/components/aimran/copy-command.tsx`, `webui/src/components/transitions/TransitionsPack.tsx`):**
  - Added `KryptoniteAlert` (`kryptonite_alert`), `KryptoniteToast` (`kryptonite_toast`), and `KryptoniteBubble` (`kryptonite_bubble`).
  - Wired AIMRAN `CopyCommand` (`aimran_copy_command`) into both **Snippet** (`chatcn_snippet`) and **Code Block** (`chatcn_code_block`) with sweeping highlight and self-drawing SVG checkmark.
  - Wired Transitions.dev `TransitionsStreamingText` (`transitions_stream`) into **Streaming Text & Response** (`chatcn_streaming_text`) and live streaming turns.
- **SmoothUI, Skiper41, RareUI & KokonutUI Complete Theme Options (`webui/src/components/{smoothui/ai-extras,skiperui/scroll-effects,rareui/task-list-and-toast,kokonutui/ai-extended}.tsx`):**
  - **SmoothUI:** Wired `smoothui_meter`, `smoothui_task_list`, `smoothui_sources`, and `smoothui_response`.
  - **Skiper41:** Added `skiper41_progressive_blur` optical layered backdrop-blur scroll boundary masks under **Smooth Scroll & Reveal** (alongside existing `skiper43_vercel` tooltips and `skiper40_*` link hover effects).
  - **RareUI:** Added `RareUiTaskList` & `RareUiToast`, and wired `rareui_code_block`, `rareui_web_search`, `rareui_ai_status`, `rareui_streaming`, `rareui_task_list`, and `rareui_toast` across Chat Page & Foundation Studio options (plus SSR-safe `ResizeObserver` fallback in `rareui/ai-status.tsx`).
  - **KokonutUI:** Added `KokonutReasoning`, `KokonutPlan`, `KokonutTodo`, `KokonutTerminal`, and `KokonutModelSelector`, wiring all 10 KokonutUI AI components (`kokonut_reasoning`, `kokonut_plan`, `kokonut_todo`, `kokonut_approval`, `kokonut_tool_calls`, `kokonut_terminal`, `kokonut_meter`, `kokonut_citations`, `kokonut_diff`, `kokonut_model_selector`) into Studio and live chat views.

## [0.1.151] - 2026-12-10

Eliminated double/triple nested preview card borders across Appearance Studio, added the **Hierarchy Line** tree rail connector matching the Studio sidebar rail, separated **User Message Bubble** and **Agent Message Surface** plus **Context Meter Trigger** and **Context Meter Menu**, fixed **Message Parts** live preview reactivity, wired customizable live **Conversation Divider** and **Checkpoint** renderers into `ChatStream`, fixed BeUI **Thinking Loader** custom color overrides, and added 13 curated component options spanning Halaska Kit, BoardUI (`Chip` & `ComposerLoader`), Libraries.dev (`BorderBeam`, 9-state `ThinkingOrb`, `MetalFx`), Knowns-UI (`ThemeToggle` & `Alert`), Tweenly (`AI Input`), EasyUI (`ModelPicker` & `PromptInput`), Motion Brew (`SidebarNav` & `ProfileMenu`), and SpectrumUI (`ToastStack`).

### Fixed
- **Single-Border Studio Component Previews (`webui/src/components/views/{ChatCnRichPreviews,ChatCnStudioPreviews,BeuiFoundationPreviews}.tsx`):**
  - Removed the duplicate outer bordered box and extra `autoChrome` wrapper from `ChatCnPreviewStage` (preserving `paintCanvas` exclusively for `chatcn_canvas_layout`) and removed redundant inner preview frames in `BeuiFoundationPreviews.tsx`.
  - Applied per-component `resolveComponentChrome(...)` directly onto every component's own `className` (`SafetyNotice`, `RateLimitBanner`, `SystemNotice`, `AgentNotification`, `MemoryChip`, `CostDisplay`, `TraceGroup`, `Subagent`, `Handoff`, etc.) so every Studio preview sits cleanly inside a single outer stage card.
- **Separated User Bubble & Agent Message Surface (`crates/zenko-core/src/{ui.rs,studio_schema/tree.rs}`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Split `chatcn_message` into independent **User Message Bubble** (`chatcn_user_message`, `user_bubble` + `component_chrome.user_message`) and **Agent Message Surface** (`chatcn_agent_message`, `agent_message_layout` + `component_chrome.agent_message`) with isolated styling and dedicated Studio previews.
- **`Message Parts` Live Preview Reactivity (`webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Wired custom `components.tool` and `components.reasoning` renderers inside `chatcn_message_parts` so selecting any `chatcn_tool_variant` (`inline`, `card`, `ai_elements_tool`, `beui_activity`, `beui_tool_result`) or `chatcn_reasoning_variant` (`minimal`, `inline`, `card`, `ai_elements_cot`, `beui_reasoning`) immediately updates the preview.
- **Live Customizable `Conversation Divider` & `Checkpoint` (`webui/src/components/chat/ChatStream.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`):**
  - Replaced hardcoded divider and checkpoint icon rendering in `ChatStream.tsx` with declarative `ZenkoConversationDivider` (`classic_line`, `chatcn_divider`, `pill_badge`, `dotted_label`, `accent_hairline` + independent chrome) and live `chatcn_checkpoint_variant` dispatch (`chatcn`, `uistacks_restore_points`, `ai_elements_checkpoint`, `compact_button` + independent chrome).
- **Separated Context Meter Trigger & Context Meter Menu (`webui/src/components/ui/chatcn/context-meter.tsx`, `webui/src/components/chat/PromptComposer.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Split **Context Meter Trigger** (`chatcn_context_meter`, `component_chrome.context_meter`) and **Context Meter Menu** (`chatcn_context_meter_menu`, `context_meter_menu_style`, `composer_menu_animation`, `component_chrome.context_meter_menu`) and unified all trigger variants (`ring`, `bar`, `uistacks_meter`, `ai_elements_context`, `beui_meter`) in `PromptComposer.tsx`.
- **BeUI Thinking Loader Custom Color Propagation (`webui/src/components/beui-kit/components/motion/loader.tsx`, `webui/src/components/chat/ThinkingActivityKit.tsx`, `webui/src/components/views/BeuiFoundationPreviews.tsx`):**
  - Removed hardcoded `text-foreground` override on `BeuiLoader` and added explicit `color` / `style` propagation so custom active/resting colors immediately apply across all BeUI loaders, Matrix Dot Loaders, progress bars, Halaska Orb, and Libraries.dev ThinkingOrb.

### Added
- **Hierarchy Line Tree Rail Connector (`webui/src/components/chat/AgentResponseFlow.tsx`, `crates/zenko-core/src/studio_schema/mod.rs`):**
  - Added `hierarchy_line` to `OPT_AGENT_TREE_RAIL_STYLE`, rendering a clean continuous vertical left hairline guide matching the Appearance Studio left navigation tree.
- **13 New Curated Component Kits & Options:**
  - **Halaska Kit (`webui/src/components/halaska/halaska-kit.tsx`):** `HalaskaCopyInput`, `HalaskaTable` (Default / Rich Cells / Numbers), `HalaskaStreamingText`, and `HalaskaOrb` (`variant="orbit"`, pill label).
  - **BoardUI (`webui/src/components/boardui/BoardUiKit.tsx`, `webui/src/index.css`):** `BoardUiChip` and perimeter-normalized SVG `BoardUiComposerLoader` orbiting the prompt composer while the agent works.
  - **Libraries.dev (`webui/src/components/libraries/LibrariesDevKit.tsx`):** 9-state `LibrariesThinkingOrb` (`working`, `searching`, `solving`, `listening`, `connecting`, `weaving`, `composing`, `breathing`, `shaping`), `LibrariesMetalFx` / `LibrariesMetalText` / `LibrariesMetalBadge`, and `libraries_border_beam` composer rim option.
  - **Knowns-UI, Tweenly, EasyUI & SpectrumUI (`webui/src/components/ui/extra-registry-variants.tsx`, `webui/src/components/motion/theme-toggle.tsx`, `webui/src/components/chat/{ModelPicker,PromptComposer}.tsx`, `webui/src/App.tsx`):** `KnownsThemeToggle`, `KnownsAlert`, `SpectrumToastStack`, `TweenlyAiInput`, `EasyUiPromptInput`, and `EasyUiModelPickerPanel`.
  - **Motion Brew `ProfileMenu` (`webui/src/components/motion-brew/profile-menu.tsx`, `webui/src/components/chat/Sidebar.tsx`):** Interactive workspace profile & Light/Dark/System appearance card added under **Left Menubar** alongside Motion Brew `SidebarNav`.

## [0.1.150] - 2026-12-10

Fixed a React Error #310 (`Rendered more hooks than during the previous render`) crash in `ChatStream` when transitioning between an empty chat and a conversation with messages.

### Fixed
- **Hook-Order Violation in `ChatStream` (`webui/src/components/chat/ChatStream.tsx`):**
  - Moved the `searchMatchCount` `useMemo` hook above the `if (isEmpty)` early return so React always invokes the exact same sequence of hooks across empty, active, and loaded conversation states.

## [0.1.149] - 2026-12-10

Restored Zenko's classic top assistant turn header (`Zenko` + model badge right above `Worked for ...`), moved the active model name (`MiniMax-M3.1-Flash`) to the top header by default, restored the classic bottom message actions bar while keeping `Read Aloud` enabled by default, added granular per-field toggles for every bottom turn telemetry readout (`tokens`, `cached`, `cost`, `duration`, `relative time`), restored Zenko's classic Markdown theme with 5 theme variants + heading/emphasis/prose controls, separated all combined Studio components (including independent **Agent Avatar** and **User Avatar**), and integrated all 5 `shadcn` component variants (`code-block`, `questionnaire`, `toast`, `tooltip`, `trace`) plus all 20 `@uistacks-pro` / `uistacks.dev` primitives as selectable Studio options and dedicated components.

### Added
- **Classic Top Assistant Header & Customizable Turn Telemetry (`webui/src/components/chat/ChatStream.tsx`, `crates/zenko-core/src/ui.rs`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`):**
  - Restored `ZenkoAssistantHeader` directly above `Worked for ...` on both completed and live turns showing `Zenko`, the customizable model badge (`MiniMax-M3.1-Flash`), and optional clock timestamp.
  - Added **Assistant Header & Model Badge** (`chatcn_turn_header`) with `turn_meta_model_position` (`top` default | `bottom` | `both` | `hidden`) and `model_badge_style`.
  - Added **Turn Telemetry & Metadata** (`chatcn_turn_meta`) allowing individual show/hide toggles for `Tokens` (`56k tok`), `Cached Tokens` (`35k cached`), `Turn Cost` (`$0.0044`), `Turn Duration` (`12.9 s`), `Relative Time` (`31m ago`), and `Token Number Format` with zero orphaned `·` separators.
- **Classic Bottom Message Actions Bar + Read Aloud (`webui/src/components/chat/ChatStream.tsx`, `crates/zenko-core/src/ui.rs`):**
  - Restored the classic pre-rewrite bottom action strip (`Copy`, `Regenerate`, inline `SkillCrudMenuButton`, inline `CheckpointMenuButton`) while keeping `ReadAloud` enabled by default (`chatcn_show_read_aloud: true`) and keeping thumbs feedback optional.
- **Classic Zenko Markdown Theme & Variants (`webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/index.css`, `webui/src/lib/api.ts`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Restored `.zenko-prose` styling directly onto ChatCN `<Markdown>` with 5 selectable themes (`Zenko Classic Theme`, `ChatCN Clean Monochrome`, `Compact Technical Docs`, `Editorial Accent Rail`, `Developer Mono Docs`) plus live **Heading Style**, **Bold Emphasis Style**, **Prose Rhythm**, and **Markdown Type Scale** controls.
- **Separated Combined Studio Components (`crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews}.tsx`):**
  - Split **Avatars (User & Agent)** into independent **Agent Avatar** (`chatcn_agent_avatar`, `show_agent_avatar`) and **User Avatar** (`chatcn_user_avatar`, `show_user_avatar`).
  - Split **Empty State & Suggestions** into **Empty State Greeting** + **Starter Suggestions**; split **AI Elements: Schema, Env & Package** into 3 dedicated inspector items; split **Left Menubar** (`Sidebar Frame` / `Collapsed Rail`), **Right Dock** (`Dock Shell` / `Active View Indicator`), **Scrollbars** (`Scrollbars` / `Smooth Scroll & Reveal`), and **Overlays** (`Modals & Dialogs` / `Popovers & Morph Popover` / `Command Palette (⌘K)`).
- **Full 20-Component UIStacks Suite & 5 shadcn Variants (`webui/src/components/uistacks/extensions.tsx`, `webui/src/components/ui/shadcn-variants.tsx`, `webui/src/components/ui/Tooltip.tsx`, `webui/src/App.tsx`):**
  - Built the remaining 10 theme-bound UIStacks primitives (`UiStacksCitation`, `UiStacksFeedback`, `UiStacksChatFeedbackForm`, `UiStacksAttachment`, `UiStacksPromptAttachments`, `UiStacksReviewStack`, `UiStacksPromptComposerDocked`, `UiStacksMentionPrompt`, `UiStacksRedactedText`, `UiStacksChatSearch`) and wired all 20 UIStacks primitives + `shadcn` (`code-block`, `questionnaire`, `toast`, `tooltip`, `trace`) as selectable Studio options and dedicated components with independent Border, Corner Radius & Background controls.

## [0.1.148] - 2026-12-09

Fixed the duplicate loading dots animation bug when `Transitions.dev Thinking States` is active, added full dot & progress-bar color customization (presets + custom active & resting hex pickers) for **Thinking Loader & Progress Bar** and **Loaders**, built an official zero-dependency **shadcn/ui AI Elements** (`elements.ai-sdk.dev`) component kit bound strictly to Zenko's theme tokens, and added rich style/variant options across every single Chat Page component so zero Studio items lack customization options.

### Fixed
- **Zero Duplicate Loading Dots (`webui/src/components/transitions/TransitionsPack.tsx`, `webui/src/components/chat/ThinkingActivityKit.tsx`, `webui/src/components/chat/ChatElements.tsx`):**
  - Removed the hardcoded built-in second `<TransitionsMatrixLoader variant="orbit" />` from `TransitionsThinkingStates` by default (`showBuiltInLoader = false`), ensuring `<ThinkingLoaderGlyph>` is the single source of truth across `Thinking Animation` and `Live State Animation` (and hiding all dots cleanly when the loader toggle is turned OFF).
- **Zero Optionless Studio Components (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`):**
  - Added declarative style/variant selectors to all 14 Chat Page components that previously only exposed Border/Radius/Background (`chatcn_mode_switcher`, `chatcn_inline_code`, `chatcn_table`, `chatcn_snippet`, `chatcn_changed_files`, `chatcn_test_results`, `chatcn_stack_trace`, `chatcn_questionnaire`, `chatcn_research_progress`, `chatcn_retrieved_chunks`, `chatcn_follow_ups`, `chatcn_confirmation_card`, `chatcn_background_run`, `chatcn_generation_stats`) and added a permanent Rust schema test enforcing every `chat_page` component exposes at least one style or behavior option.

### Added
- **Thinking Loader Dot & Progress Bar Color Customization (`webui/src/components/views/LoaderDotColorPicker.tsx`, `webui/src/components/views/AppearanceStudio.tsx`, `webui/src/components/chat/ThinkingActivityKit.tsx`, `webui/src/components/views/BeuiFoundationPreviews.tsx`, `crates/zenko-core/src/ui.rs`):**
  - Added curated tone presets (`Theme Accent`, `Pure Ink`, `Quiet Muted`, `Accent + Ink`, `Emerald`, `Arctic Cyan`, `Amber Forge`, `Custom Hex`) plus interactive **Active Dots / Bar Fill** and **Resting Dots / Track** color swatches and full `ColorPicker` controls applied live to Transitions.dev Matrix Dot Loaders, horizontal progress bars, and BeUI loaders.
- **Official shadcn/ui AI Elements Kit & Options (`webui/src/components/ai-elements/{shimmer-and-cot,tools-and-planning,code-and-inspectors,index}.tsx`, `webui/src/components/chat/{AgentResponseFlow,ChatCnToolRenderer,ChatStream,PromptComposer}.tsx`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews}.tsx`):**
  - Added 21 theme-bound **shadcn/ui AI Elements** (`elements.ai-sdk.dev`) primitives with zero extra npm dependencies and wired them as selectable options across Thinking (`AI Elements Shimmer`), Reasoning (`AI Elements Chain of Thought`), Tool Calls (`AI Elements Tool`), Approvals (`AI Elements Confirmation`), Sources (`AI Elements Sources`), Todo/Queue (`AI Elements Queue`), Context Meter (`AI Elements Context`), Suggestions & Follow-Ups (`AI Elements Suggestions`), Checkpoints (`AI Elements Checkpoint`), Plans (`AI Elements Plan`), Tasks (`AI Elements Task`), Commits (`AI Elements Commit`), Agent Cards (`AI Elements Agent`), Changed Files (`AI Elements File Tree`), Test Results (`AI Elements Test Results`), Stack Trace (`AI Elements Stack Trace`), and Snippets (`AI Elements Snippet`).
  - Added 3 dedicated AI Elements Studio items with options and independent chrome: **AI Elements: Artifact Canvas**, **AI Elements: File Tree**, and **AI Elements: Schema, Env & Package**.

## [0.1.147] - 2026-12-09

Fixed the `Message Parts` Studio preview, fixed `Reasoning Effort` and `Context Meter` chrome applying cleanly to their inner interactive controls instead of outer wrapper frames, separated & categorized **Thinking Animation**, **Thinking Loader & Progress Bar** (including Transitions.dev **Matrix Dot Loader** and animated progress bars with add/remove toggle), and **Live State Animation** (including Transitions.dev **Thinking States** cross-blur transitions), added full Composer Menu & Animation customization across Model Picker / `@Context` / Permission / ZMode popovers, and integrated 16 additional Radix `@chatcn` AI Agent Elements into Zenko's Chat Page, specialized tool dispatcher, and Appearance Studio.

### Added
- **Separated Thinking Animation, Loader/Progress Bar & Live State Kit (`webui/src/components/chat/ThinkingActivityKit.tsx`, `crates/zenko-core/src/ui.rs`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/index.css`):**
  - **Thinking Animation (`chatcn_thinking_indicator`):** Customize thinking label motion independently (`Shimmer Label`, `Shimmer + Timer`, Transitions.dev `Thinking States`, `BeUI Thinking Shimmer`, `Soft Accent Pulse`, `Caret Motif`) plus toggle the companion loader ON/OFF (`chatcn_thinking_show_loader`).
  - **Thinking Loader & Progress Bar (`chatcn_thinking_loader`):** Dedicated Studio component featuring Transitions.dev **Matrix Dot Loader** (`Scan`, `Twinkle`, `Orbit`, `Pulse` with circular/square dots toggle & cadence speed), animated horizontal bars (`Sliding Progress Bar`, `Breathing Hairline Bar`, `Segmented Telemetry Bar`), BeUI micro-loaders, or `None` — also added the 4 Transitions.dev Matrix Dot Loaders to Foundation -> Loaders (`OPT_LOADER_VARIANT`).
  - **Live State Animation (`chatcn_run_status`):** Customize live phase transitions (`Thinking` → `Searching` → `Working` → `Writing`) with Transitions.dev **Thinking States**, `Plain Shimmer`, `Status Badge`, `BeUI Agent Progress`, or `State + Progress Bar`, with independent toggles for loader glyph, phase icon, and elapsed timer.
- **Composer Menu Styles, Animations & Popover Chrome (`webui/src/components/chat/{PromptComposer,ModelPicker,ZModeControl}.tsx`, `webui/src/components/ui/chatcn/permission-mode.tsx`, `webui/src/components/chatcn/conversation-and-markdown.tsx`):**
  - Added **Composer Menus & Animations** (`prompt_menu_panel`) with Transitions.dev Dropdown, Spring Pop, Cross-Blur Rise, Gooey Morph, and Instant animations, Compact/Comfortable density, and independent Border/Corner Radius/Background for open composer popovers.
  - Added `model_picker_style` selection directly under **Model Picker & Menu** and `concise_button_style` selection under **ZMode Switcher**, stopping `PromptComposer` from hardcoding either style.
- **16 Official Radix `@chatcn` AI Agent Elements (`webui/src/components/ui/chatcn/`, `webui/src/components/chat/ChatCnToolRenderer.tsx`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews}.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Installed and theme-bound `effort-dial` (wired as `ChatCN Effort Dial` inside `ThinkingControl`), `mention-menu`, `slash-menu`, `mode-switcher`, `model-picker`, `tool-web-search`, `tool-browser`, `tool-memory`, `test-results`, `stack-trace`, `research-progress`, `retrieved-chunks`, `follow-ups`, `confirmation-card`, `background-run`, and `generation-stats` (plus `changed-files`) with zero new npm dependencies.
  - Wired `ToolWebSearch` (`zsearch`/`web_search`), `ToolBrowser` (`zbrowser`/`zcrawl`), and `ToolMemory` (`memory_manage`/`project_brain`) into `ChatCnToolRenderer`'s declarative dispatch table, and exposed every AI Agent Element in Appearance Studio with independent Border / Corner Radius / Background visual sliders.

### Fixed
- **Fixed `Message Parts` Studio Preview (`webui/src/components/views/ChatCnStudioPreviews.tsx`):** Rendered a complete multi-part turn sequencing Reasoning (honoring `chatcn_reasoning_variant`), Tool Calls (honoring `chatcn_tool_variant`), File attachment, Source citation, and Markdown prose.
- **Fixed `Reasoning Effort` & `Context Meter` Inner Component Chrome (`webui/src/components/chat/ThinkingControl.tsx`, `webui/src/components/chatcn/conversation-and-markdown.tsx`, `webui/src/components/uistacks/composer-controls.tsx`, `webui/src/components/beui-kit/components/agents/context-meter.tsx`, `webui/src/components/ui/chatcn/context-meter.tsx`):**
  - Moved `.zchrome-*` overrides off outer preview wrappers directly onto the inner controls (`ChatCnReasoningEffort`, `EffortDial`, `UiStacksEffortSlider`, `UiStacksEffortHeat`, `grid_pills`, `ContextMeter` trigger + popover panel, and `BeuiContextMeter` pill + expanded breakdown panel without inline `borderRadius` conflicts).
- **Fixed Specialized ChatCN Tool Headers (`webui/src/components/chat/ChatCnToolRenderer.tsx`):** Passed `ToolBaseProps` (without clobbering `title`, `detail`, or `icon`) to specialized renderers so `ToolWebSearch`, `ToolBrowser`, `ToolMemory`, and file/shell renderers display their native rich headers and result counts.

## [0.1.146] - 2026-12-09

Added full independent **Border**, **Corner Radius**, and **Background** visual slider customization across every single WebUI component (powered by `ElasticSlider`, `ScrubField`, and `MagneticSlider`), removed all global component chrome cascading so components strictly share only Global Theme Colors, Fonts & Icons, separated every sub-component inside the Chat Input Box into its own customizable item, added dedicated **Agent Tree Rail & Steps** and **Worked For Summary** customization pages, and fixed theme & variant reactivity on agent execution trees.

### Added
- **Tactile Visual Slider Suite (`webui/src/components/sliders/{ElasticSlider,ScrubField,MagneticSlider}.tsx`, `webui/src/index.css`):**
  - Integrated `ElasticSlider` (`uibrik/elastic-slider` rubber-band stretch physics), `ScrubField` (`@react-bits/ScrubField-TS-TW` horizontal scrubbable numeric chip with Shift/Alt precision & click-to-type), and `MagneticSlider` (`transitions.dev` `.t-mslider*` motion tokens with magnetic stop overshoot & `prefers-reduced-motion` guard).
  - Built `ComponentChromePanel` (`webui/src/components/views/ComponentChromePanel.tsx`) replacing old dropdown selects and global-inheritance boilerplate across all components with direct visual **Border** (style Magnetic Slider, exact `px` ScrubField, borderless/transparent/custom color), **Corner Radius** (`0px–32px` Elastic Slider, ScrubField, `Pill` snap), and **Background** (surface Magnetic Slider, `0%–100%` opacity Elastic Slider, ScrubField, transparent/custom fill color).
  - Upgraded all numeric `range` controls in `AppearanceStudio` to use `ElasticSlider` + `ScrubField`.
- **Dynamic Scoped `.zchrome-<key>` CSS Engine (`crates/zenko-core/src/ui.rs`, `webui/src/lib/{chrome,api,types}.ts`):**
  - Extended `SurfaceChromeOverride` with `border_width_px`, `border_color`, `radius_px`, `bg_color`, and `bg_opacity` (fully backwards-compatible) and added `buildComponentChromeCss()` / `syncComponentChromeStyleTag()` to emit live scoped `.zchrome-<key>` CSS rules (including `box-shadow: none` override for truly borderless ChatCN surfaces).
- **Agent Tree Rail & Worked For Customization (`webui/src/components/chat/AgentResponseFlow.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Added dedicated **Agent Tree Rail & Steps** (`chatcn_tree_rail`) customization: connector style (`Curved Elbow`, `Straight Rail`, `Dotted Guide`, `Step Nodes`, `Borderless Indent`), row spacing (`Compact`, `Balanced`, `Spacious`), step icon toggle, step duration toggle, and independent Border / Corner Radius / Background.
  - Added dedicated **Worked For Summary** (`chatcn_worked_for`) customization: summary style (`Minimal Line`, `Compact Pill`, `Hairline Bar`, `Collapsible Card`), duration toggle, action breakdown toggle, expanded-by-default toggle, and independent Border / Corner Radius / Background.
- **Separated Chat Input Box Sub-Components (`webui/src/components/chat/{PromptComposer,ModelPicker,ZModeControl}.tsx`, `crates/zenko-core/src/studio_schema/tree.rs`):**
  - Split **Prompt Input Shell**, **Attach / Context Trigger**, **Model Picker Trigger**, **Permission Mode Selector**, **ZMode Switcher**, **Reasoning Effort**, **Context Meter**, **Inline Chips**, and **Send Button** into independent Studio components with isolated `.zchrome-*` hooks and live previews.

### Fixed & Changed
- **Fixed Image 1 Tree Rail, Thought & Tool Customization + Theme Sync (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/lib/api.ts`, `webui/src/components/chat/ModelPicker.tsx`):**
  - Wired `ThoughtTreeRow` to visually honor all `chatcn_reasoning_variant` styles (`minimal`, `inline`, `card`, `beui_reasoning`) + independent `reasoning` chrome, and `ToolTreeRow` to honor all `chatcn_tool_variant` styles (`inline`, `card`, `beui_activity`, `beui_tool_result`) + independent `tool_call` chrome directly on tool rows.
  - Refreshed `--border-strong` explicitly inside `applyUiCustomization()` so switching Global Themes immediately updates tree-rail connectors and borders.
  - Fixed `ModelPicker` discarding `pillClass` whenever `triggerChrome !== 'bordered_filled'`.
- **Removed Global Component Chrome Cascading (`crates/zenko-core/src/studio_schema/tree.rs`, `webui/src/components/chat/{ChatStream,PromptComposer}.tsx`, `webui/src/components/views/ChatCnRichPreviews.tsx`):**
  - Replaced global `Borders, Corners & Backgrounds` (`chatcn_surface_chrome`) with **Chat Canvas & Column** (`chatcn_canvas_layout`) and removed cascading `[data-chatcn-border]` / `[data-chatcn-corners]` / `[data-chatcn-surface]` attributes.
  - Added a `zenko-core` invariant test verifying every component exposes independent `ControlKind::SurfaceChrome` with zero global component chrome controls.

## [0.1.145] - 2026-12-09

Upgraded all three Agent Working Modes (`Interleaved Trace`, `Calm Live Status`, `Vertical Stream`) with a unified single-turn curved tree-rail response flow (inspired by `jahed/ai-agent-response`), fixed duplicate assistant messages & avatars during mid-turn interim updates or context compaction, tucked `Context compacted` checkpoints directly inside the collapsible `Worked for` drawer, auto-collapsed all completed thinking/tools/interim notes/compactions into a single `Worked for` disclosure above clean output markdown, and unwrapped deferred `invoke_tool` calls to show real tool names & target chips.

### Fixed
- **Single Message & Single Avatar per Turn (`webui/src/components/chat/ChatStream.tsx`, `webui/src/App.tsx`):**
  - Stopped `groupEvents()` from splitting one assistant turn into two separate assistant messages (with duplicate avatars and footers) when mid-turn `compaction_checkpoint` events or interim prose arrive before the turn finishes.
  - Merged trailing in-flight persisted assistant blocks seamlessly into the active live assistant `<Message>` during mid-turn reloads (`plan_updated`, `brainstorm_recorded`, SSE resync) so the agent avatar is rendered strictly once per turn.
  - Wired `orchestrator_updated` (`stage === 'compaction'`) events directly into `liveTimeline` so live context compactions appear inside the active work trace instead of disconnecting the stream.
- **Unwrapped Deferred `invoke_tool` & `batch_tools` Labels (`webui/src/components/chat/ChatCnToolRenderer.tsx`, `webui/src/components/chat/AgentResponseFlow.tsx`):**
  - Replaced generic `Invoke tool` rows with `unwrapNormalizedTool()` and a zero-regex deterministic JSON scanner fallback (`extractJsonStringField`) so even truncated live SSE `invoke_tool` previews unwrap cleanly to real verbs & targets (e.g. `Fetch spreadjam.com`, `Read auth.ts`, `Search RFC 7519`), and `batch_tools` summarizes inner call counts & tools.

### Changed & Added
- **Curved Tree-Rail Agent Response Flow & Completed `Worked for` Auto-Collapse (`webui/src/components/chat/AgentResponseFlow.tsx`, `webui/src/components/chat/AgentExecutionChain.tsx`):**
  - Built `AgentResponseFlow` strictly inheriting Zenko's global 60/30/10 theme tokens, global icon pack, and per-component `component_chrome.agent_work` Border, Corner Radius & Background overrides across all three working modes (`interleaved`, `calm_status`, `vertical_stream`).
  - Live turns stream thinking in-place then auto-fold into `Thought process Xs`, connect tools & context compactions along a curved left tree-rail with compact file chips (`[📄 auth.ts]`), and auto-fold earlier completed work phases into concise action summaries (`> read 2 files · searched 1 time`) above interim progress notes within the same message.
  - Completed turns across all three modes auto-collapse all thoughts, tool calls, interim progress notes, and `Context compacted` events into one clickable **`Worked for Xs · summary`** disclosure so only the clean final output markdown renders by default.
- **Appearance Studio Schema & Interactive Preview (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Updated `Agent Working Mode` (`chatcn_mode`) descriptions, added per-component Border, Corner Radius & Background controls (`component_chrome.agent_work.{border,radius,bg}`), and upgraded `ChatCnModeOverviewPreview` with multi-phase live working vs. collapsed `Worked for` inspection controls.

## [0.1.144] - 2026-12-08

Deduplicated the assistant turn metadata footer into a single unified bottom telemetry bar, added full User & Agent avatar selection and per-avatar customization in Appearance Studio, fixed Temporary Chat mode restoring your previous active session when toggled off, and integrated all 28 official `@beui/*` components as selectable Chat Page & Foundation options with independent per-component Border, Corner Radius, and Background customization.

### Fixed
- **Deduplicated Assistant Turn Footer (`webui/src/components/chat/ChatStream.tsx`):**
  - Removed the redundant upper `<MessageMeta>` line above assistant actions and folded short model name, duration (`37.5 s`), and relative timestamp (`1m ago` with exact date tooltip) into the single unified bottom `AssistantMessageFooter` alongside token/cache/cost telemetry (`187k tok · 130k cached · $0.0120`) with zero duplicate rows.
- **Temporary Chat Session Restore (`webui/src/App.tsx`):**
  - Preserved the active non-ephemeral session ID in `prevSessionBeforeTempRef` when entering Temporary / Incognito Chat mode and automatically restored + reloaded that session when toggling Temporary Chat OFF (clearing cleanly whenever the user manually switches chats, starts a new chat, or promotes the temporary session).

### Added
- **User & Agent Avatar Selection & Customization (`webui/src/components/chat/ChatStream.tsx`, `webui/src/components/beui/ZenkoAvatars.tsx`, `crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Replaced hardcoded gutter avatars with `ZenkoChatGutterAvatar` backed by Zenko's 10 handcrafted Fox emblems (plus `chatcn_motif` and `hidden`), 10 human/profile/monogram User avatars, 6 container frame styles, and independent per-avatar Border, Corner Radius, and Background overrides.
  - Added a dedicated **Avatars (User & Agent)** (`chatcn_avatars`) component page with live interactive preview under **Chat Page -> Messages & Conversation**.
- **All 28 `@beui/*` Components as Selectable Options + Per-Component Border, Radius & Background (`webui/src/components/beui-kit/`, `crates/zenko-core/src/{ui.rs,studio_schema/mod.rs,studio_schema/tree.rs}`, `webui/src/lib/{chrome,types}.ts`, `webui/src/components/chat/{ChatStream,ChatCnToolRenderer,PromptComposer}.tsx`, `webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews,BeuiFoundationPreviews,StudioPreviews}.tsx`):**
  - Installed and theme-adapted all 28 official `@beui/*` registry components (`agent-activity`, `reasoning-text`, `thinking-shimmer`, `agent-progress`, `approval-card`, `citations`, `code-block`, `context-meter`, `file-diff`, `message`, `message-bubble`, `message-scroller`, `prompt-input`, `streaming-response`, `todo-list`, `tool-approval`, `tool-result`, `alert`, `animated-badge`, `animated-toast-stack`, `checkbox`, `loader`, `popover`, `popover-morph`, `smooth-scroll`, `scroll-reveal`, `tabs`, `expandable-tabs`) strictly onto Zenko's global 60/30/10 CSS tokens, global themed icon proxy, and zero-WASM Prism syntax highlighting.
  - Extended `SurfaceChromeOverride` (`border`, `radius`, `bg`) and `resolveComponentChrome()` so every component exposes independent **Border Override**, **Corner Radius Override**, and **Background Override** controls reflected live across both the workspace and Appearance Studio previews.
  - Added dedicated **Tool Approval & Approval Card** (`chatcn_approval`), **Animated Badges** (`animated_badges`), **Checkboxes** (`checkbox_style`), and **Loaders** (`loaders_style`) Studio component pages.

## [0.1.143] - 2026-12-08

Restored Zenko's classic Chat Page column width, prompt box height & width, and bottom message action bar; fixed Prompt Input toolbar overflow and Reasoning Effort live previews; promoted Left Menubar and Right Dock back to top-level Appearance Studio categories; moved Global Typography and Global Icon Family into Global Theme; and removed global card/border/radius/canvas clutter from Foundation & Primitives in favor of per-component customization.

### Restored & Fixed
- **Classic Chat Page Width, Prompt Box Sizing & Overflow Fix (`webui/src/components/chat/{ChatStream,PromptComposer}.tsx`, `webui/src/components/ui/chatcn/{conversation,prompt-input}.tsx`):**
  - Restored pre-`v0.1.140` conversation widths (`narrow: 680px`, `balanced: 780px`, `wide: 960px`, `full: none`) and generous left/right padding (`px-5 sm:px-14 md:px-16`).
  - Restored classic composer height (`min-h-[60px]`, `14.5px` relaxed textarea, crisp toolbar divider) and widths (`compact: 680px`, `balanced: 780px`, `wide: 920px`).
  - Replaced `min-w-fit` with `min-w-0 flex-1 flex-wrap` on `PromptInputTools` and added `flex-wrap justify-between` on `PromptInputToolbar` + full-width Studio preview framing so prompt controls align cleanly and never overflow at any width.
- **Classic Bottom Turn Action Bar (`webui/src/components/chat/ChatStream.tsx`, `crates/zenko-core/src/ui.rs`, `webui/src/lib/themed-lucide.tsx`):**
  - Restored the pre-`v0.1.140` `AssistantMessageFooter` (Copy, Regenerate, Citations, and compact tabular token/cache/cost telemetry) by default, while keeping ChatCN `MessageFeedback` and `ReadAloud` available as opt-in toggles in Studio (and fixed `Volume2` rendering an actual speaker glyph).
- **Dynamic Reasoning Effort Preview (`webui/src/components/views/ChatCnStudioPreviews.tsx`):**
  - Wired `ChatCnReasoningEffortPreview` to render the live `<ThinkingDepthInlineSection>` matching `ui.components.composer.thinking_selector_style` so every selectable effort style updates the preview immediately.

### Changed (Appearance Studio Architecture)
- **Global Theme Now Owns Colors, Fonts & Icons (`crates/zenko-core/src/studio_schema/{mod,tree}.rs`, `crates/zenko-webui/src/api/auth.rs`, `webui/src/components/views/AppearanceStudio.tsx`, `webui/src/App.tsx`):**
  - Added declarative `GLOBAL_THEME_SCHEMA` (`ui_typeface`, `mono_typeface`, `icon_families`) served via `/api/bootstrap` and rendered directly inside **Global Theme** alongside the 60/30/10 palette and `CustomFontStudio`.
- **Dedicated Top-Level Left Menubar & Right Dock Categories (`crates/zenko-core/src/studio_schema/tree.rs`, `crates/zenko-webui/src/lib.rs`):**
  - Split `navigation` back into distinct top-level **Left Menubar** (`left_menubar`) and **Right Dock** (`right_menubar`) categories with border, corner radius, and background controls.
- **Decluttered Foundation & Primitives (`crates/zenko-core/src/studio_schema/tree.rs`):**
  - Removed `UI Font & Scale`, `Code & Mono Font`, `Icon Family & Style`, `Dock Slot Overrides`, `Cards, Borders & Radius`, and `Canvas Texture & Density` from `Foundation & Primitives`, placing card/border/corner/background controls directly on individual components (`Chat Page`, `Left Menubar`, `Right Dock`, `Dashboard`).

## [0.1.142] - 2026-12-08

Fixed the duplicate thinking animation in Interleaved Trace mode, tightened the default prompt composer width, installed the complete 58-component official ChatCN Radix suite into the Chat Page and Appearance Studio as separate individually previewed components, and added theme-bound Borders, Corners, and Backgrounds customization.

### Fixed
- **Duplicate Thinking Animation in Interleaved Mode (`webui/src/components/chat/ChatStream.tsx`):** Suppressed the trailing `<ThinkingIndicator>` whenever an active streaming `<Reasoning>` block or running tool row is already animating, and transitioned `live-thinking` to completed once tools start executing so only one live indicator renders at a time.
- **Sleeker Prompt Box Width (`webui/src/components/chat/PromptComposer.tsx`, `crates/zenko-core/src/ui.rs`):** Reduced the default prompt box width from `740px` to a compact, balanced `620px` (`chatcn_composer_width`: `compact` 560px / `balanced` 620px / `wide` 700px / `match_stream`).
- **Studio Preview Context Guard (`webui/src/components/views/ChatCnStudioPreviews.tsx`):** Wrapped the `ScrollToBottom` Studio preview inside `<Conversation>` so it mounts cleanly without context errors.

### Added
- **Full Official ChatCN Component Suite (34 Newly Installed Primitives + Hooks/Libs):** Installed `message-parts`, `message-feedback`, `read-aloud`, `inline-chip`, `math` (lazy KaTeX), `mermaid` (lazy theme-bound Mermaid), `file-card`, `json-viewer`, `ansi-output`, `snippet`, `trace`, `trace-group`, `tool-web-fetch`, `tool-file-read`, `tool-file-edit`, `tool-file-write`, `tool-search-code`, `tool-bash`, `tool-code-exec`, `tool-mcp`, `tool-fallback`, `subagent`, `handoff`, `agent-card`, `agent-notification`, `commit-card`, `changed-files`, `rate-limit-banner`, `cost-display`, and `safety-notice` (with all icons routed through `webui/src/lib/{chatcn-icons,themed-lucide}.tsx`).
- **Specialized ChatCN Tool Dispatch & Rich Markdown (`webui/src/components/chat/ChatCnToolRenderer.tsx`, `webui/src/components/ui/chatcn/markdown.tsx`, `webui/src/components/chat/ChatStream.tsx`):**
  - Wired declarative tool dispatch (`ToolFileRead`, `ToolFileEdit`, `ToolFileWrite`, `ToolSearchCode`, `ToolBash`, `ToolWebFetch`, `ToolCodeExec`, `ToolMcp`, `CommitCard`, `Subagent`, `ToolFallback`), optional `Trace`/`TraceGroup` grouping, `Plan`, `TodoList`, `Sources`, `MemoryChip`, `CostDisplay`, `MessageFeedback`, `ReadAloud`, `RateLimitBanner`, `SafetyNotice`, `SystemNotice`, `AgentNotifications`, and composer `InlineChip` mentions.
  - Wired `Markdown` fenced blocks declaratively to `Mermaid`, `MathFormula` (KaTeX), `JsonViewer`, `AnsiOutput`, and `Snippet`.
- **58 Separate Chat Page Studio Components + Borders, Corners & Backgrounds (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/index.css`, `webui/src/components/views/{ChatCnStudioPreviews,ChatCnRichPreviews,AppearanceStudio}.tsx`):**
  - Expanded the Appearance Studio `Chat Page` section into 8 organized groups containing all 58 separate ChatCN components with live interactive previews and removed restrictive mode-hiding rules so every component stays browsable.
  - Added live CSS-variable chrome customization for Chat Page and Prompt Box **Borders** (`default`, `none`, `hairline`, `crisp`, `accent_tint`), **Corners** (`inherit`, `sharp`, `subtle`, `rounded`, `soft`, `pill`), and **Backgrounds** (`clean`..`vignette` canvas + `default`, `transparent`, `subtle`, `card`, `elevated`, `tinted` surfaces), strictly inheriting Zenko's active 60/30/10 theme tokens.

## [0.1.141] - 2026-12-07

Fixed the blank WebUI page crash introduced when mounting official ChatCN Radix Tooltip primitives without a root `<TooltipProvider>`, corrected Radix `<PopoverTrigger asChild>` composition in the prompt composer, and added a theme-aware root React `ErrorBoundary`.

### Fixed
- **Missing Radix `<TooltipProvider>` Root Crash (`webui/src/main.tsx`):** Wrapped `<App />` inside ChatCN's `<TooltipProvider>` (`TooltipPrimitive.Provider`) so `PromptInputButton`, `MessageAction`, `CodeBlock`, `DiffViewer`, and `QueuedMessages` tooltips mount cleanly instead of throwing `` `Tooltip` must be used within `TooltipProvider` `` on first render.
- **Radix Trigger Composition (`webui/src/components/chat/PromptComposer.tsx`):** Inverted `<PopoverTrigger asChild>` and `<Tooltip>` nesting on the context-mention trigger button (`<Tooltip><PopoverTrigger asChild><PromptInputButton ... /></PopoverTrigger></Tooltip>`) so Radix Slot forwards refs and click handlers cleanly to the underlying `<button>`.
- **Resilient Root Error Fallback (`webui/src/main.tsx`):** Added `RootErrorBoundary` styled strictly with Zenko's active global CSS theme tokens (`--bg`, `--surface`, `--border`, `--fg`, `--muted`, `--accent`) so any unexpected render exception displays a readable diagnostic and reload button rather than an opaque blank screen.

## [0.1.140] - 2026-12-07

Rebuilt Zenko's **Chat Page, Prompt Composer, and Chat Page Appearance Studio** from scratch on official **ChatCN (`chatcn.dev`) Radix primitives** — removing all legacy chat/composer UI bloat and border/background chrome overrides while preserving Navigation, Foundation, Workspace Views, Knowledge Graph, and Zenko Browser customization intact.

### Added & Rebuilt
- **Official ChatCN Primitives, Theme Tokens & Global Icon Bridge (`webui/components.json`, `webui/src/components/ui/chatcn/*`, `webui/src/hooks/use-chatcn-*.ts`, `webui/src/lib/{chatcn-icons.tsx,chatcn-highlighter.ts,themed-lucide.tsx}`, `webui/src/index.css`):**
  - Registered `@chatcn` (`https://chatcn.dev/r/radix/{name}.json`) in `webui/components.json` and installed 62 official ChatCN Radix primitives, hooks, and utilities (`Conversation`, `Message`, `MessageActions`, `MessageEdit`, `BranchNavigator`, `MessageError`, `ScrollToBottom`, `EmptyState`, `Suggestions`, `Reasoning`, `ToolCall`, `ThinkingIndicator`, `RunStatus`, `ShimmerText`, `StreamingCaret`, `Markdown`, `CodeBlock`, `DiffViewer`, `PromptInput`, `SendButton`, `PermissionMode`, `ContextMeter`, `QueuedMessages`, `MemoryChip`).
  - Bound every `--chatcn-*` CSS token in `webui/src/index.css` strictly to Zenko's live global 60/30/10 theme tokens (`--bg`, `--surface`, `--card`, `--border`, `--fg`, `--muted`, `--accent`, `--primary`, `--primary-fg`, `--destructive`, `--success`, `--warning`) and bridged `@/lib/chatcn-icons.tsx` through `themed-lucide.tsx` so every global theme and icon pack works automatically with zero hardcoded colors or SVGs.
  - Backed `chatcn-highlighter.ts` synchronously with `prism-react-renderer` and `markdown.tsx` with `react-markdown` + `remark-gfm` (zero extra runtime dependencies; main JS bundle shrank by ~204 kB).
- **Clean 3-Mode ChatCN Chat Page & Prompt Composer (`webui/src/components/chat/{ChatStream,PromptComposer}.tsx`, `webui/src/App.tsx`):**
  - Rebuilt `ChatStream.tsx` cleanly around 3 declarative Agent Working Modes via `ChatCnAgentFlow`:
    1. **`interleaved` (Interleaved Trace):** Chronological `Thought for Ns >` disclosures, borderless inline tool rows (`Search code`, `Read file`, `Edit file`, `Run command` with timings, diffs & inline approvals), interim updates in flow, and live shimmering `Thinking` indicator.
    2. **`calm_status` (Calm Live Status):** Single calm animated shimmer status line (`Writing 3s` / `Thinking` / `Searching`) above live streaming markdown with caret and zero tool-row clutter.
    3. **`vertical_stream` (Vertical Stream):** Top live `Thinking` animation → live expanded streaming `Reasoning` block underneath → vertical `ToolCall` rows → final `Markdown` output.
  - Rebuilt `PromptComposer.tsx` cleanly on ChatCN `PromptInput`, `PromptInputTextarea`, `PermissionMode`, `ModelPicker` (with `ReasoningEffort`), `ZModeControl`, `ContextMeter`, `QueuedMessages`, and morphing `SendButton`.
- **Dynamic Mode-Driven ChatCN Studio & Previews (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `webui/src/components/views/{ChatCnStudioPreviews,StudioPreviews,AppearanceStudio,StudioAnimatedPreviews}.tsx`):**
  - Replaced the legacy bloated `chat_page` and `chat_input` Studio categories with one focused **Chat Page** category containing only the active ChatCN components and their native props (zero border/background override knobs).
  - Wired dynamic mode-aware visibility (`SUB_VISIBILITY_RULES`) so switching between `Interleaved Trace`, `Calm Live Status`, and `Vertical Stream` shows only the matching ChatCN components and live interactive previews.

## [0.1.139] - 2026-12-07

Refined the **Dual Cards (`split_two_cards`)** agent activity layout into a clean vertical card stack and removed the **Chat / Temp** toggle from the chat input box for a calmer composer bar (Temporary / Incognito Chat remains accessible via the Right Dock toggle and `⌘K` Quick Search).

### Changed & Removed
- **Vertical Dual Cards Layout (`webui/src/components/chat/AgentExecutionChain.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/}`, `webui/src/lib/api.ts`, `webui/src/components/views/AppearanceStudio.tsx`, `webui/src/App.tsx`):**
  - Updated `SplitTwoCardsBody` to stack full-width collapsible cards vertically (`Thinking` → `Tool Calls` → `Updates` → extra sections) instead of placing them side-by-side horizontally, using the `Layers` icon in the chain header.
  - Updated `default_split_cards_layout` and the `Dual Cards Workbench` preset to `"stacked"`, and removed the horizontal side-by-side layout selector from Studio while preserving backward-compatible `config.toml` deserialization.
- **Cleaner Chat Input Box (`webui/src/components/chat/PromptComposer.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/}`, `webui/src/components/views/StudioPreviews.tsx`, `webui/src/lib/api.ts`, `webui/src/App.tsx`):**
  - Removed the inline `Chat / Temp` (`UiStacksChatModeToggle`) control from the composer toolbar and cleaned up its Studio controls and preview while preserving full Temporary Chat access via the Right Floating Dock button and `⌘K` Global Quick Search.

## [0.1.138] - 2026-12-06

Major **Chat Page & Appearance Studio Architecture Upgrade** — introducing 3 first-class Agent Flow Pillars with a dynamic pillar-aware customization sidebar, removing the top Chat Header Bar in favor of an Incognito-style Floating Mode Menu + Right Dock toggle, fixing all User Prompt Bubble & schema-to-UI override mismatches, and separating every bundled component (metadata, thinking indicators, badges, and all 10 Rich Artifacts) into dedicated pages with independent Border & Background customization.

### Added
- **3 First-Class Agent Flow Pillars & Dynamic Pillar-Aware Sidebar (`crates/zenko-core/src/{ui.rs,studio_schema/}`, `webui/src/components/{chat/AgentExecutionChain.tsx,views/AppearanceStudio.tsx}`):**
  - Added `agent_flow_pillar` (`chain` | `parallel_cards` | `unified_thinking`) alongside the new ChatGPT-style **`unified_thinking`** flow mode (single calm animated Thinking/Working status + optional brief interim words with zero tool call clutter, collapsing to a quiet `Thought for Ns` disclosure on finish).
  - Added declarative `SUB_VISIBILITY_RULES` in `AppearanceStudio.tsx` so switching to **Unified Calm Thinking** automatically hides irrelevant pages (`Tool Call Cards`, `Chain Borders, Surface & Radius`) and filters `execution_flow_mode` options to the active pillar; `Motion Loader Glyph` likewise hides unless `BeUI Motion Loader` is active.
  - Added bi-directional sync between `agent_flow_pillar` and `execution_flow_mode`, plus a dedicated **`Calm Thinking (ChatGPT Style)`** Chat UI preset.
- **Incognito-Style Floating Mode Menu & Right Dock Toggle (`webui/src/components/chat/FloatingModeMenu.tsx`, `webui/src/components/beui/FloatingDock.tsx`):**
  - Removed the permanent top `ChatHeader` bar (`ChatHeader.tsx` deleted) for a serene, open chat canvas with zero persistent top chrome.
  - Added a 1-click **Temporary / Incognito Chat** button (`EyeOff`, toggleable via `components.right_menubar.show_mode_toggle`) in all Right Floating Dock styles.
  - Added `<FloatingModeMenu />` with customizable Incognito-style canvas mode backdrop (`subtle_tint` | `top_hairline` | `corner_watermark` | `none`), sleek floating HUD styles (`floating_pill` | `glass_bar` | `minimal_chip` | `compact_badge`), 4 viewport positions (`top_center` | `bottom_above_composer` | `top_right` | `bottom_right`), and independent Border & Background controls — rendered only when Temporary Chat, Plan Mode, or Subagent View is active.
- **1-Component = 1-Page Separation & Universal Per-Component Border + Background Overrides (`crates/zenko-core/src/{ui.rs,studio_schema/}`, `webui/src/lib/chrome.ts`):**
  - Added `component_chrome: BTreeMap<String, SurfaceChromeOverride>` and `artifact_styles: BTreeMap<String, String>` in `ChatPageSlotConfig`, paired with one shared `webui/src/lib/chrome.ts` resolver strictly inheriting global 60/30/10 CSS tokens (zero per-component color or font pickers).
  - Split **Stream Layout & Rhythm** into **Conversation Layout** (with subtle play-once turn entrance animation in preview) and **Chat Scroller**.
  - Split **Badges & Metadata** into 4 dedicated pages — **Model Badge**, **Message Timestamps** (with `12h` / `24h` / `relative` format selector), **Day & Compaction Dividers**, and **Token & Cost Readout** — each with independent Border & Background controls.
  - Split **Live Thinking Indicator** into **Live Thinking Indicator** and **Motion Loader Glyph**, each with dedicated Border & Background customization.
  - Split **Skills & Memory Badges** into independent **Skill Badges** and **Memory & Vault Badges** pages, plus separated **Footer Actions Bar** from **Source Citations**.
  - Split **Rich Artifacts & GenUI** into **10 individual dedicated pages** (`Math Equations`, `Mermaid Diagrams`, `JSON Viewer`, `ANSI Terminal Output`, `Git Commit Cards`, `Test Results`, `Package Info`, `API Schema Display`, `Deploy Status`, `GenUI & Document Viewer`), each with its own display mode (`Rich Interactive`, `Compact Card`, `Plain Code Block`, `Hidden`) and independent Border & Background overrides.
  - Added dedicated per-component Border & Background customization across **Tool Call Cards**, **Reasoning Blocks**, **Code Blocks**, **Code Diffs**, **Terminal & Shell**, **Data Tables**, **File Trees**, **Web Search Results**, **Tasks & Plan Cards**, **Permission Approvals**, **Clarifications & Prompts**, **Restore Points & Rewind**, **Notice Banners**, and **Error & Stopped States**.

### Fixed
- **User Prompt Bubble & All Schema↔Frontend Key Mismatches (`webui/src/lib/chrome.ts`, `ChatStream.tsx`, `StudioPreviews.tsx`, `AgentExecutionChain.tsx`, `PromptComposer.tsx`, `KnowledgeGraphView.tsx`):**
  - Fixed `user_bubble_border` (`hairline`, `accent_edge`, `dashed`, `none`), `user_bubble_bg` (`card`, `surface`, `accent_tint`, `accent_solid`, `transparent`), and `show_user_label` across ALL bubble presets (including `ChatCnMessage` and `EaseMessageBubble`) in both live chat and Studio previews.
  - Aligned `assistant_surface_border` (`top_rule`), `assistant_surface_bg` (`canvas_match`), `chain_padding_style` (`balanced`), `composer.shell_bg_style` (`canvas`), and `knowledge_graph` (`clusters`, `centrality`, `floating_cards`) keys cleanly with `zenko-core`.

## [0.1.137] - 2026-12-06

Fixed the Appearance Studio hover-triggered layout glitch, eliminated all remaining infinite top-preview animations, and removed the orange modified status dots from the customization sidebar.

### Fixed & Polished
- **Eliminated Option-Hover Layout Glitch & Sidebar Dots (`webui/src/components/views/AppearanceStudio.tsx`):**
  - Removed transient hover stage-swapping (`hoverPreview`) from Style Selector, Chat UI Preset, and Customize pills so moving the pointer across options never restarts animations or shifts hero showcase height beneath the cursor.
  - Restricted automatic animation replays strictly to explicit **`Replay`** clicks or primary style/preset selections — structural tweaks (borders, backgrounds, radius, toggles) now apply instantaneously in-place without jolting the showcase.
  - Removed all orange modified dots from the left customization menu categories, sub-items, and section labels for a clean, distraction-free navigation rail.
- **Zero Infinite Animations in Top Showcase (`webui/src/components/views/{StudioPreviews,BrowserOverlayStudio,StudioAnimatedPreviews}.tsx`):**
  - Stopped `LiveLoadingStagePreview` cleanly into a settled `"Ready"` state after its single play-once burst (animates again on hover or `Replay`).
  - Stopped `ComposerAnimationPreview` cleanly after its single play-once beam burst even when `animation_trigger` is set to `always` (re-triggers on hover or `Replay`).
  - Converted `KnowledgeGraphPreview` SVG edge pulses from `repeatCount="indefinite"` to single-pass `repeatCount="1"` glides triggered on mount, hover, or `Replay`.
  - Converted `ZenkoBrowserLivePreview` from an infinite 2.3s `setInterval` + always-on beam to a clean play-once cursor glide + beam burst re-triggered on hover or `Replay`.

## [0.1.136] - 2026-12-06

Refined Zenko's **Appearance Studio** into a calm, single-stage showcase layout — eliminating simultaneous looping multi-card galleries and miniature thumbnail walls in favor of one spacious full-component hero stage with **play-once + Replay** and **hover-triggered** animations, clean minimal style pills directly underneath, and context-aware customization rows.

### Refined & Simplified
- **Serene Single-Stage Showcase Layout (`webui/src/components/views/AppearanceStudio.tsx`):**
  - Replaced the busy split-pane and multi-card preview wall with one centered editorial column (`max-w-[780px]`): subtle breadcrumb, clean Title + 1-line subtitle, quiet top-right floating Sun/Moon capsule, and one generous rounded full-component showcase stage (`min-h-[320px]`) with zero cluttered toolbar chrome.
  - Placed clean, typography-only **Style Selector pills** directly beneath the showcase (hover previews transiently inside the hero stage; click applies cleanly) paired with a single quiet active-style hint line — removing `VariantPreviewCard.tsx` and `StudioOptionThumbnail.tsx` (-79 kB bundle reduction).
  - Grouped structural customization controls (Borders, Backgrounds, Radius, Padding, Behavior Toggles, Sliders) into a clean, flat hairline **Customize** property list with declarative context-aware visibility (`CONTROL_VISIBILITY_RULES`) so only options relevant to the currently selected style are shown.
- **Play-Once + Replay & Hover-Only Motion Discipline (`webui/src/components/views/{StudioAnimatedPreviews,StudioPreviews}.tsx`):**
  - Replaced infinite continuous preview loops with clean **play-once** hooks (`usePlayOnceTokenStream`, `usePlayOnceAgentRun`, `usePlayOnceBurst`) so animated flows (Streaming, Execution Chain, Agent Activity, Thinking Trace, Chat Style Presets, Loaders, Composer Beams, Knowledge Graph pulses) play through ONCE cleanly and settle to rest — with a single quiet floating **`Replay`** button in the showcase corner so you can tweak options and replay on demand.
  - Interactive elements (Buttons, Model & Skill Badges, Icons, Links, Tooltips, Avatars, Send Button, Loaders, Composer Beams) stay calm at rest and animate purely on **hover or click** (`Hover or click to test motion`), eliminating visual distraction and idle animation overhead.

## [0.1.135] - 2026-12-06

Upgraded Zenko's **Appearance Studio** with **real live continuously looping animations** and a minimal **VariantPreviewCard gallery** architecture (inspired by clean real-component variant stages), and redesigned the **Knowledge Graph** into a minimal, full-bleed cosmic constellation canvas with floating glass HUD controls, theme-harmonized per-domain colors, gradient relation beams, and flowing pulse particles.

### Added & Refined
- **Real Live Animated Previews & Minimal Variant Gallery in Appearance Studio (`webui/src/components/views/{VariantPreviewCard,StudioAnimatedPreviews,StudioPreviews,AppearanceStudio}.tsx`):**
  - Built `StudioAnimatedPreviews.tsx` with reduced-motion-safe live simulation hooks (`useSimulatedTokenStream`, `useSimulatedAgentRun`, `useSimulatedTicker`) and declarative real-component renderers so every animated customization control plays its actual live animation continuously inside the preview:
    - **Streaming Responses (`streaming_style`)**: live token-by-token streaming loops across all 9 streaming engines (`beui_stream`, `chatcn_streaming_text`, `interior_stream`, `kobra_stream`, `transitions_stream`, `easeui_stream`, `rareui_stream`, `aui_streaming_text`, `editorial`).
    - **Agent Activity & Execution Flow (`execution_flow_mode`, `activity_style`, `thinking_style`)**: live multi-phase agent runs stepping through Thinking → running Tool Calls → Interim Notes → auto-collapsing into `"Completed 5 steps"` (or dual Thinking + Tool Calls cards / TUI tree / Step cards) and live streaming reasoning traces.
    - **Loaders, Beams, Carets, Links & Motion (`loading_style`, `loader_variant`, `border_animation`, `input_caret_style`, `link_hover_style`, `motion.preset`, `buttons.motion`, `theme_transition`, `theme_toggle_icon`, `tooltip_motion`, `icons.pack`, `orb_style`, `browser.beam_style`)**: real live animated loaders, traveling border beams, typing caret loops, spring motion curves, and theme transition previews.
  - Created `VariantPreviewCard.tsx` (minimal hairline header with Title, `Default`/`Live`/`Active` pills, spacious `bg-[var(--bg)]` real-component stage, and quiet `Select`/`Selected` footer) and upgraded `AppearanceStudio.tsx` to a minimal gallery-first layout with a compact structural toolbar strip (borders, backgrounds, radii, toggles, sliders) that live-updates every card below, plus global **Live / Pause**, **Replay**, and optional **Stage** toggles and live animated Prebuilt Chat UI Preset cards.
- **Minimal Cosmic Knowledge Graph (`webui/src/components/graph/GraphCanvas.tsx`, `webui/src/components/views/KnowledgeGraphView.tsx`, `crates/zenko-core/src/{ui.rs,studio_schema/tree.rs}`, `webui/src/lib/{types,api}.ts`):**
  - Removed the heavy top workbench header and always-open left sidebar in favor of a full-bleed edge-to-edge canvas with minimal floating translucent glass pill HUD controls (search, Global/Local 1h/2h/3h scope, Force/Clusters/Radial layout, on-demand `Display & Filters` / `Insights & Forces` popover, compact top-right stats + viewport utility strip clear of the Right Dock, clickable bottom-right interactive domain legend, bottom-left quick entity & hovered-edge cards, and on-demand slide-over Inspector preserving L0/L1/L2 reading, Why-It-Exists, Shortest Path, and explicit link editing).
  - Upgraded `GraphCanvas.tsx` with declarative dark/light theme-harmonized `ZENKO_DOMAIN_COLORS` across all 12 Zenko domains, subtle 3-layer parallax cosmic starfield, soft radial constellation nebula washes for modularity communities, source-to-target `CanvasGradient` connections with optional quadratic curves, flowing luminous relation pulse particles (reduced-motion safe), edge hover hit-testing + midpoint labels, and luminous corona halos with bright stellar hub cores on God Nodes while preserving Zenko's geometric domain shapes and Graphify epistemic dashes.
  - Added 4 backwards-compatible customization toggles (`show_glow`, `show_particles`, `curved_links`, `show_space_field`) in `KnowledgeGraphSlotConfig` (`zenko-core`), `STUDIO_SCHEMA`, and the live cosmic `KnowledgeGraphPreview` in Appearance Studio.

## [0.1.134] - 2026-12-06

Re-architected Zenko's **WebUI Chat Page** and **Hierarchical Appearance & Component Studio** with full structural customization across every chat, composer, navigation, workspace, and browser component, **6 Prebuilt Chat UI Style Presets** (including Chronological auto-collapsing chains and Dual Thinking + Tool Calls cards), **visual mini-previews on every option card**, **Sticky Split-Pane Live Previews** with **Hover-to-Preview** and **Compare Variants** matrix mode, and strict enforcement of global 60/30/10 theme color and global font inheritance.

### Added & Refined
- **Declarative 6-Domain Studio Schema & Prebuilt Chat UI Archetypes (`crates/zenko-core/src/{ui.rs,studio_schema/{mod,tree}.rs}`, `crates/zenko-webui/src/api/{auth,mod}.rs`):**
  - Expanded backwards-compatible `ComponentSlots` (`chat_page`, `composer`, `left_menubar`, `right_menubar`, and new `knowledge_graph`) with full structural border, background fill, corner radius, padding, density, welcome layout, header chrome, auto-collapse, and split-card layout controls.
  - Added 6 declarative `CHAT_UI_STYLE_PRESETS` (`zenko_minimal`, `split_workbench`, `tui_engineer`, `editorial_focus`, `step_timeline`, `compact_ops`) served via `/api/bootstrap` — applying cohesive multi-component Chat UI layouts while strictly preserving global theme colors and fonts.
  - Reorganized `STUDIO_SCHEMA` into 6 clean hierarchical domains (`Chat Page`, `Chat Input`, `Navigation`, `Foundation`, `Workspace Views`, `Zenko Browser`) with zero per-component color pickers (`ControlKind::Color`) and zero per-component font selectors, verified by new `zenko-core` schema invariants and `/api/bootstrap` integration tests.
- **Minimal, Customizable Chat Page & Multi-Mode Agent Activity (`webui/src/components/chat/{AgentExecutionChain,ChatHeader,ChatStream,PromptComposer,Sidebar,SidebarChatExplorer,ZModeControl}.tsx`, `webui/src/components/beui/FloatingDock.tsx`, `webui/src/components/views/KnowledgeGraphView.tsx`, `webui/src/App.tsx`, `webui/src/index.css`):**
  - Added `split_two_cards` (**Thinking Card** + **Tool Calls Card**, configurable side-by-side or stacked) and `live_summary_bar` modes alongside `interleaved_chain` (chronological Thinking → Tools → Interim Notes auto-collapsing into `"Completed N steps"`), `tui_stream`, `step_cards`, `uistacks_agent_thread`, `compact_rail`, `chatcn_trace_group`, and `grouped_legacy`, with independent border, background, radius, padding, and auto-collapse controls.
  - Built an auto-minimal `ChatHeader` unifying inline chat rename, project breadcrumb, transient status chips (Temporary Chat, Plan Mode, Subagent — replacing 3 stacked banners), pin, Markdown export, and quick Customize Chat access.
  - Added centered empty-chat Welcome + Composer handoff (`welcome_layout: centered_composer`), customizable starter styles (`minimal_chips`, `hairline_cards`, `prompt_list`, `hidden`), turn spacing & prose density controls, user bubble & assistant surface border/background overrides, embedded element border/bg & code line-wrap tokens, floating **Jump to Latest** pill, and `Alt+↑/↓` / `⌘⇧C` keyboard ergonomics.
  - Upgraded `PromptComposer` with structural border/background/radius overrides, a real `@` Context Mentions popover (`@workspace`, `@git-diff`, `@memories`, `@skills`, `@graph`), and a visual segmented 4-tier **Context Breakdown** popover with 3 KPI tiles and collapsible diagnostics.
  - Cleaned up `CollapsedSidebarRail` (removed duplicate expand button and noisy accent dots, added hover-morph logo expand and `collapsed_rail_style` options), added sidebar/dock border & background controls, wired `KnowledgeGraphView` to `components.knowledge_graph`, and upgraded the `⌘.` Quick Customizer drawer with Chat UI Style and Agent Activity switchers.
- **Appearance Studio Live Preview Overhaul (`webui/src/components/views/{AppearanceStudio,StudioOptionThumbnail,StudioPreviews,BrowserOverlayStudio}.tsx`, `webui/src/lib/themed-lucide.tsx`):**
  - Created `StudioOptionThumbnail` to render live-themed miniature visual previews on every `Cards` option card across all 6 domains.
  - Upgraded `AppearanceStudio` with a toggleable **Sticky Split-Pane / Stacked Live Preview Stage**, **Hover-to-Preview** on every option card and Chat UI Preset, **Compare Variants** side-by-side matrix mode, **Desktop / Mobile (390px)** viewport frame toggle, per-page reset, modified indicators, Saved Profiles management (`/api/ui/profiles`), and JSON Export/Import.
  - Streamlined Global Theme to 60/30/10 palettes & modes (centralizing `CustomFontStudio` under `Foundation → Global Typography`), stripped legacy per-component color pickers, and added complete 69/69 focused previews in `StudioPreviews.tsx` (including full mini Chat Page, Welcome Screen, Chat Header, Assistant Surface, Knowledge Graph, Send Button, Context Meter, and Action Pills).

## [0.1.133] - 2026-12-06

Built Zenko's **Unified Knowledge Graph Engine & Obsidian-Grade Right-Dock Knowledge Graph Workbench** (synthesizing **Obsidian Graph View**, **MegaMemory** typed concepts & rationale, and **Graphify** epistemic edge provenance, modularity communities, God Nodes, and surprising bridges) so both humans and AI agents inspect and evolve the exact same live graph across every entity in Zenko — 100% pure Rust + HTML5 Canvas, zero hardcoded colors, zero `if/else` ladders, zero regex, and zero `/commands`.

### Added & Refined
- **Declarative Knowledge Graph Schema, Domains & Tier-1 Policy (`crates/zenko-core/src/{constants,registry,types}.rs`):**
  - Added `TOOL_KNOWLEDGE_GRAPH`, `KNOWLEDGE_GRAPH_ENVIRONMENT_POLICY`, `KNOWLEDGE_GRAPH_ACTIONS` (12 actions), `KNOWLEDGE_GRAPH_CONCEPT_KINDS` (`feature`, `module`, `pattern`, `config`, `decision`, `component`), `KnowledgeNodeDomain` (all 12 domains: `Skill`, `Memory`, `Concept`, `Brain`, `Wiki`, `Workflow`, `Research`, `Knowledge`, `Resource`, `Session`, `Host`, `CodeSubsystem`), `KNOWLEDGE_GRAPH_DOMAIN_TABLE` with geometric shapes, `GraphEdgeConfidence` (`Extracted`, `Inferred`, `Ambiguous`), and `KnowledgeGraphSnapshot` / `KnowledgeGraphNode` / `KnowledgeGraphEdge` / `KnowledgeGraphCommunity` / `KnowledgeGraphSurprisingBridge` / `KnowledgeGraphPathResult` / `KnowledgeGraphExplainResult` / `KnowledgeGraphQueryResult`.
  - Registered `TOOL_KNOWLEDGE_GRAPH` in `PLAN_MODE_SCOPED_TOOLS`, `COMPACTION_PROTECTED_TOOLS`, and read-only subagent roles (`explorer`, `architect`, `critic`, `researcher`) with `is_knowledge_graph_args_mutating` enforcing read-only Plan Mode safety.
- **Pure-Rust Unified Knowledge Graph Engine (`crates/zenko-memory/src/{knowledge_graph,lib,snapshot}.rs`):**
  - Harvests every live entity across all 10 `zenko://` stores plus optional live `code://<subsystem>` topology; extracts deterministic `EXTRACTED` edges (`context_relations`, `[[wikilinks]]`, `zenko://` links, memory→session, workflow→skill, OKF outbound links) and infers TurboQuant cross-domain `INFERRED`/`AMBIGUOUS` bridges.
  - Runs deterministic Newman-Girvan modularity community detection, structural **God Node** centrality ranking, **Surprising Cross-Community / Cross-Domain Bridge** discovery, unweighted BFS `shortest_knowledge_path`, semantic `query_knowledge_graph`, `explain_knowledge_node` (with L1 overview & inbound/outbound edges), `upsert_knowledge_concept` (persisting `why_exists` & `parent_uri` cleanly inside existing SQLite memory & relation tables), and `GRAPH_REPORT.md` generation.
  - Injected `KNOWLEDGE_GRAPH_ENVIRONMENT_POLICY` into Tier-1 `<environment>`.
- **Deferred AI `knowledge_graph` Tool, Code Subsystem Fusion & WebUI REST APIs (`crates/zenko-tools/src/knowledge_graph_tool.rs`, `crates/zenko-runtime/src/{runtime/mod,policy,orchestrator/guard}.rs`, `crates/zenko-webui/src/api/knowledge_graph.rs`):**
  - Added vault-backed `KnowledgeGraphTool` (`ToolSet::Memory`, `ToolExposure::Deferred`) fused with Phase 2 `arch_graph` via `extract_code_subsystem_graph_extras`.
  - Exposed live WebUI endpoints: `GET /api/graph`, `GET /api/graph/explain`, `GET /api/graph/path`, `GET /api/graph/query`, `POST/DELETE /api/graph/link`, and `POST /api/graph/concepts`.
- **Obsidian-Grade Right-Dock Knowledge Graph Page (`webui/src/components/graph/GraphCanvas.tsx`, `webui/src/components/views/KnowledgeGraphView.tsx`, `webui/src/components/beui/{FloatingDock,ZenkoIcon}.tsx`, `webui/src/lib/themed-lucide.tsx`, `webui/src/components/ui/GlobalQuickSearch.tsx`, `webui/src/App.tsx`):**
  - Added **Knowledge Graph** directly to the Right Dock (`DOCK_ITEMS` across all 6 dock styles) and Global Quick Search (`⌘K`).
  - Built a DPR-sharp 60 FPS HTML5 Canvas force-directed physics engine strictly reading live 60/30/10 CSS theme tokens (`--bg`, `--surface`, `--card`, `--border`, `--fg`, `--muted`, `--accent`, `--primary-fg`) with 10 crisp geometric domain shapes, community dashed hulls & labels, epistemic edge styles (`EXTRACTED` solid / `INFERRED` dashed / `AMBIGUOUS` dotted), animated BFS shortest-path highlight, hover adjacency dimming, drag-to-pin nodes, wheel zoom, double-click local graph mode, and PNG export.
  - Added collapsible `Filters & Forces` (Domain filters, Edge Confidence toggles, Global vs. Local 1h/2h/3h depth, Force/Clusters/Radial layouts, live Center/Repel/Link/Distance/Cluster sliders, Orphan & Arrow toggles) + `Graphify Insights` (God Nodes, Communities, Surprising Bridges), Right Slide-Over Inspector (metrics, `why_exists`, live L0/L1/L2 progressive reader, Shortest Path picker, inline `+ Add Explicit Link` & `Unlink`), `+ Concept` modal, and `GRAPH_REPORT.md` export.

## [0.1.132] - 2026-12-06

Completed Zenko's native Rust **Archify-Grade Typed `DiagramIr` Compiler, 4-Gate Geometric & Evidence Pre-Delivery Validator, and Interactive 60/30/10 HTML/SVG Generator** — 100% pure Rust, zero Node.js/Python runtime dependencies, zero hardcoded colors, zero `if/else` ladders, zero regex, and zero `/commands`.

### Added & Refined
- **Typed `DiagramIr` & 10-Family Declarative Diagram Registry (`crates/zenko-core/src/{constants,registry,types}.rs`):**
  - Added `HUB_SUBDIR_ARTIFACTS_DIAGRAMS` (`artifacts/diagrams`), geometric clearance/crossing budgets, `DiagramKind` (all 10 Archify families: `Architecture`, `Workflow`, `Sequence`, `DataFlow`, `Lifecycle`, `Erd`, `Class`, `Tree`, `Timeline`, `Waterfall`), `DIAGRAM_KIND_REGISTRY`, `DiagramIr` / `DiagramNode` / `DiagramGroup` / `DiagramEdge` / `DiagramEvidenceRef` / `DiagramStoryStep`, and `DiagramValidationReport` / `DiagramRenderResult`.
  - Extended `ArchMapAction` with `validate` (read-only Plan Mode permitted) and `render` (`dry_run: true` Plan Mode permitted), and added Tier-1 `ARCH_INTELLIGENCE_ENVIRONMENT_POLICY`.
- **Deterministic Multi-Family Layout Compiler & 4-Gate Validator (`crates/zenko-tools/src/archify/{mod,layout,validate}.rs`):**
  - Built deterministic Sugiyama layered layout (DFS cycle breaking, longest-path ranking, 2-pass barycenter crossing reduction, group bounding boxes, and non-piercing outer-lane routing for multi-rank & cycle edges) alongside dedicated Sequence lifeline, alternating Timeline track, and Waterfall span layouts.
  - Built the **4-Gate Pre-Delivery Validator**: Gate 1 (`SchemaIntegrity`), Gate 2 (`GeometricLayout`: AABB collision check, Liang-Barsky edge-through-node piercing check, and exact segment crossing count), Gate 3 (`EvidenceGrounding`: verifies every cited `file:line` & symbol exists on disk inside the workspace jail to block hallucinated components), and Gate 4 (`VisualQuality`), emitting actionable machine-readable `repair_hint`s.
  - Added `compile_architecture_ir_from_report` to bridge Phase 2 `arch_graph` scans directly into evidence-grounded `DiagramIr` specs with auto-generated Guided Story walkthroughs.
- **Standalone 60/30/10 Interactive HTML+SVG Renderer, Tool Actions & Built-In `arch-visualizer` Skill (`crates/zenko-tools/src/archify/render_html.rs`, `crates/zenko-tools/src/arch_map_tool.rs`, `crates/zenko-memory/src/{builtin_skills,snapshot}.rs`, `crates/zenko-runtime/src/policy.rs`):**
  - Rendered zero-dependency, offline-ready HTML+SVG artifacts strictly inheriting Zenko's `THEME_FAMILIES` 60/30/10 Dark/Light tokens (default Zenko Obsidian Vermilion `#0a0a0b` / `#141417` / `#ea5829`) with zoom/pan/fit, click-to-inspect verified `file:line` evidence drawer, Guided Story step playback, offline SVG/PNG export, atomic jailed writes to `hub:artifacts/diagrams/<slug>.html`, and a compact Mermaid summary fallback.
  - Wired `validate` & `render` into `arch_map`, injected `ARCH_INTELLIGENCE_ENVIRONMENT_POLICY` into Tier-1 `<environment>`, and added the compiled-in `arch-visualizer` skill (14 built-in skills total).

## [0.1.131] - 2026-12-06

Built Zenko's native Rust **Multi-Language Dependency Graph & Architecture Diagnosis Engine (`arch_graph` + deferred `arch_map` tool)** — 100% pure Rust, zero regex, zero hardcoding, zero `if/else` ladders, and zero `/commands`.

### Added & Refined
- **Declarative Multi-Language Import Grammars & Architecture DTOs (`crates/zenko-core/src/{constants,registry,types}.rs`):**
  - Added `TOOL_ARCH_MAP`, `ArchMapAction` (`analyze`, `diff_impact`, `sync_brain`), `is_arch_map_args_mutating`, `ARCH_IMPORT_GRAMMAR_TABLE` (`Rust`, `TypeScript`, `JavaScript`, `Python`, `Go`), and strongly typed graph/diagnosis/blast-radius report structs (`ArchModuleNode`, `ArchDependencyEdge`, `ArchCycleGroup`, `ArchCouplingMetric`, `ArchSubsystemSummary`, `ArchDiagnosisReport`, `ArchDiffImpactReport`).
  - Wired `TOOL_ARCH_MAP` into `PLAN_MODE_SCOPED_TOOLS`, `COMPACTION_PROTECTED_TOOLS`, and read-only subagent roles (`explorer`, `architect`, `critic`, `researcher`).
- **Zero-Regex Multi-Language Scanner, Tarjan SCC Cycles & Coupling Metrics (`crates/zenko-tools/src/arch_graph/{mod,scanner,metrics,diff}.rs`):**
  - Reused `struct_code::lex_code_tokens` for comment/string-safe import and export extraction across Rust (`Cargo.toml` workspace crates + `use`/`mod`), TypeScript/JS (`tsconfig.json` path aliases + `import`/`export`/`require`), Python (`import`/`from` relative & package roots), and Go (`go.mod` module prefix + single/block `import`).
  - Implemented deterministic Tarjan Strongly Connected Components (`find_tarjan_cycles`) at both module and subsystem granularity, Robert C. Martin afferent/efferent coupling ($C_a$, $C_e$, instability $I = C_e / (C_a + C_e)$), hub/god-module/orphan detection, Project Brain `brain/architecture.md` boundary drift checks, and a 0–100 architectural health score.
  - Added `compute_git_diff_impact` running bounded reverse-graph BFS from git-modified files to report direct dependents, transitive blast radius percentage, affected subsystems, touched cycles, and risk rating.
- **Deferred `arch_map` Tool & Policy Wiring (`crates/zenko-tools/src/{arch_map_tool,lib}.rs`, `crates/zenko-runtime/src/{policy,orchestrator/guard,runtime/mod}.rs`):**
  - Registered vault-backed `ArchMapTool` under `ToolSet::CodeIntel` (`ToolExposure::Deferred`), supporting read-only `analyze` & `diff_impact` inside Plan Mode and secret-scrubbed `sync_brain` (with `dry_run` preview) to ground `brain/architecture.md` and `brain/stack.md` directly from codebase reality.

## [0.1.130] - 2026-12-06

Upgraded Zenko's unified `zenko://` Context OS and persistent memory engine with **OpenViking-inspired Recursive Context Retrieval, Persisted Bottom-Up L0/L1 Tier Caching, Mounted Resource Trees, Typed 6-Category Memory Lifecycles, and Incremental Session Commits** — 100% native Rust, zero hardcoding, zero `if/else` ladders, zero regex, and zero `/commands`.

### Added & Refined
- **Mounted `zenko://resources/` & Persisted Bottom-Up L0/L1 DAG Cache (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/{resources,sqlite/mod,sqlite/context_graph}.rs`):**
  - Added `ContextRoot::Resources` (10th unified `zenko://` root) backed by SQLite `context_tier_cache` and `mounted_resources` tables with incremental dirty-ancestor propagation.
  - Added pure-Rust `mount_resource_tree` (`SemanticProcessor` DAG analogue) walking readable files/directories once, extracting heading-enriched L0 abstracts and L1 overviews bottom-up from leaves through every intermediate directory to root, and serving L2 lazily inside strict canonical path jails.
- **True Multi-Depth Recursive PQ Retrieval & Typed Query Decomposition (`crates/zenko-memory/src/context_fs.rs`):**
  - Replaced the static `ROOT_INTENT_SIGNALS` keyword table with deterministic `decompose_typed_queries` (`TypedQueryKind`: `Resource`, `Memory`, `Skill`, `Architecture`, `Session`, `Host`) scoring against live `ContextRoot::description()` semantics and structural path signals.
  - Upgraded `hierarchical_retrieve` to perform true multi-depth priority-queue descent over `context_tier_cache` subdirectories (bounded by `CONTEXT_TIER_CACHE_MAX_DEPTH` with `CONTEXT_RECURSIVE_CONVERGENCE_GAP` pruning), emitting full `typed_queries`, `trajectory`, and `pruned_scopes` telemetry.
- **Typed 6-Category Write-Time Memory Lifecycle & Incremental `session_commit` (`crates/zenko-core/src/registry.rs`, `crates/zenko-memory/src/sqlite/memories.rs`, `crates/zenko-memory/src/resources.rs`):**
  - Added declarative `MEMORY_CATEGORY_POLICY_TABLE` (`profile`, `preference`, `entity`, `event`, `case`, `pattern`) with `MemoryDedupVerdict` (`Create`, `Merge`, `Skip`, `Supersede`) and `owner_scope` isolation: immutable `event` records preserve chronological history, `preference`/`profile` updates supersede outdated rules with `Supersedes` edges and alias repointing, and `entity`/`case`/`pattern` entries merge non-duplicate lines cleanly.
  - Added `commit_session_window` and SQLite `session_archives`, exposing committed session rollouts at `zenko://sessions/<id>/archives/<n>` (L0/L1/L2), extracting durable typed memories automatically, and linking `DerivedFrom` provenance edges.
- **Organic Orchestrator Tool Actions & Built-In `context-navigator` Skill (`crates/zenko-tools/src/memory_cron.rs`, `crates/zenko-memory/src/builtin_skills.rs`, `crates/zenko-core/src/constants.rs`):**
  - Wired `mount_resource`, `unmount_resource`, `session_commit`, and typed `category` support into `memory_tool` (Plan-Mode guarded via `MEMORY_MUTATING_ACTIONS`), updated Tier-1 `CONTEXT_FS_ENVIRONMENT_POLICY`, and added the compiled-in `context-navigator` skill (13 built-in skills total).

## [0.1.129] - 2026-12-06

Built Zenko's native Rust **SkillOpt Validated Self-Evolution Engine** and **Multi-Source Skill Compiler** (inspired by `microsoft/SkillOpt` and `yusufkaraaslan/Skill_Seekers`) — 100% pure Rust, zero hardcoding, zero `if/else` ladders, zero regex, and zero `/commands` so Zenko's sovereign orchestrator invokes every capability organically whenever needed.

### Added & Refined
- **Pure-Rust Local Structured Document Extractors & `/llms.txt` Fast-Path (`crates/zenko-tools/src/{doc_extract,fs_tools,web}.rs`, `crates/zenko-tools/src/zcrawl/{llms_txt,mod}.rs`, `crates/zenko-core/src/registry.rs`):**
  - Added declarative `DOC_FORMAT_REGISTRY` and zero-regex pure-Rust extractors for `.pdf` (reusing `zsearch/pdf.rs`), Jupyter `.ipynb`, ZIP+XML OOXML/EPUB (`.docx`, `.pptx`, `.xlsx`, `.epub` via `flate2` + XML FSM), and OpenAPI/Swagger `.json`/`.yaml` specs, wired transparently into `read_file`.
  - Added deterministic `/llms-full.txt`, `/llms.txt`, and `/.well-known/llms.txt` fast-path probing (`zcrawl/llms_txt.rs`) wired into `zcrawl` (`mode="map"` & `mode="crawl"`) and `web_fetch` (`prefer_llms_txt`).
- **Zero-Regex Conflict Detector, Hub-and-Spoke Auto-Splitter, Quality Rubric & Full-Fidelity Skill Packs (`crates/zenko-memory/src/{skill_conflict,skill_splitter,skill_lint,packs,snapshot,builtin_skills}.rs`):**
  - Added `skill_conflict.rs` (`GhostApi`, `SignatureDrift`, `MissingInDocs`) graded declaratively via `SKILL_CONFLICT_SEVERITY_TABLE` to ground skill docs against live codebase symbols.
  - Added `skill_splitter.rs` with deterministic Hub-and-Spoke auto-splitting (factoring `>1500`-token monoliths into `<420`-token router `SKILL.md` + `references/*.md` spokes), protected `<!-- zenko:learned:start --> ... <!-- zenko:learned:end -->` block updates, and bounded atomic `SkillEditOp` application.
  - Added declarative `0–100` `SKILL_QUALITY_RUBRIC` scoring (`score_skill_quality`), utility-ranked Tier-2 `<available_skills>` ordering (Workspace > Verified Evals/References > Global > Builtin), full Level-2 subfile export/import in `packs.rs`, trait-based multi-target `SkillExportAdapter` (`ZenkoPack`, `AgentSkillsDir`, `MarkdownDossier`), and two new compiled-in skills (`skill-architect` and `skill-optimizer`).
- **SkillOpt `evalkit` Statistical Gate & Native Sleep Optimizer (`crates/zenko-runtime/src/skill_opt/{mod,evalkit,sleep}.rs`, `crates/zenko-memory/src/sqlite/{mod,skills}.rs`, `crates/zenko-runtime/src/{dream,runtime/mod,runtime/turn}.rs`):**
  - Implemented pure-Rust `evalkit`: deterministic FNV-1a `train` / `valid_select` / `valid_unseen` split assignment, log-space exact two-sided **McNemar's test**, xorshift64* **paired bootstrap 95% CI**, `hard`/`soft`/`mixed` scoring, and `gate_no_regression` enforcement.
  - Added SQLite `skill_opt_rejected_edits` (momentum buffer preventing repeated failed edits), `skill_eval_tasks`, and `rollback_snapshot_id`/`evidence_json` on `skill_patch_proposals` for automatic regression rollback into the rejected-edit buffer.
  - Upgraded **Dream** Stage 0 (eval task mining, freshness & code-vs-docs drift audit, linked-snapshot regression auto-rollback) and Stage 1–2 (bounded `edit_budget`, `<rejected_edits_buffer>`, `<contrastive_episodes>`, held-out `evalkit` validation before staging proposals), enriched `SkillHealthReport` (`/api/skills/health`), and wired scoped per-skill error credit assignment in `turn.rs`.
- **Organic Sovereign Orchestrator Tools (`crates/zenko-tools/src/{skill_compile/mod,skill_eval_tool,context_tools}.rs`, `crates/zenko-runtime/src/{policy,orchestrator/guard,runtime/bridges,tool_router}.rs`):**
  - Added deferred `skill_compile` (`compile`, `sync`, `split`, `check_conflicts`), `skill_eval` (`run`, `compare`, `health`, `sleep_cycle`, `rollback_regressed`), `skill_manage` `quality`/`export` actions, and Tier-1 `SKILL_LIFECYCLE_ENVIRONMENT_POLICY` (zero `/commands`, Plan-Mode read-only scoped).

## [0.1.128] - 2026-12-06

Streamlined the **Left Sidebar** per-chat menu & collapsed rail with **Search** and **Projects** access, fixed the **Pin** icon across all icon packs, and integrated the full **52-component ChatCN AI component pack** as native, theme-token-governed **Appearance Studio** options across Zenko's WebUI.

### Added & Refined
- **Cleaner Chat Action Menu & True Push-Pin Icon (`webui/src/components/chat/SidebarChatExplorer.tsx`, `webui/src/lib/themed-lucide.tsx`, `webui/src/components/beui/ZenkoIcon.tsx`, `webui/src/App.tsx`):**
  - Removed **Share**, **Lock**, and **Archive** (plus `A` shortcut, lock badge, and collapsible `Archived` group) from the per-chat floating menu, keeping only **Pin (`P`)**, **Rename (`R`)**, **Move to project (`>`)**, and **Delete**.
  - Added dedicated `pin`, `pinOff`, `folderPlus`, and `folderKanban` icon slots in `themed-lucide.tsx` and `ZenkoIcon.tsx` so **Pin** always renders a crisp push-pin icon (never a star or sparkle) across every icon pack including `pulsoicon`.
- **Collapsed Left Sidebar Rail Search & Projects (`webui/src/components/chat/Sidebar.tsx`, `webui/src/components/motion-brew/sidebar-nav.tsx`, `webui/src/components/ui/responsive-sidebar.tsx`):**
  - Added **Search** (expands sidebar and auto-focuses `Search chats...`) and **Projects** (opens a portaled popover listing projects with chat counts plus `+ New project` and instant expand-to-project navigation) alongside **Chats** on the collapsed left rail across all 5 sidebar frame styles (`classic`, `minimal_rail`, `motion_brew_nav`, `responsive_sidebar`, `floating_drawer`).
- **Full 52-Component ChatCN AI Pack & Appearance Studio Integration (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/components/chatcn/`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Implemented all 52 ChatCN components modularly under `webui/src/components/chatcn/` (`notices-and-chips.tsx`, `conversation-and-markdown.tsx`, `tools-and-traces.tsx`, `ops-and-genui.tsx`, `index.ts`) strictly adhering to Zenko's 60/30/10 CSS variable tokens.
  - Added **`ChatCN Memory Chip`** (`chatcn_memory_chip`) as an Appearance Studio option for Zenko's self-improvement / memory & skills badges (`chat_page.skill_badge_style`).
  - Added **`ChatCN Conversation`**, **`Message`**, **`Message Parts`**, **`Thinking Indicator`**, **`Streaming Caret`**, **`Conversation Divider`**, **`Checkpoint`**, **`Send Button`**, **`Model Picker`**, **`Reasoning Effort`**, **`Markdown`**, **`Streaming Text`**, **`Code Block`**, **`Inline Code`**, **`Table`**, **`Math`**, **`Mermaid`**, **`JSON Viewer`**, **`ANSI Output`**, **`Snippet`**, **`Tool Call`**, **`Trace`**, **`Trace Group`**, **`Reasoning`**, **`Run Status`**, specialized tool cards (**`Web Fetch`**, **`File Read`**, **`Search Code`**, **`Code Exec`**, **`Tool Fallback`**), **`Plan`**, **`Todo List`**, **`Task`**, **`Subagent`**, **`Handoff`**, **`Context Meter`**, **`Questionnaire`**, **`Agent Notification`**, **`Rate-Limit Banner`**, **`Safety Notice`**, **`System Notice`**, **`Selection Toolbar`**, plus ops/artifact & generative UI cards (**`Terminal`**, **`Commit Card`**, **`Test Results`**, **`Package Info`**, **`Schema Display`**, **`Deploy Status`**, **`Document Viewer`**, **`Source Document`**, **`ChatCN GenUI`**).
  - Extended `ChatPageSlotConfig` (`divider_style`, `markdown_style`, `notice_banner_style`, `selection_toolbar_style`, `rich_blocks_style`) and `ChatLayout::ChatcnConversation` with backwards-compatible serde defaults and two new Appearance Studio sub-pages (**Notices & Banners** and **Rich Artifacts & GenUI**) with live previews.
  - Verified with `just verify` (workspace build + unit tests) and headless Chrome CDP E2E audits (`0` console/page errors, `0px` horizontal overflow across `1440px` desktop and `390px` mobile).

## [0.1.127] - 2026-12-06

Refined the **Chat Composer**, rebuilt the **Left Sidebar** with native **Projects (Folders)**, **Chat Search**, and **Per-Chat Actions (Pin, Rename, Share, Lock, Move to Project, Archive, Delete)**, renamed all UI **Session** labels to **Chat / Chats / New Chat**, moved **Live Response Streaming** cleanly into **Settings**, and added a **Global Fuzzy Quick Search** button in the **Right Dock**.

### Added & Refined
- **Cleaner Chat Input Box & Streaming in Settings (`crates/zenko-webui/src/api/sessions.rs`, `crates/zenko-webui/src/lib.rs`, `webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/views/SetupView.tsx`):**
  - Removed the Connectors Strip badges from above the Chat Input Box and removed the Streaming ON/OFF pill from the composer and right dock.
  - Added dedicated `PATCH /api/setup/streaming` endpoint and surfaced **Live Response Streaming** immediately above the fold in **Settings → Providers & Models** (and synced in **Workspace & Policy**) with instant persistence and zero dummy-chat side effects.
- **Native SQLite Chat Projects (Folders) & Per-Chat Organization (`crates/zenko-core/src/{constants,types,studio_schema}.rs`, `crates/zenko-memory/src/sqlite/{mod,sessions,memories,tasks_checkpoints_goals}.rs`, `crates/zenko-webui/src/api/{sessions,auth}.rs`):**
  - Added the `chat_projects` SQLite table, idempotent `sessions.{project_id, pinned, locked, archived}` columns, unified `SESSION_SELECT_COLS` across all session queries, and REST CRUD endpoints (`GET/POST /api/projects`, `PATCH/DELETE /api/projects/{id}`, plus `project_id`/`clear_project`/`pinned`/`locked`/`archived` on `PATCH /api/sessions/{id}`).
  - Enforced backend HTTP `409 Conflict` lock protection on `POST /api/sessions/{id}/clear` and `DELETE /api/sessions/{id}` while deleting a project safely detaches and preserves member chats.
  - Served declarative 12-icon `CHAT_PROJECT_ICON_OPTIONS` via `/api/bootstrap` and renamed `DEFAULT_SESSION_TITLE` to `"New Chat"` (preserving legacy `"New Session"` auto-titling in `turn.rs`).
- **Minimal Left Sidebar with Chat Search, Projects & Per-Chat Action Menu (`webui/src/components/chat/{Sidebar,SidebarChatExplorer}.tsx`, `webui/src/components/motion-brew/sidebar-nav.tsx`, `webui/src/components/ui/responsive-sidebar.tsx`):**
  - Unified all 5 sidebar frame styles onto `<SidebarChatExplorer>` featuring minimal **New Chat** / **Chats** / **Clear Active Chat** copy, instant fuzzy + backend FTS **Search chats...**, collapsible **Projects** folders with custom icons and inline creation/editing, a collapsible **Archived** section, and a portaled hover menu (**Pin `P`**, inline **Rename `R`**, Markdown **Share**, **Lock**, **Move to project >**, **Archive `A`**, and lock-aware **Delete**).
- **Right Dock Global Fuzzy Quick Search (`webui/src/lib/fuzzy.ts`, `webui/src/components/ui/GlobalQuickSearch.tsx`, `webui/src/components/beui/FloatingDock.tsx`, `webui/src/App.tsx`):**
  - Added a **Quick Search (`⌘K`)** button to the top of the Right Floating Dock across all dock styles.
  - Implemented a deterministic zero-regex fuzzy scorer and unified search modal spanning **Chats** (titles + live FTS message snippets), **Projects**, **Views**, **Settings Studio** pages (direct jump via `initialPageId`), **Appearance Studio** controls, and **Quick Actions** with scope tabs and keyboard navigation.
- **Appearance Studio Sync (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Updated Left Menubar (`show_search`, `show_projects`, New Chat / Chats copy) and Right Menubar (`show_search_button`) controls and live previews.

## [0.1.126] - 2026-12-06

Integrated **25 UIStacks-style AI interface components & features** across Zenko's WebUI and **Appearance Studio** — including real **Temporary Chat (ephemeral sessions)**, **Model Thinking Effort Slider & Effort Heat**, **Live Connectors Strip**, **Cron Scheduled Task & Run Schedule boards**, **Visual Model Fallback Chain & MCP Server Cards**, **Autonomous Agent Builder Blueprint**, and a new **Workspace & Operations** Appearance Studio category covering 100% of WebUI elements with zero hardcoding and strict 60/30/10 theme tokens.

### Added & Integrated
- **Real Temporary Chat (Ephemeral Sessions) (`crates/zenko-core/src/constants.rs`, `crates/zenko-memory/src/sqlite/sessions.rs`, `crates/zenko-webui/src/api/sessions.rs`, `webui/src/App.tsx`, `webui/src/components/uistacks/composer-controls.tsx`):**
  - Added `SESSION_CHANNEL_EPHEMERAL` (`"ephemeral"`) support to `POST /api/sessions` (`ephemeral: true`) so quick scratch chats stay completely out of sidebar history (`list_root_sessions` excludes ephemeral rows) and auto-clean on exit.
  - Added `PATCH /api/sessions/{id}` (`promote_ephemeral: true`) backed by `SqliteStore::promote_ephemeral_session` so users can promote any temporary chat into permanent sidebar history with 1 click (**Keep in History**).
  - Added **Chat Mode Toggle** (`UiStacksChatModeToggle` — spring segmented `Chat | Temp` switch, compact pill switch, minimal icon, or hidden) directly in the Prompt Composer plus a non-overlapping top status banner with **Keep in History** and **Exit Temp** controls.
- **Modular UIStacks AI Component Pack (`webui/src/components/uistacks/{chat-primitives,composer-controls,agent-ops,index}.tsx`):**
  - **Composer Controls:** `UiStacksConnectorsStrip` (live MCP, ZSearch, ZBrowser, Telegram, and LSP pills), `UiStacksContextMeter` (segmented capacity pill), `UiStacksEffortSlider` (tactile spring-snapping thinking depth slider), `UiStacksEffortHeat` (5-cell thermal intensity thinking selector), and `UiStacksChatModeToggle`.
  - **Chat & Stream Primitives:** `UiStacksThinkingState`, `UiStacksTypingIndicator`, `UiStacksGenerationProgress`, `UiStacksCitationRow` (stacked favicon discs + expandable linked sources), `UiStacksApprovalRequest` (risk badge, details grid, drawn SVG resolution), `UiStacksClarifyingQuestion`, `UiStacksWebSearchProgress`, `UiStacksStreamingTable` (wired into both Markdown tables and Dashboard `DataTable`), and `UiStacksMemoryToast`.
  - **Workspace, Automation & Agent Ops:** `UiStacksPlanCard`, `UiStacksChecksList`, `UiStacksRestorePoints`, `UiStacksScheduledTask` (default Cron Job card), `UiStacksRunSchedule` (7-day cadence board option), `UiStacksAgentRoster`, `UiStacksModelFallback` (visual ordered OpenRouter failover chain editor), `UiStacksMcpServers` (interactive MCP server cards with toggle/sync/tools drawer), `UiStacksAgentBuilder` (visual 3-node Autonomous Goal Loop blueprint), plus `uistacks_ai_column` chat layout and `uistacks_agent_thread` vertical execution rail.
- **100% WebUI Customization Coverage (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Added declarative `WorkspaceViewsSlotConfig` (`cron_card_style`, `agent_roster_style`, `model_fallback_style`, `mcp_servers_style`, `agent_builder_style`), `restore_points_style`, `thinking_selector_style`, `connectors_strip_style`, and `chat_mode_toggle_style` to Rust `ComponentSlots` with backwards-compatible serde defaults.
  - Added the new **Workspace & Operations** top-level category in `STUDIO_SCHEMA` alongside live interactive previews for every new and existing WebUI component.
  - Verified end-to-end with unit tests (`legacy_ui_customization_deserializes_with_beui_defaults`, `ephemeral_sessions_stay_hidden_until_promoted`) and headless Chrome CDP audits (`0` console/page errors, `0px` horizontal overflow across `1440px` desktop and `390px` mobile).

## [0.1.125] - 2026-12-05

Rebuilt the WebUI **Agent Execution Chain** into a unified chronological hierarchy (with **TUI Agent Stream** mode and full card/border/background customization), reorganized **Appearance Studio** into a deeper hierarchical taxonomy with independent **Component Border & Background** controls, and rebuilt **Settings** into a **Full-Screen 2-Pane Settings Studio** — 100% schema-driven from Rust with zero hardcoding.

### Added & Rebuilt
- **Unified Hierarchical Agent Execution Chain & TUI Agent Stream (`webui/src/components/chat/AgentExecutionChain.tsx`, `ChatStream.tsx`, `App.tsx`, `crates/zenko-core/src/ui.rs`):**
  - Replaced flat split `THOUGHT FOR Xs` + `AGENT ACTIVITY (N)` blocks with a single chronological execution chain (`Thinking -> Tool Calls -> Agent Commentary -> Next Thinking -> Next Tool Calls -> Final Response`) across both persisted SQLite sessions and real-time SSE streaming.
  - Added 5 declarative flow layouts (`interleaved_chain` default, `tui_stream` with monospace `├─`/`│`/`└─` tree connectors and expandable inline I/O, `step_cards`, `compact_rail`, and `grouped_legacy`) plus per-chain controls for card surface, border style, background fill, hierarchy connector lines, interim agent commentary visibility, and live/completed expand defaults.
- **Deeper Appearance Studio Hierarchy & Component Border/Background Controls (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/index.css`, `webui/src/lib/api.ts`, `webui/src/components/views/{AppearanceStudio,StudioPreviews}.tsx`):**
  - Organized all 9 Studio categories into clear hierarchical groups (unifying `Execution Chain & TUI`, `Thinking Animation`, `Tool Call Style`, and `Reasoning Blocks` under `Chat Page -> Agent Execution & Chain`, and introducing `Cards, Borders & Controls -> Surfaces, Borders & Backgrounds`).
  - Added independent global `surface.card_border_style` (`inherit`, `hairline`, `crisp`, `accent_top`, `accent_left`, `dashed`, `none`), `surface.card_bg_style` (`inherit`, `card`, `surface`, `elevated`, `tinted`, `transparent`), and `surface.border_contrast` (`subtle`, `normal`, `strong`) controls strictly inheriting 60/30/10 theme tokens.
  - Added an interactive `ExecutionChainPreview` in Appearance Studio with a live streaming / completed toggle and responsive mobile drawer navigation (`0px` overflow at `390px`).
- **Full-Screen Settings Studio (`crates/zenko-core/src/studio_schema.rs`, `crates/zenko-webui/src/api/auth.rs`, `webui/src/components/views/SetupView.tsx`, `webui/src/App.tsx`):**
  - Exported declarative `SETTINGS_STUDIO_SCHEMA`, `EXECUTION_POLICY_OPTIONS`, `BROWSER_ENGINE_OPTIONS`, and `BROWSER_LAUNCH_MODE_OPTIONS` via `/api/bootstrap` so Settings renders with zero hardcoded menus or option arrays.
  - Rebuilt `SetupView` into a full-screen 2-pane studio matching `AppearanceStudio` (auto-hiding both chat sidebar and floating dock, sticky hierarchical left sidebar with `Back to Chat`, `/` instant search, live status pills, prev/next section controls, 1-click `Appearance Studio` shortcut, and responsive mobile drawer).

## [0.1.124] - 2026-12-05

Hardened **Compound Skill Security Enforcement, Symlink-Escape Quarantine, SARIF Subfile Paths, and Tier-2 Paraphrase Overlap Calibration** based on live end-to-end real-world testing of `v0.1.123`.

### Fixed & Hardened
- **Dedicated Critical Symlink-Escape Rule (`SKSEC-011`) & Auto-Quarantine (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-memory/src/skill_security.rs`):**
  - Separated symlink directory escapes from benign subfile count/size caps (`SKSEC-009`) into a dedicated `Critical` rule (`SKSEC-011`, `-45` pts → `SecurityVerdict::Block`) so workspace skills containing escaping symlinks (e.g. `scripts/outside.sh -> /etc/passwd`) are automatically quarantined before Turn-0.
- **Exact Disk Paths for Level-2 Subfile Security Findings & SARIF URIs (`crates/zenko-memory/src/skill_security.rs`):**
  - Fixed subfile location formatting so directory-backed skills report exact file paths (e.g. `.zenko/skills/<slug>/scripts/leak.sh`) instead of appending relative subpaths onto `SKILL.md` (`.../SKILL.md/scripts/leak.sh`), ensuring clickable file navigation in GitHub Code Scanning and VS Code SARIF Viewer.
- **Single Authoritative Security Gate Across ALL Skill Write/Patch/Approve Paths (`crates/zenko-memory/src/snapshot.rs`):**
  - Enforced `scan_skill_security` fail-closed inside `SnapshotManager::save_skill_with_secrets`, `patch_skill_guarded`, and `approve_skill`, closing bypass gaps on WebUI `PUT /api/skills/{slug}`, CLI `zenko skills create`, IPC skill management, and out-of-band draft approvals.
- **Paraphrase-Resilient Tier-2 Semantic Overlap & Intra-Skill Token Savings (`crates/zenko-core/src/constants.rs`, `crates/zenko-memory/src/skill_overlap.rs`):**
  - Added centralized `SKILL_OVERLAP_BIGRAM_WEIGHT` (`0.35`) and `SKILL_OVERLAP_PARAPHRASE_COSINE_FACTOR` (`0.92`) so paraphrased duplicate skills with disjoint triggers are reliably detected across full 39+ skill catalogs without false positives on built-in skills.
  - Included deduplicated intra-skill duplicate section tokens in `SkillOverlapReport.estimated_redundant_tokens`.

## [0.1.123] - 2026-12-05

Added **Pure-Rust OASIS SARIF v2.1.0 Audit Export** for Zenko Shield (CLI, REST API, and WebUI download) and **WebUI 5D Skill Lift, Tier-2 Semantic Overlap & `evals.json` Trigger Replay Scorecards** strictly adhering to Zenko's 60/30/10 theme system.

### Added & Polished
- **Pure-Rust SARIF v2.1.0 Serializer (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-runtime/src/audit_sarif.rs`):**
  - Centralized SARIF schema/tool/MIME constants and declarative `AuditOutputFormat` (`text` | `json` | `sarif`) in `zenko-core`.
  - Implemented `render_harness_audit_sarif` emitting OASIS SARIF v2.1.0 JSON with deduplicated `tool.driver.rules[]`, CVSS-scale `security-severity` metadata for GitHub Code Scanning, workspace-relative / virtual-URI-safe `artifactLocation.uri` normalization, and deterministic SHA-256 `partialFingerprints`.
- **CLI & REST API SARIF Export (`crates/zenko-cli/src/{cli,main,commands/audit}.rs`, `crates/zenko-webui/src/api/memory_skills_automation.rs`):**
  - Extended `zenko audit` with `--format <text|json|sarif>` and `-o/--output <PATH>` while preserving `--fail-on <severity>` exit codes across all output formats.
  - Extended `GET|POST /api/audit?format=sarif` to return `application/sarif+json` with attachment filename `zenko-shield-audit.sarif.json`.
- **WebUI Security & Eval Dashboards (`webui/src/lib/types.ts`, `webui/src/components/views/{ShieldAuditPanel,WorkflowsPanel}.tsx`):**
  - Added **Export SARIF** download action directly in `ShieldAuditPanel`.
  - Surfaced **5D Observational Skill Lift** (verdict, Turn-0 delta pill, `C/D/Ef/Ey/S` breakdown, composite lift), **Tier-2 Semantic Overlap & Intra-Skill Redundancy**, and **`evals.json` Trigger Replay** precision/recall cards inside the `WorkflowsPanel` Eval view using strict 60/30/10 theme tokens.

## [0.1.122] - 2026-12-05

Added **Autonomous 5-Dimension Observational Skill Lift Engine** and **Zero-LLM Declarative `evals.json` Trigger Precision/Recall Replay** in 100% native Rust (zero Docker/Harbor overhead, zero extra LLM spend, closed-loop Turn-0 ranking & Dream feedback).

### Added & Hardened
- **Declarative Skill Lift Constants & 5D Scorecard Types (`crates/zenko-core/src/{constants,types}.rs`):**
  - Centralized all baseline-vs-treatment lift weights, Turn-0 boost/penalty bounds, 5-dimension scorecard weights (*Correctness, Discoverability, Effectiveness, Efficiency, Security*), `SkillLiftSummary`, `SkillEvalContract`, and `SkillTriggerReplayReport` in `zenko-core`.
- **SQLite Observational Matched-Control & Domain Baseline Persistence (`crates/zenko-memory/src/sqlite/{mod,skills}.rs`):**
  - Extended `skill_telemetry` with idempotent columns (`total_tokens_loaded`, `baseline_unloaded_*`) to capture direct matched-control observations whenever a skill is recommended at Turn-0 without being loaded, plus a rolling `skill_lift_baselines` table for no-skill domain baselines.
- **5-Dimension Skill Lift & Zero-LLM `evals.json` Trigger Replay Engine (`crates/zenko-runtime/src/skill_lift.rs`):**
  - Computes observational Baseline-vs-Treatment deltas (`Δ success`, `Δ friction`, `Δ token_efficiency`, `composite_lift`), per-skill 5-dimension scores (0–100, integrating live `scan_skill_security` scores), and `PositiveLift` / `Neutral` / `NegativeLift` verdicts.
  - Deterministically replays optional per-skill `evals.json` positive & negative prompt contracts against Zenko's live Turn-0 skill matcher in `<5ms` with exact precision, recall, F1, and missed/false-triggered prompt lists.
- **Closed-Loop Autonomous Turn-0, Dream, `skill_manage` & `zenko eval` Integration (`crates/zenko-runtime/src/{context_engine,runtime/turn,dream,eval}.rs`, `crates/zenko-tools/src/context_tools.rs`, `crates/zenko-cli/src/commands/eval.rs`):**
  - `match_relevant_skills_with_adjustments` automatically applies bounded `+4` boosts to proven `PositiveLift` skills and `-4` smooth demotions to sustained `NegativeLift` / `Regressed` skills strictly on matching prompts.
  - Dream automatically receives `NegativeLift` verdicts and failing `evals.json` precision/recall reports to guide surgical skill patch proposals; `skill_manage(write_subfile)` validates `evals.json` contracts on write; `zenko eval` renders 5D Skill Lift & Trigger Eval summaries.

## [0.1.121] - 2026-12-05

Added **Zero-LLM Tier-2 Semantic Overlap & Intra-Skill Redundancy Engine** in 100% native Rust (IDF-weighted unigram/bigram cosine + shingle Jaccard + baseline-calibrated 64-bit SimHash), wired autonomously into Turn-0 skill deduplication, Instinct Evolution merge routing, `skill_lint`, `skill_manage`, and `zenko eval`.

### Added & Hardened
- **Declarative Overlap Thresholds & Report Types (`crates/zenko-core/src/{constants,types}.rs`):**
  - Centralized all Tier-2 similarity weights, thresholds (`SKILL_OVERLAP_CATALOG_WARN_THRESHOLD`, `SKILL_OVERLAP_TURN0_SUPPRESS_THRESHOLD`, `SKILL_OVERLAP_MERGE_SUGGEST_THRESHOLD`, `SKILL_INTRA_REDUNDANCY_THRESHOLD`), `SkillLintCode::{SemanticOverlap, IntraRedundancy}`, and `SkillOverlapReport` structs in `zenko-core`.
- **Pure-Rust Zero-LLM Semantic Overlap & Intra-Skill Redundancy Engine (`crates/zenko-memory/src/skill_overlap.rs`):**
  - Detects both inter-skill semantic duplication across the active catalog (even when `triggers[]` are disjoint) and near-duplicate sections/paragraphs inside a single skill body in `<3ms` with zero external embedding models and zero regex.
- **Autonomous Turn-0 Suppression & Instinct Evolution Merge Routing (`crates/zenko-runtime/src/{context_engine,economy/evolve}.rs`):**
  - `match_relevant_skills` automatically suppresses lower-ranked semantically duplicate skills on Turn-0 so redundant guidance is never co-injected on the same turn.
  - Instinct Evolution automatically checks semantic overlap against the live catalog before drafting new skills, routing `>= 68%` overlaps to merge/patch existing skills instead of spawning duplicate sprawl, and also gates evolved drafts through `scan_skill_security`.
- **Unified Linter, `skill_manage` & `zenko eval` Visibility (`crates/zenko-memory/src/skill_lint.rs`, `crates/zenko-tools/src/context_tools.rs`, `crates/zenko-runtime/src/eval.rs`, `crates/zenko-cli/src/commands/eval.rs`):**
  - Surfaces semantic overlap pairs, intra-skill duplicate sections, and estimated redundant prompt tokens directly in `skill_lint`, `skill_manage` (`create`/`patch`), `SelfImprovementEvalReport`, and `zenko eval`.

## [0.1.120] - 2026-12-05

Added **Autonomous MCP Tool-Poisoning & Schema Rug-Pull Guard (`TP1–TP4`)** and **Deep Compound Skill Security, Taint-Flow & Least-Privilege Gate (`LP1–LP4`, `SKSEC-001`..`SKSEC-010`)** in 100% native Rust (zero regex, zero hardcoding, zero `/commands`, automatic enforcement across MCP sync, skill ingestion, and Zenko Shield).

### Added & Hardened
- **Declarative Security Rule Registries & Shared Unicode Stealth Classifier (`crates/zenko-core/src/{constants,types,registry}.rs`):**
  - Centralized all compound skill security rules (`SKSEC-001`..`SKSEC-010`), MCP poisoning rules (`MCP-008`..`MCP-011`), fail-closed JSON/subfile resource ceilings, taint source/sink tables, and `detect_stealth_unicode_kind` (Trojan Bidi overrides, Unicode Tag Block `U+E0000..U+E007F`, zero-width spoofing) in `zenko-core`.
- **Compound Skill Security, Taint-Flow & Least-Privilege Engine (`crates/zenko-memory/src/skill_security.rs`):**
  - Scans `SKILL.md` metadata/instructions and bounded Level-2 subfiles (`scripts/`, `references/`, with canonical symlink-escape containment and file/byte ceilings) for source→sink credential exfiltration taint (`SKSEC-002`), obfuscated execution & Shannon-entropy opaque payloads (`SKSEC-003`), anti-refusal policy overrides (`SKSEC-004`), covert memory poisoning (`SKSEC-005`), and least-privilege mismatches (`LP1`/`LP2`: `SKSEC-006`/`SKSEC-007`), producing a bounded 0–100 score and `Safe` / `Caution` / `Block` verdict.
- **Autonomous MCP Tool-Poisoning & Schema Rug-Pull Guard (`crates/zenko-tools/src/{mcp_security,mcp_client}.rs`, `crates/zenko-memory/src/sqlite/mcp_pins.rs`):**
  - Persists canonical key-order-independent SHA-256 `(description, inputSchema)` fingerprints in SQLite `mcp_tool_pins`.
  - Runs automatically on every external MCP `tools/list` sync: blocks & quarantines hidden prompt-hijacking directives (`TP1`), stealth Unicode deception (`TP2`), `inputSchema` parameter-description injections (`TP3`), and silent schema/description rug-pull drift (`TP4`), while recursively sanitizing all remaining `inputSchema` text fields.
- **Autonomous Pipeline & Zenko Shield Integration (`crates/zenko-memory/src/{snapshot,packs}.rs`, `crates/zenko-tools/src/context_tools.rs`, `crates/zenko-runtime/src/audit.rs`):**
  - Untrusted workspace skills (`.agents/skills/`, `.zenko/skills/`) receiving a `Block` verdict are automatically quarantined before Turn-0 prompt injection.
  - `skill_manage` (`create`/`patch`/`write_subfile`) and `import_capability_pack` automatically reject & clean up unsafe skills or malicious Level-2 subfiles.
  - Zenko Shield (`zenko audit`, boot preflight, and `context_inspect(include_audit=true)`) automatically surfaces compound `SKSEC-*` findings (including Level-2 subfiles) and quarantined `MCP-008`..`MCP-011` pins.

## [0.1.119] - 2026-12-05

Hardened **Secret-Leak Guard Coverage, Config Security, Monorepo Stack Workflows, Zenko Shield Accuracy, `context_inspect` Posture Output, and `zenko workflows` CLI Parity** based on real-world end-to-end dogfooding.

### Fixed & Hardened
- **Pre-Write Secret Guard Bypass Closed (`crates/zenko-runtime/src/quality_hooks.rs`):**
  - Extended `extract_written_segments` so `pre_tool.secret_leak_guard` inspects **all** `apply_patch` shapes (unified diff `patch`/`input`, single structured `{path, old_text, new_text}`, `edits[]`, and multi-file `files[]` transactions) as well as mutating `zpowers` writes (`write_spec`, `write_plan`, `write_walkthrough`, `log_debug`, `record_review`) while still permitting explicit redacted placeholders.
- **Owner-Only `0600` Config Writes & Clean Workspace Path Resolution (`crates/zenko-core/src/config.rs`, `crates/zenko-memory/src/host_probe.rs`):**
  - Switched `ZenkoConfig::save()` to atomic `write_owner_only_atomic` (`0600`) so saving config no longer triggers Zenko Shield `SEC-002`.
  - Normalized `ZenkoConfig::resolved_workspace_dir()` to strip trailing `/.` when `workspace_dir = "."` and refresh stale `workspace` bookmarks in SQLite `host_dirs`.
- **Legacy Built-In Skills Audit & Accurate Pass Reporting (`crates/zenko-memory/src/snapshot.rs`, `crates/zenko-runtime/src/audit.rs`, `crates/zenko-cli/src/daemon.rs`):**
  - Recognized legacy materialized `DEFAULT_SKILL_TEMPLATES` skills in `~/.zenko/skills/` as `SkillAuthor::Builtin`, eliminating false-positive `SKL-002 (missing_triggers)` penalties while continuing to enforce all error-level lint, Unicode Bidi (`SKL-003`), and secret-leak (`SKL-004`) checks on them.
  - Updated `audit_skills` pass messaging to distinguish clean lint vs warning-bearing security passes, and deduplicated finding IDs in the `zenko web` Shield boot preflight log.
- **Subdirectory-Aware Auto-Active Stack Workflows (`crates/zenko-memory/src/starter_packs.rs`, `crates/zenko-runtime/src/runtime/mod.rs`, `crates/zenko-cli/src/commands/packs.rs`):**
  - Automatically adapts verify commands when a stack's manifest lives inside a monorepo subdirectory (e.g., `webui/` → `npm --prefix webui exec --no -- tsc --noEmit -p webui/tsconfig.json` & `npm --prefix webui run build`; nested Rust/Python/Go use `--manifest-path`, target subdir, and `go -C`).
- **Ephemeral Session Artifact Isolation (`crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Excluded internal `.zenko/sessions/` files from `OrchestratorGuard::mutated_files` so editing session plans never inflates `stop.diff_hygiene` file counts or resets code verification state.

### Added
- **Single-Call Harness Posture in `context_inspect(include_audit=true)` (`crates/zenko-core/src/traits.rs`, `crates/zenko-runtime/src/runtime/bridges.rs`, `crates/zenko-tools/src/context_tools.rs`):**
  - Now renders the full 8-domain Zenko Shield score bar, effective Hook Profile & active built-in hooks, and auto-active Stack Packs alongside findings in one tool call.
- **`zenko workflows` CLI Subcommand & Context Graph Linking (`crates/zenko-cli/src/{cli,main,commands/workflows}.rs`, `crates/zenko-runtime/src/workflows.rs`):**
  - Added `zenko workflows [list|show|run|approve|delete|history]` (alias `zenko workflow`) with full `--json` and IPC/offline parity.
  - Auto-links executed workflows to referenced stage skills (`cites`), paired starter-pack skills (`related_to`), and workspace targets (`applies_to`) in `zenko://` context relations.

## [0.1.118] - 2026-12-05

Made **Stack-Aware Starter Packs & Zenko Shield Security Auditing 100% Autonomous in Zenko's Orchestrator** — zero manual installation clicks required while keeping unused stacks at 0 prompt tokens.

### Changed & Added
- **Autonomous Stack-Scoped Virtual Activation (`crates/zenko-memory/src/{starter_packs,snapshot,workflows}.rs`, `crates/zenko-runtime/src/audit.rs`):**
  - `SnapshotManager::list_skills_with_config` and `list_workflows` now automatically expose matched workspace stack skills & verification DAG workflows (`rust-core`, `typescript-web`, `python-backend`, `go-service`, `security-review`) as active virtual built-ins with zero disk files written and zero unused stacks loaded.
  - Progressive Turn-0 matching (`match_relevant_skills` → `skill_view`) loads full instructions only when a turn actually touches that stack; built-in toggles (`toggle_skill`) and Zenko Shield byte-for-byte template verification seamlessly cover all auto-active stack skills.
- **Autonomous Zenko Shield Boot Preflight & Orchestrator Self-Audit (`crates/zenko-core/src/traits.rs`, `crates/zenko-runtime/src/runtime/bridges.rs`, `crates/zenko-tools/src/context_tools.rs`, `crates/zenko-cli/src/daemon.rs`):**
  - Added a non-blocking `<5ms` zero-LLM Zenko Shield security preflight on `zenko web` daemon boot logging structured Hono `WARN` alerts whenever `Critical`/`High` issues exist.
  - Extended `context_inspect` with `include_audit=true` (zero new tool schema) so Zenko's orchestrator can audit its own harness security & hygiene autonomously whenever requested.
- **Streamlined Auto-Active Stack Status Panel (`webui/src/components/views/{StarterPacksPanel,WorkflowsPanel}.tsx`, `crates/zenko-cli/src/commands/packs.rs`):**
  - Reframed the Stack Packs panel & `zenko pack recommend` output to show `AUTO-ACTIVE` vs `CUSTOMIZED` vs `OPTIONAL` packs, turning manual install into an optional **Fork to Edit** override for operators who want a workspace copy.

## [0.1.117] - 2026-12-05

Added **Stack-Aware Curated Starter Capability Packs (`zenko pack recommend` & `zenko pack install`)** and the embedded **WebUI Starter Packs Drawer** so repositories can selectively onboard token-lean, audited engineering skills and DAG workflows without prompt bloat.

### Added
- **Curated Stack-Aware Starter Pack Catalog & Manifest Detector (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/starter_packs.rs`):**
  - Ships 5 compact, `skill_lint`-verified starter packs built directly on Zenko's `.zenko-pack.json` format (`rust-core`, `typescript-web`, `python-backend`, `go-service`, `security-review`), each pairing one focused engineering skill with one deterministic verification DAG workflow.
  - Deterministically detects workspace stacks from manifest files across workspace root and common monorepo subdirs (`webui/`, `frontend/`, `backend/`, `crates/`, etc.) with zero heavy directory walks.
  - Supports selective component installation (`--skills-only`, `--workflows-only`, or full pack) routed through `import_capability_pack`'s triple-gate security audit (Kahn DAG validation + ExecPolicy command safety + `skill_lint` + safe `Draft` staging by default).
- **CLI, IPC, REST API & WebUI Starter Packs Drawer (`crates/zenko-cli/src/{cli,main,commands/packs}.rs`, `crates/zenko-runtime/src/runtime/{mod,ipc}.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/{StarterPacksPanel,WorkflowsPanel}.tsx`):**
  - Added `zenko pack recommend [--workspace <PATH>] [--json]` and `zenko pack install <pack_id> [--skills-only|--workflows-only] [--workspace-scope] [--activate]`.
  - Added daemon IPC methods `pack.recommend` / `pack.install`, REST endpoints `GET /api/packs/recommend` and `POST /api/packs/install`, and the collapsible **Starter Packs** drawer inside the WebUI Workflows panel (strict 60/30/10 theme tokens).

## [0.1.116] - 2026-12-05

Added **Instinct Evolution (`repo_micro_skills` confidence decay + clustering → Auto-Draft Skill)** and **Phase-Boundary Strategic Compaction** natively in pure Rust (zero LLM overhead, zero regex).

### Added
- **Zero-LLM Instinct Evolution Engine (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-runtime/src/economy/evolve.rs`, `dream.rs`):**
  - Scores every non-retired `RepoMicroSkill` in `[0.30, 0.95]` from corroborations, distinct sessions, `need_hits / exposures`, contradiction penalties, and smooth 45-day half-life age decay; retires stale uncorroborated candidates once decayed below `0.34` after 60+ days.
  - Clusters high-confidence (`>= 0.70`, `corroborations >= 2` or `need_hits >= 2`) instincts via shared primary toolchain head (`extract_command_head`) or token Jaccard overlap (`>= 0.30`), synthesizing clusters of `>= 3` instincts into `skill_lint`-verified `Draft` skills (`evolved-<domain>-<scope>`) with `DerivedFrom` context graph links.
  - Runs automatically inside Dream Stage-0 hygiene (offline-safe, zero LLM tokens) and on-demand via `zenko economy evolve [--dry-run] [--json]`, IPC `economy.evolve`, and REST `POST /api/economy/evolve`.
- **Phase-Boundary Strategic Compaction (`crates/zenko-core/src/{constants,config}.rs`, `crates/zenko-runtime/src/{compaction,runtime/turn}.rs`):**
  - Added `context.strategic_phase_compaction` (default `true`) and pure deterministic gate `evaluate_strategic_phase_compaction` firing at logical `Recon/Plan -> Execute` transitions and post-strike `Debug Pivot` boundaries when context fill is in `[45%, stage_b_budget)` with `>= 6` kept events (capped at 2 per turn), proactively scheduling Stage-B `CompactionCheckpoint` before mid-refactor context exhaustion.

## [0.1.115] - 2026-12-05

Added **Runtime Hook Profiles (`minimal` | `standard` | `strict`) & Built-In Zero-Subprocess Native Rust Quality-Gate Hooks** across `zenko-core`, `zenko-runtime`, CLI, IPC, REST API, and WebUI.

### Added
- **Runtime Hook Profile System & Per-Hook Overrides (`crates/zenko-core/src/{constants,types,config,registry}.rs`, `crates/zenko-runtime/src/policy.rs`):**
  - Added `HookProfile` (`Minimal`, `Standard` [default], `Strict`) and `disabled_hooks` to `PolicyConfig`, plus optional `id` and `min_profile` fields on custom `[[hooks]]` entries (100% backwards-compatible).
  - Supports zero-config-edit runtime overrides via `ZENKO_HOOK_PROFILE=minimal|standard|strict` and `ZENKO_DISABLED_HOOKS=id1,id2`.
- **4 Built-In Native Rust Quality-Gate Hooks (`crates/zenko-runtime/src/quality_hooks.rs`, `tool_router.rs`, `runtime/turn.rs`):**
  - `pre_tool.secret_leak_guard` (`Minimal+`, blocking): Sub-millisecond pre-write guard blocking active `SecretVault` values, raw PEM private keys, and non-placeholder API key literals across `write_file`, `hash_edit`, and `apply_patch` before disk mutation (never echoes raw secrets).
  - `post_edit.conflict_and_hygiene` (`Standard+`, inline): Zero-subprocess scan of newly added diff lines immediately flagging git merge conflict markers (`<<<<<<<`/`>>>>>>>`), Trojan Source Unicode Bidi characters, and stray debug prints (`dbg!`, `console.log`, `pdb.set_trace`, `breakpoint()`, `binding.pry`) in non-test source files.
  - `stop.diff_hygiene` (`Standard+`, single turn-end nudge): Scans `git diff --unified=0` before finalizing a mutating turn and issues at most one bounded cleanup nudge if residual conflict/Bidi/debug issues remain.
  - `post_edit.stack_check` (`Strict`, debounced): Runs bounded fast verification (`cargo check --message-format=short`, `tsc --noEmit`, `go vet ./...`, `ruff check --quiet`) after file edits whenever warm LSP diagnostics are not already attached.
- **CLI, IPC, REST API & WebUI Controls (`crates/zenko-cli/src/commands/hooks.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/{HookProfilePanel,AutomationView}.tsx`):**
  - Added `zenko hooks [status | profile <level> | enable <id> | disable <id>]`, daemon IPC `hooks.status` / `hooks.update`, REST `GET|PATCH /api/hooks`, and the WebUI **Hook Profiles & Quality-Gate Hooks** panel inside Automation & Policy.

## [0.1.114] - 2026-12-05

Added **Zenko Shield (`zenko audit`)** — a 100% native Rust, zero-LLM, zero-regex **Harness Security & Hygiene Auditor** inspecting the entire Zenko agent configuration, Vault, network boundary, MCP servers, lifecycle hooks, skills, prompt documents, and workspace hygiene with an `A–F` security scorecard.

### Added
- **Pure-Rust 8-Domain Harness Audit Engine (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-runtime/src/audit.rs`):**
  - Deterministically audits `Policy` (Landlock OS sandbox, broad shell allowlists, empty denylists, daily spend caps, skill approval & workspace override gates), `Secrets` (plaintext credential prefixes/PEM blocks in `zenko.toml`, Unix `0600` permission checks on `vault.enc`/`vault.key`/`zenko.toml`), `Network` (non-loopback WebUI binding, auth enforcement, webhook HMAC Vault secret, browser private-LAN SSRF, cleartext provider HTTP), `Mcp` (plaintext env/header secrets, `RiskLevel::Safe` overrides, cleartext remote HTTP, `allow_private_url`, shell wrappers), `Hooks` (POSIX-lexed pipe-to-shell, destructive bins, secret literals, unbounded timeouts), `Skills` (`lint_all_skills` integration + Trojan Source Unicode Bidi + secret scans + pending draft count), `Prompts` (`SOUL.md`/`USER.md`/`MEMORY.md`/`AGENTS.md`/`CLAUDE.md` injection tags/override phrases, Trojan Source Bidi, and pasted secrets), and `Workspace` (unignored `.env`/key files, committed secrets in root config files, `.zenko/sessions/` git exclusion).
  - Strictly never leaks raw secret values into findings (emits only rule ID, static marker label, file location, and concrete remediation).
- **CLI, IPC, MCP & WebUI Scorecard Integration (`crates/zenko-cli/src/{cli,main,mcp,commands/audit}.rs`, `crates/zenko-runtime/src/runtime/{mod,ipc}.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/{ShieldAuditPanel,AutomationView}.tsx`):**
  - Added `zenko audit [--workspace <PATH>] [--fail-on <critical|high|medium|low>] [--json]` for local & CI security gating, Unix IPC method `audit.run`, outbound MCP tool `zenko_audit`, and REST endpoint `GET|POST /api/audit`.
  - Built the embedded WebUI **Zenko Shield** scorecard panel inside Automation & Policy with interactive 8-domain score tiles, severity filter pills, actionable remediation cards, and collapsible passed-checks proof (strictly honoring Zenko's 60/30/10 theme tokens).

## [0.1.113] - 2026-12-05

Upgraded WebUI chat turn badges to surface **all Zenko cognitive pillars used and updated** (`skill`, `workflow`, `graph`, `loop`, `host`, `memory`, `vault`, `brain`/`wiki`, `okf`, `sessions`) across both live streaming turns and saved chat history, strictly following Zenko's 60/30/10 theme discipline.

### Added & Improved
- **Full Cognitive Pillar Badge Extraction (`webui/src/lib/elements.ts`):**
  - Extended `ZENKO_INTERNAL_TOOL_BADGES` and `extractMemoryAndSkillChips` to detect `workflow_tool` (`workflow`), `goal_loop` & `zpowers` (`loop`), `host_env` & `desktop_open` (`host`), `zenko://...` reads via `read_file`/`list_dir` and graph link/retrieve actions via `memory_tool`/`context_inspect` (`graph`), plus complete `skill_manage` mutation coverage (`create`, `patch`, `approve`, `toggle`, `rollback`, `delete`).
  - Added resilient `invoke_tool` unwrapping (both `tool`/`name` and `args`/`arguments`, including truncated live streaming previews), in-place read-to-update badge promotion (so reading `host: zuno` and launching `zuno` upgrades cleanly to `host: zuno · launched`), and mutation-first ordering.
- **Used vs Updated Pillar Styling Across All Chat Badge Styles (`webui/src/components/chat/ChatElements.tsx`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Mapped distinct icons (`Zap`, `GitBranch`, `Share2`, `RefreshCw`, `Cpu`, `Globe`, `BrainIcon`, `Layers`, `FileText`, `History`) and strict 60/30/10 visual cues across `aui_memory_chips`, `segmented_tag`, `pill_glow`, `minimal_outline`, `accent_solid`, and `compact_chip`: neutral surface/muted for **used** pillars and single global `--accent` tint + concise verb cue (`patched`, `ran`, `launched`, `saved`, `bookmarked`, `linked`, `approved`) for **updated/created** pillars, with informative hover tooltips and overflow preview.

## [0.1.112] - 2026-12-05

Hardened Zenko's **Host Environment Registry (`zenko://host/`), Desktop IPC, Shell Output Guard & ZPowers Desktop-Ops Flow** based on real-world session audit (`01M92MG5HYWS5XMJ0GAH4AXKVF`).

### Fixed & Improved
- **Specificity-Ordered `.desktop` Classification & Companion CLI Discovery (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/{host_probe,sqlite/host_env,context_fs}.rs`):**
  - Reordered `HOST_DESKTOP_CATEGORY_MAP` from specific (`music`, `audio`, `image_viewer`, ...) to broad fallback (`audiovideo`), fixing Linux music players like Zuno (`Categories=AudioVideo;Audio;Player;Music;`) that previously misclassified as `video`.
  - Parsed and indexed `.desktop` `GenericName=`, `Comment=`, and `Keywords=`, and added automatic `$PATH` companion control CLI discovery (`HOST_COMPANION_CLI_SUFFIXES`: `-mcp`, `-cli`, `ctl`, `-ctl`, e.g. `zuno` → `zuno-mcp`) surfaced in `host_env`, `zenko://host/apps/`, `hierarchical_retrieve` (now scanning all up to `HOST_MAX_APPS` rather than truncating at 48), and WebUI `HostEnvPanel`.
  - Canonicalized `workspace` directory bookmark paths (eliminating trailing `/.`).
- **Canonical Slugified Pattern URIs, Auto `dir_alias` Linking & Pattern Notes (`crates/zenko-runtime/src/host_launch.rs`, `crates/zenko-memory/src/sqlite/{mod,host_env}.rs`, `crates/zenko-tools/src/host_tools.rs`):**
  - Fixed `desktop_open` to emit canonical slugified `saved_pattern.intent_key` URIs in `context_relations` and `context_outcomes` (eliminating un-slugified URIs with spaces) and added idempotent DB cleanup for legacy spaced `zenko://host/patterns/% %` rows.
  - Linked auto-observed directory bookmarks (`observe_host_dir_visit`) directly onto `HostAppPattern.dir_alias` and `zenko://host/dirs/<alias>` graph relations, and added a persistent `notes` field on `HostAppPattern` for multi-step app recipes (companion CLI flags, IPC socket payloads, playlist mappings).
- **Linux Desktop IPC Environment Preservation (`crates/zenko-core/src/constants.rs`):**
  - Added non-secret XDG session paths (`XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`) to `SAFE_SHELL_ENV_KEYS` so desktop IPC CLIs (`zuno-mcp`, `playerctl`, `wpctl`, `wl-copy`, `systemctl --user`) connect to live user sockets on the first try.
- **ZPowers Desktop-Ops Exemption & Binary Shell Output Guard (`crates/zenko-runtime/src/orchestrator/guard.rs`, `crates/zenko-tools/src/shell.rs`):**
  - Added `TOOL_HOST_ENV` and `TOOL_DESKTOP_OPEN` to `ZPOWERS_KNOWLEDGE_EXEMPT_TOOLS` and exempted follow-up `shell_exec` probes after `desktop_open` when zero workspace source files have been mutated (preserving full ZPowers code-edit gating on `write_file`/`hash_edit`/`apply_patch`).
  - Added deterministic zero-regex `sanitize_binary_shell_output` to prevent raw ELF or `cat -v` binary dumps from flooding context while preserving clean leading text lines.

## [0.1.111] - 2026-12-05

Added Zenko's **Machine-Local Host Environment Registry (`zenko://host/`), Semantic Directory Bookmarks, App-Task Pattern Learner & Safe Detached `desktop_open` Tool** so Zenko natively knows your machine specs, installed GUI/CLI applications, MIME defaults, personal folders, and learned app workflows without polluting prompts or leaking machine paths into portable packs.

### Added
- **Deterministic Zero-Regex OS/XDG Probe & SQLite Store (`crates/zenko-core/src/{constants,types,traits}.rs`, `crates/zenko-memory/src/{host_probe.rs,sqlite/host_env.rs}`):**
  - Added SQLite tables `host_profile`, `host_apps`, `host_dirs`, and `host_app_patterns` with TTL-bounded auto-refresh (`sync_host_environment`) that preserves user app pins, usage counters, and explicit `User` directory bookmarks across refreshes while pruning uninstalled apps.
  - Added pure-Rust zero-regex parsers for Linux Freedesktop `.desktop` entries (`Exec=` quote-aware tokenizer stripping `%u`/`%U`/`%f`/`%F`), `mimeapps.list` `[Default Applications]`, `~/.config/user-dirs.dirs`, `/etc/os-release`, `/proc/meminfo`, `/sys/class/drm` GPU vendors, display/audio stack, and curated CLI toolchains (with macOS `/Applications` & cross-platform `$PATH` fallbacks).
- **Unified `zenko://host/` Virtual Namespace & KV-Cache-Safe Prompt Integration (`crates/zenko-memory/src/{context_fs,snapshot}.rs`):**
  - Added `ContextRoot::Host` (`zenko://host/spec`, `zenko://host/apps/<id>`, `zenko://host/dirs/<alias>`, `zenko://host/patterns/<intent>`) wired into `resolve_context_uri`, `hierarchical_retrieve`, and `build_context_manifest` so prompts about music, screenshots, images, system specs, or personal directories automatically recall verified host apps, paths, and learned patterns on demand.
  - Added a compact 1-line immutable `host_fingerprint` + `HOST_ENV_ENVIRONMENT_POLICY` to Tier-1 `<environment>` (zero app-list prompt bloat, strict host-local isolation from portable Capability Packs).
- **Deferred `host_env` & Safe Detached `desktop_open` Tools (`crates/zenko-tools/src/host_tools.rs`, `crates/zenko-runtime/src/{host_launch.rs,policy.rs,orchestrator/guard.rs,runtime/{mod,bridges,ipc}.rs}`):**
  - Added `host_env` (`inspect`, `refresh`, `find_app`, `find_dir`, `bookmark_dir`, `remove_dir`, `pin_app`, `patterns`, `record_pattern`, `forget_pattern`) with Read-Only Plan Mode enforcement (`is_host_env_args_mutating`).
  - Added `desktop_open` with ExecPolicy auditing, explicit shell/privilege-wrapper blocklist, argv-only execution, Wayland/X11/D-Bus env preservation, detached Unix process-group spawning with null stdio (GUI apps never hang Zenko), passive folder observation, and closed-loop pattern + `context_relations` + `context_outcomes` reinforcement.
- **Full CLI, IPC, REST, MCP & WebUI Parity (`crates/zenko-webui`, `crates/zenko-cli/src/{cli,main,mcp,commands/host}.rs`, `webui/src/components/views/{HostEnvPanel,MemoryView,ContextGraphCanvas}.tsx`):**
  - Added `zenko host [status|refresh|apps|bookmark|unbookmark|pin|forget-pattern]`, IPC (`host.snapshot`, `host.refresh`, `host.bookmark_dir`, `host.remove_dir`, `host.pin_app`, `host.forget_pattern`), REST (`GET /api/host`, `POST /api/host/refresh`, `POST /api/host/dirs`, `DELETE /api/host/dirs/{alias}`, `POST /api/host/apps/pin`, `DELETE /api/host/patterns/{intent}`), MCP (`zenko_host_snapshot`, `zenko_host_bookmark_dir`), and the 60/30/10-themed **Host & Apps** panel inside WebUI `MemoryView` + `Host` filter in `ContextGraphCanvas`.

## [0.1.110] - 2026-12-04

Added **Cross-Workspace Portable Capability Packs (`.zenko-pack.json`)** for secret-scrubbed export and security-audited import of declarative DAG workflows, procedural skills, vetted OKF concepts, Research Vault topics, `stable_id` aliases, and cross-store `zenko://` context relations.

### Added
- **Versioned Capability Pack Engine (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/packs.rs`):**
  - Added `CapabilityPack`, `export_capability_pack`, and `import_capability_pack` with mandatory vault & prefix secret scrubbing on export (`[REDACTED]`).
  - Added triple-gate security auditing on import: Kahn DAG validation, ExecPolicy verification (`evaluate_verify_command_safety`) blocking unsafe shell commands, static `lint_skill` screening, and safe `Draft` staging by default (opt-in `--activate`) while preserving rename-proof `zenko://id/<stable_id>` aliases and bundled context relations.
- **Full CLI, IPC, REST, MCP & WebUI Parity (`crates/zenko-runtime/src/runtime/{mod,ipc}.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `crates/zenko-cli/src/{cli,main,mcp,commands/packs}.rs`, `webui/src/components/views/WorkflowsPanel.tsx`):**
  - Added `zenko pack export` and `zenko pack import <file> [--workspace-scope] [--activate]`, IPC (`pack.export` / `pack.import`), REST (`POST /api/packs/export`, `POST /api/packs/import`), MCP (`zenko_pack_export` / `zenko_pack_import`), and one-click **Export Pack** / **Import Pack** controls in the WebUI `WorkflowsPanel`.

## [0.1.109] - 2026-12-04

Added Zenko's **Zero-LLM Self-Improvement Benchmark & Regression Eval Harness** (`zenko eval`, IPC, REST, MCP, and WebUI Scorecard) to deterministically measure case retrieval precision, context utility, skill friction regressions, workflow pass-rate deltas, and model reliability.

### Added
- **Deterministic Offline Eval Engine (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-runtime/src/eval.rs`):**
  - Replays recorded `MemoryKind::Case` & `Feedback` symptoms against live hierarchical `zenko://` retrieval to score `Recall@5` and `MRR` with zero LLM calls.
  - Audits closed-loop `context_outcomes` utility, flags `Regressed` / `HighFriction` skills with post-patch vs baseline friction deltas, computes chronological earlier-vs-recent workflow pass-rate deltas, summarizes Universal Model Booster diet profiles, and emits a weighted composite health grade (`healthy` | `watch` | `degraded`) plus actionable deterministic recommendations.
- **Full CLI, IPC, REST, MCP & WebUI Scorecard Parity (`crates/zenko-cli/src/{cli,main,mcp,commands/eval}.rs`, `crates/zenko-runtime/src/runtime/{mod,ipc}.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/WorkflowsPanel.tsx`):**
  - Added `zenko eval [--workspace <path>] [--limit <n>] [--json]` (daemon IPC with standalone SQLite fallback), `IPC_METHOD_EVAL_RUN` (`eval.run`), `GET/POST /api/eval/run`, MCP `zenko_eval_run`, and the compact **Self-Improvement Benchmark & Regression Eval** WebUI scorecard (strict 60/30/10 theme tokens).

## [0.1.108] - 2026-12-04

Added Zenko's **Interactive Knowledge Graph Canvas & Visual Workflow Studio** inside the embedded WebUI (strict 60/30/10 theme tokens, zero Node.js at runtime).

### Added
- **Interactive `zenko://` Context & Outcome Knowledge Graph (`webui/src/components/charts/ZenkoChart.tsx`, `webui/src/components/views/{ContextGraphCanvas,MemoryView}.tsx`):**
  - Registered tree-shaken Apache ECharts `GraphChart` with click event forwarding on `ZenkoChart`.
  - Built `ContextGraphCanvas` rendering live cross-store `context_relations` edges and `context_outcomes` utility scores in a draggable/zoomable force-directed topology with root filters (`All`, `Memories`, `Skills`, `Workflows`, `Brain`, `Research`, `Sessions`), sizing nodes by utility + relation degree, and opening progressive L0/L1/L2 inspection on click.
- **Visual Declarative Workflow Studio (`webui/src/components/views/{WorkflowEditorModal,WorkflowsPanel}.tsx`):**
  - Added full Create, Edit (custom workflows), and Fork (any built-in or custom workflow) studio editor inside `WorkflowsPanel` with dynamic stage builder (`deterministic`, `parallel_fan_out`, `agent_loop`, `verify_gate`), stage reordering, per-stage `model_tier`, `auto_checkpoint` / `rollback_on_failure` toggles, quote-aware zero-regex argv splitting, and live client-side Kahn topological wave preview before backend validation & persistence (`POST /api/workflows`).

## [0.1.107] - 2026-12-04

Added Zenko's **Universal Model Booster**: empirical per-`(provider, model, task_kind)` reliability telemetry, JSON coercion tracking, Adaptive Tool-Schema Diet, empirical Compact Scaffolding Rails, and automatic Strike-2/3 upward model escalation so any LLM (small, local, open-weight, or frontier) becomes measurably more reliable over time with zero hardcoded vendor tables.

### Added
- **Empirical Model Reliability Ledger (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/sqlite/{mod,model_reliability}.rs`):**
  - Added SQLite `model_reliability` table accumulating per-`(provider_kind, model_id, task_kind)` turns, verified passes, tool calls, tool errors, JSON argument coercions, adaptive retries, and escalations with Laplace-smoothed reliability scoring and automatic `high_friction` detection.
- **Tracked JSON Coercion, Adaptive Tool-Schema Diet & Strike-2/3 Escalation (`crates/zenko-tools/src/coerce.rs`, `crates/zenko-runtime/src/{adaptive_loop,tool_router,runtime/mod,runtime/turn}.rs`):**
  - Added `coerce_and_repair_args_tracked` and `coerce_tool_call_args_tracked` so recovered malformed JSON payloads, key-casing repairs, and unrecovered `_raw` payloads feed real coercion telemetry per model.
  - Added `evaluate_model_booster_profile` and `compute_schema_diet_demotions` (`MODEL_BOOSTER_DIET_CORE_TOOLS`) to automatically demote non-core eager tool schemas into the compact deferred catalog and enable Compact Scaffolding Rails for empirically high-friction or small-context models.
  - Wired monotonic upward model escalation (`escalate_on_pivot`) on Adaptive Loop Strike >= `MODEL_BOOSTER_ESCALATE_STRIKE_THRESHOLD` (`2`) for hard repair steps when a higher-tier configured slot exists.
- **IPC, REST, MCP & WebUI Parity (`crates/zenko-runtime/src/runtime/ipc.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `crates/zenko-cli/src/mcp.rs`, `webui/src/components/views/WorkflowsPanel.tsx`):**
  - Exposed empirical model reliability via `IPC_METHOD_MODEL_RELIABILITY` (`models.reliability`), `GET /api/models/reliability`, MCP `zenko_model_reliability`, and the compact **Universal Model Booster Reliability** panel in WebUI (strict 60/30/10 theme tokens).

## [0.1.106] - 2026-12-04

Upgraded Zenko's **Declarative DAG Workflow Engine** with true wave-parallel execution, per-stage cognitive model tier routing, Shadow-Git checkpoints with optional auto-rollback, failed-stage resume, 24/7 automation triggers (Cron, Watchers, Webhooks), and Telegram draft workflow approvals.

### Added
- **Wave-Parallel Topological DAG Execution & Per-Stage Model Tiers (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/workflows.rs`, `crates/zenko-runtime/src/workflows.rs`):**
  - Added level-by-level Kahn wave partitioning (`validate_and_partition_workflow_waves`) so independent branches inside a DAG execute concurrently in bounded waves (`WORKFLOW_MAX_PARALLEL_WAVE_STAGES`) via `join_all`.
  - Added per-stage `model_tier` (`fast` | `lead` | `plan` | `advisor`) resolved dynamically through `select_turn_model` (zero hardcoded model IDs), with tuned defaults on built-in & AWM-mined workflows.
- **Shadow-Git Workspace Checkpoints, Auto-Rollback & Failed-Stage Resume (`crates/zenko-memory/src/sqlite/{mod,workflows}.rs`, `crates/zenko-runtime/src/workflows.rs`, `crates/zenko-tools/src/workflow_tool.rs`, `webui/src/components/views/WorkflowsPanel.tsx`):**
  - Added `auto_checkpoint` and `rollback_on_failure` on `WorkflowSpec`, capturing a pre-run Shadow-Git/`ContentBlobs` checkpoint (`checkpoint_id`) and optionally rewinding mutated workspace files on failure.
  - Added `resume_run_id` across `execute_workflow`, `workflow_tool`, IPC, REST (`/api/workflows/:slug/run`), MCP (`zenko_workflow_run`), and one-click WebUI **Resume** buttons on failed runs — skipping already-succeeded stages while preserving their upstream outputs.
- **24/7 Automation Triggers & Telegram Draft Workflow Approvals (`crates/zenko-runtime/src/{runtime/loops,watchers}.rs`, `crates/zenko-webui/src/api/openai_webhooks.rs`, `crates/zenko-gateways/src/telegram.rs`):**
  - Wired `CronKind::Workflow` (`workflow_slug` on `CronJob` + SQLite migration), `WatcherActionKind::Workflow` (`WorkspaceWatcherConfig`), and `WebhookRuleConfig::workflow_slug` so scheduled jobs, file changes, and signed webhooks can directly execute `zenko://workflows/<slug>`.
  - Added `AgentEvent::WorkflowUpdated` and Telegram inline approval alerts (`TELEGRAM_CB_WORKFLOW_PREFIX`, owner-only callback verification, 64-byte ceiling guard) for AWM-mined and Dream-proposed draft workflows.

### Fixed
- **Nested `data_dir` Checkpoint Safety (`crates/zenko-runtime/src/checkpoint.rs`):** Excluded Zenko's canonical `data_dir` during workspace snapshot walks and checkpoint rewinds so shadow-git snapshots and rollbacks never disturb Zenko's own SQLite database or shadow-git objects when `data_dir` resides inside the active workspace.

## [0.1.105] - 2026-12-04

Completed **Phase 3 of Zenko's 4-Pillar Self-Improving Architecture**: Zero-LLM Agent Workflow Memory (AWM) Trajectory Miner, 4-Target Dream Evolver (Memories/Cases + Skills + Declarative Workflows + Outcome Graph Hygiene), and the WebUI Workflows & Outcome Utility panel.

### Added
- **Zero-LLM AWM Workflow Miner (`crates/zenko-runtime/src/workflow_miner.rs`, `crates/zenko-memory/src/sqlite/{mod,workflows}.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added SQLite `workflow_trajectories` table tracking recurring verified multi-stage tool trajectories (`recon -> edit -> passing safe argv verification command`) across distinct sessions using deterministic quote-aware argv tokenization (rejecting shell metacharacters, zero regex, zero LLM cost).
  - Once the same safe verification trajectory recurs across `WORKFLOW_MINER_MIN_SESSIONS` distinct sessions, automatically stages a Kahn-validated `WorkflowStatus::Draft` DAG workflow (`recon` fan-out → scoped `implement` agent loop → `verify_gate` repair loop) in `.zenko/workflows/`, links `DerivedFrom` session provenance edges, and emits an `ORCH_STAGE_WORKFLOW` event.
- **4-Target Dream Evolver & Graph Hygiene (`crates/zenko-runtime/src/dream.rs`, `crates/zenko-memory/src/sqlite/context_graph.rs`):**
  - Added Stage-0 zero-token decayed relation edge pruning (`prune_decayed_context_relations`, preserving permanent `Supersedes` audit edges).
  - Fed `<existing_workflows>` telemetry and `<context_outcomes_summary>` into Dream orientation prompts, and added ExecPolicy-checked `proposed_workflows` staging strictly as `WorkflowStatus::Draft` (max `DREAM_MAX_PROPOSED_WORKFLOWS`) with `DerivedFrom` provenance edges.
- **WebUI Workflows & Outcome Graph Panel (`webui/src/components/views/{WorkflowsPanel,MemoryView}.tsx`, `webui/src/lib/types.ts`):**
  - Added a dedicated `Workflows` tab inside Memory & Knowledge following strict 60/30/10 theme tokens, with DAG stage flow badges, copyable `id:<stable_id>` badges, one-click `Approve` (for AWM/Dream drafts), live `Run` with optional goal override & per-stage `[PASS]`/`[FAIL]` outcomes, `Delete`, recent executions log, and the Closed-Loop Context Outcome Utility telemetry panel.

## [0.1.104] - 2026-12-04

Shipped **Phase 2 of Zenko's 4-Pillar Self-Improving Architecture**: First-class Declarative DAG Workflow Engine (`zenko://workflows/<slug>`), typed stage executor (`Deterministic`, `ParallelFanOut`, `AgentLoop`, `VerifyGate`), automatic Turn-0 orchestrator workflow routing, and full Tool/IPC/REST/MCP/WebUI parity.

### Added
- **Declarative Workflow Registry & Kahn DAG Validator (`crates/zenko-core/src/{constants,types,traits}.rs`, `crates/zenko-memory/src/{workflows,sqlite/workflows}.rs`):**
  - Added `ContextRoot::Workflows` (`zenko://workflows/<slug>`), typed `WorkflowSpec` / `WorkflowStage` / `WorkflowStageKind` (`deterministic`, `parallel_fan_out`, `agent_loop`, `verify_gate`), and pure-Rust Kahn topological sort DAG validation rejecting cycles, unknown dependencies, and malformed stages before save or execution.
  - Added 4 compiled-in starter workflows (`bugfix-verify-loop`, `code-review-hardening`, `research-synthesize-vault`, `release-preflight-ship`) overridable by global (`~/.zenko/workflows/`) and git-tracked workspace (`.zenko/workflows/`) JSON definitions with permanent `zenko://id/<stable_id>` identifiers.
  - Added SQLite `workflow_runs` execution history and aggregated `WorkflowTelemetry` (`total_runs`, `pass_rate`, `total_retries`, `avg_duration_ms`).
- **Unified `zenko://workflows/` Context FS Integration (`crates/zenko-memory/src/{context_fs,snapshot}.rs`, `webui/src/components/views/MemoryView.tsx`):**
  - Workflows browse at L0/L1/L2 tiers, rank inside `hierarchical_retrieve` and `build_context_manifest` (weighted by live pass-rate reliability and `context_outcomes`), resolve via cold-clone `zenko://id/<stable_id>`, and appear as a first-class scope tab in the WebUI Context Explorer.
- **Typed DAG Workflow Executor & Automatic Orchestrator Routing (`crates/zenko-runtime/src/{workflows,runtime/turn,runtime/bridges,runtime/mod,policy,orchestrator/guard}.rs`, `crates/zenko-tools/src/workflow_tool.rs`):**
  - Added `execute_workflow`: runs `Deterministic` & `ParallelFanOut` stages with zero LLM tokens via `evaluate_verify_command_safety` + `run_verify_argv`, runs `AgentLoop` stages in isolated child sessions with scoped `allowed_tools` & `max_iterations`, and runs `VerifyGate` stages with bounded repair loops (`on_fail_stage`) enriched by `AdaptiveLoopState` ASI + verified `Case` auto-recall.
  - Automatically surfaces matching proven `<recommended_workflows>` at Turn-0 (protected in `MEMORY_INJECTION_BLOCKED_TAGS`, zero `/commands`), feeds run outcomes back into `context_outcomes`, and exposes the deferred Plan-Mode-safe `workflow_tool`.
- **Full IPC, REST & MCP Parity (`crates/zenko-runtime/src/runtime/ipc.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `crates/zenko-cli/src/mcp.rs`):**
  - Added 7 daemon IPC methods (`workflows_list`, `workflow_get`, `workflow_save`, `workflow_approve`, `workflow_delete`, `workflow_run`, `workflow_runs`), 6 WebUI REST routes (`/api/workflows*`), and 3 outbound MCP tools (`zenko_workflows_list`, `zenko_workflow_save`, `zenko_workflow_run`) plus automatic `zenko://workflows` MCP resources.

## [0.1.103] - 2026-12-04

Shipped **Phase 1 of Zenko's 4-Pillar Self-Improving Architecture**: zero-LLM Adaptive Loop with verified failure `Case` auto-recall and strategy-shift escalation, Closed-Loop Context Outcome Graph with 2-hop Deep expansion and edge-weight reinforcement, and Capability-Preserving Skill Regression Guard.

### Added
- **Zero-LLM Adaptive Self-Correcting Loop Engine (`crates/zenko-runtime/src/adaptive_loop.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added deterministic Actionable Side Information (ASI) extraction (`FAILURE_DIAGNOSTIC_PRIORITY_MARKERS` centralized in `zenko-core/src/constants.rs`, shared with `case_miner.rs`) and digit-normalized FNV-1a failure fingerprinting (zero regex).
  - On tool failure, automatically searches `zenko://memories/` for matching verified `MemoryKind::Case` / `Feedback` fixes and injects `<adaptive_recovery_hint>` (protected by `MEMORY_INJECTION_BLOCKED_TAGS`) directly into the next turn iteration without spamming duplicates.
  - Added deterministic `RecoveryStrategy` progression (`DirectFix -> WidenContext -> DecomposeAndVerify`) plus model-tier compact scaffolding rails (`should_use_compact_model_rails`) so smaller/local and frontier LLMs alike recover cleanly without doom-looping.
- **Closed-Loop Context Outcome Graph & 2-Hop Retrieval (`crates/zenko-memory/src/sqlite/{mod,context_graph}.rs`, `crates/zenko-memory/src/context_fs.rs`):**
  - Added SQLite `context_outcomes` table tracking per-URI recalls, turn successes, friction turns, and Laplace-smoothed bounded utility (`[0.55, 1.35]`), automatically updated at turn end from every recalled `zenko://` URI (Tier-3 context, loaded skills, `read_file("zenko://...")`, and auto-recalled failure cases) while gently reinforcing/decaying incident `context_relations.weight` edges (`[0.25, 1.80]`).
  - Upgraded `hierarchical_retrieve` (Deep mode) with bounded 2-hop relation expansion (`CONTEXT_RETRIEVE_HOP2_DECAY`) and applied single-query outcome utility weighting across both `hierarchical_retrieve` and `build_context_manifest`.
- **Capability-Preserving Skill Regression Guard (`crates/zenko-core/src/types.rs`, `crates/zenko-memory/src/sqlite/{mod,skills}.rs`, `crates/zenko-runtime/src/{dream,runtime/mod,runtime/turn}.rs`, `webui/`):**
  - Snapshots `baseline_friction_rate` and tracks post-patch loads/retries whenever a Dream patch or `skill_manage` edit lands, automatically flagging `SkillHealthStatus::Regressed` if post-patch friction degrades beyond `SKILL_REGRESSION_FRICTION_DELTA`.
  - Surfaces regressed skills first in `list_skill_telemetry`, Dream consolidation prompts (directing corrective/revert patches), and the WebUI Skills view (strict 60/30/10 styling).
- **Full Observability Across Tools, IPC, REST & MCP (`crates/zenko-tools/src/memory_cron.rs`, `crates/zenko-runtime/src/runtime/ipc.rs`, `crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `crates/zenko-cli/src/mcp.rs`):**
  - Exposed `memory_tool(action="outcomes")` (Plan-Mode safe / shared concurrency), daemon IPC `context_outcomes`, REST `GET /api/context/outcomes`, and MCP tool `zenko_context_outcomes`.

### Fixed
- **Same-Millisecond `stable_id` Collision Fix (`crates/zenko-core/src/types.rs`, `crates/zenko-memory/src/{brain,okf,sqlite/context_graph}.rs`):**
  - Centralized `new_stable_context_id()` drawing 12 characters exclusively from the 80-bit random tail of a ULID (`new_random_suffix(12)`) instead of the 10-character timestamp prefix, preventing collisions when multiple Brain pages, OKF docs, or memories are minted within the same millisecond.

## [0.1.102] - 2026-12-04

Polished the remaining OpenContext parity edges: Research Vault merge alias repointing, git-portable Markdown frontmatter `stable_id:` sync across cold clones, broad-orientation manifest fallback in `run_parallel_recon`, and MCP alias management + `memory_add` stable-ID parity.

### Added
- **Research Vault Merge Alias Repointing (`crates/zenko-memory/src/sqlite/research_vault.rs`):**
  - `merge_research_topics` now mints the target topic's permanent `stable_id`, records a `ContextRelationKind::Supersedes` edge (`zenko://research/<target>` -> `zenko://research/<source>`), and repoints all existing aliases and `zenko://id/<id>` citations from the retired source slug to the canonical merged dossier.
- **Git-Portable Markdown Frontmatter `stable_id:` (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-memory/src/{brain,okf,context_fs,lib}.rs`):**
  - Project Brain, Hub Wiki, and OKF Markdown docs now auto-mint, serialize, and preserve `stable_id: "ctx_..."` directly in YAML frontmatter.
  - Added `sync_frontmatter_stable_ids` invoked lazily on `zenko://id/<id>` resolution misses (and synced on direct leaf reads) so `zenko://id/<id>` citations resolve even on a brand-new machine or cold git clone with an empty local SQLite DB.
- **Broad-Orientation Manifest Fallback in Parallel Recon (`crates/zenko-core/src/types.rs`, `crates/zenko-runtime/src/orchestrator/recon.rs`):**
  - When `run_parallel_recon` gets empty keyword hits on a broad orientation prompt, it automatically packs a token-budgeted `CONTEXT_MANIFEST_RECON_MAX_TOKENS` manifest and injects it cleanly through `format_recon_context`.
- **MCP Context Alias Tools & `memory_add` Stable-ID Parity (`crates/zenko-cli/src/{mcp,commands/sessions_memory}.rs`, `crates/zenko-runtime/src/runtime/ipc.rs`):**
  - Added `zenko_context_aliases` and `zenko_context_alias_upsert` MCP tools (daemon IPC + standalone SQLite fallback).
  - `IPC_METHOD_MEMORY_ADD`, standalone `zenko_memory_add`, and standalone `zenko memory add` now mint permanent `stable_id`s and include `uri`, `stable_id`, and `stable_uri` in returned JSON objects.

## [0.1.101] - 2026-12-04

Added OpenContext-inspired rename-proof `stable_id` URI aliases (`zenko://id/<id>`), a token-budgeted greedy value-per-token Context Manifest packer, a zero-LLM causal Turn-End Troubleshooting Case Miner, and upgraded `zenko mcp` into a full MCP `resources` + `tools` Context Server usable by any external AI agent.

### Added
- **Rename-Proof `stable_id` & Cycle-Safe URI Alias Resolution (`crates/zenko-memory/src/sqlite/{mod,context_graph}.rs`, `crates/zenko-memory/src/context_fs.rs`):**
  - Added SQLite `context_aliases` table (`alias_uri -> canonical_uri`) with bounded cycle-safe hop resolution (`CONTEXT_ALIAS_MAX_HOPS`), automatic `zenko://id/<ctx_...>` stable ID minting on linked/created/consolidated nodes, and automatic alias repointing when in-place memory consolidation supersedes duplicates.
  - `resolve_context_uri` and `list_context_relations_for_uri` transparently follow aliases so citations and cross-store relations never break across renames or merges.
- **Token-Budgeted Greedy Value-Per-Token Context Manifest Packer (`crates/zenko-memory/src/context_fs.rs`, `crates/zenko-tools/src/memory_cron.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added `build_context_manifest` packing highest-density L0 entries across `zenko://` scopes (`salience * freshness * (1 + ln(1 + relation_degree)) * focus_boost / est_tokens`) strictly within a `max_tokens` budget.
  - Exposed via `memory_tool(action="manifest")` (read-only / Plan-Mode safe), daemon IPC (`context_manifest`), REST (`GET /api/context/manifest`), and automatic Tier-3 `<context_manifest>` injection in `turn.rs` when broad orientation prompts match `CONTEXT_BROAD_ORIENTATION_SIGNALS` (protected by `MEMORY_INJECTION_BLOCKED_TAGS`, zero `/commands`).
- **Zero-LLM Turn-End Troubleshooting Case Miner (`crates/zenko-runtime/src/case_miner.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added deterministic causal state machine (`Idle -> ObservedFailure -> EditedAfterFailure -> VerifiedRecovery`) distilling verified bug fixes into deduplicated, secret-scrubbed `MemoryKind::Case` entries (`Symptom -> Touched Files -> Verified Fix`) with automatic `DerivedFrom` session provenance edges and stable IDs — zero LLM cost, zero noise on clean turns.
- **Full `zenko://` Outbound MCP Server (`crates/zenko-cli/src/mcp.rs`):**
  - Upgraded `zenko mcp` `initialize` capabilities to advertise both `tools` and `resources`, adding `resources/list`, `resources/templates/list` (`zenko://{root}/{path}`, `zenko://id/{stable_id}`), and `resources/read` (supporting `?tier=l0|l1|l2`).
  - Added `zenko_context_browse`, `zenko_context_retrieve`, `zenko_context_manifest`, `zenko_context_link`, `zenko_context_unlink`, and `zenko_memory_consolidate` MCP tools (daemon IPC + standalone fallback) and dynamic `MEMORY_KINDS` in `zenko_memory_add`.
- **WebUI Manifest Panel & Stable-ID Badge (`crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/MemoryView.tsx`, `webui/src/lib/types.ts`):**
  - Added `GET /api/context/manifest`, `GET/POST /api/context/aliases`, an inline **Manifest** packer button & token-budget list view, and click-to-copy `id:<stable_id>` badges inside the `zenko://` Context Explorer (strict 60/30/10 styling).

## [0.0.100] - 2026-12-03

Closed all remaining runtime, provenance, IPC, and WebUI edges on Zenko's unified `zenko://` context engine so skill loading, cross-store graph edges, daemon IPC, and WebUI controls have 100% end-to-end parity.

### Added
- **Unified Skill Telemetry & `allowed_tools` Activation via `read_file("zenko://skills/<slug>")` (`crates/zenko-tools/src/fs_tools.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - `ReadFileTool` attaches `skill_slug` and `activated_tools` when resolving `zenko://skills/<slug>` URIs; `turn.rs` (`extract_loaded_skill_slug`) unifies `skill_view` and `read_file("zenko://skills/...")` so both record `skill_telemetry` and auto-activate deferred `allowed_tools` identically.
- **Centralized Cross-Store Provenance Auto-Linking (`crates/zenko-runtime/src/runtime/turn.rs`, `crates/zenko-runtime/src/dream.rs`):**
  - Added `record_tool_provenance_relations` automatically recording `DerivedFrom` edges to `zenko://sessions/<id>` (and `RelatedTo` edges for Project Brain `affects`) whenever `skill_manage`, `project_brain`, `research_vault`, or `knowledge_catalog` mutations succeed during a turn, plus `DerivedFrom` edges when Dream stages `proposed_skill_patches`.
- **Daemon Unix IPC Parity (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/runtime/{mod,ipc}.rs`):**
  - Added `context_browse`, `context_retrieve`, `context_relations`, `context_link`, `context_unlink`, and `memory_consolidate` IPC methods alongside `AgentRuntime::link_context_relation` / `unlink_context_relation`.
- **WebUI Inline Context Link & Unlink Controls (`crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/MemoryView.tsx`):**
  - Added `POST` and `DELETE /api/context/relations` and an inline 60/30/10 **+ Link** form and 1-click unlink action on relation chips inside the `zenko://` Context Explorer.

## [0.0.99] - 2026-12-03

Introduced Zenko's native Pure-Rust Unified Context Filesystem (`zenko://`), zero-LLM L0/L1/L2 progressive context tiers, best-first hierarchical scoped retrieval with observable trajectories, a cross-store typed relation graph, troubleshooting `case` memories, and deterministic in-place memory consolidation — automatically invoked by the orchestrator and Dream with zero `/commands`, zero regex, and zero extra servers.

### Added
- **Unified Virtual Context Filesystem (`zenko://`) & Progressive L0/L1/L2 Tiers (`crates/zenko-memory/src/{context_tiers,context_fs}.rs`, `crates/zenko-core/src/{constants,types}.rs`):**
  - Projects all 7 existing stores (`zenko://memories`, `zenko://skills`, `zenko://brain`, `zenko://wiki`, `zenko://research`, `zenko://knowledge`, `zenko://sessions`) through one canonical URI namespace with zero data duplication and strict path-traversal rejection.
  - Pure-Rust zero-LLM, zero-regex line-FSM synthesizer (`context_tiers.rs`) projects any `zenko://` node or local Markdown file into **L0 Abstract** (~60-100 tokens), **L1 Overview** (~400-800 tokens: headings, lead points, `[[wikilinks]]`/`zenko://` references, child entries & cross-store relations), or **L2 Full Detail**.
- **Best-First Hierarchical Scoped Retriever (`crates/zenko-memory/src/context_fs.rs`):**
  - `BinaryHeap`-driven directory-first retrieval scoring store L0 indexes with hybrid lexical + 4-bit TurboQuant cosine, propagating parent-to-child scores via $(1 - \alpha)\cdot\text{local} + \alpha\cdot\text{parent}$ (`CONTEXT_RETRIEVE_ALPHA`), boosting 1-hop cross-store relation neighbors (`CONTEXT_RETRIEVE_RELATION_BOOST`), and returning an observable `RetrievalTrajectoryStep` & `pruned_scopes` receipt.
- **Cross-Store Relation Graph, Troubleshooting `Case` Kind & In-Place Consolidation (`crates/zenko-memory/src/sqlite/context_graph.rs`):**
  - Added SQLite `context_relations` table (`DerivedFrom`, `Implements`, `Cites`, `Supersedes`, `Contradicts`, `AppliesTo`, `RelatedTo`) linking URIs across memories, skills, project brain, hub wiki, research dossiers, OKF concepts, and sessions.
  - Added `MemoryKind::Case` (`Symptom -> Root Cause -> Verified Fix`, 90-day half-life) and deterministic Union-Find in-place memory consolidation (`consolidate_memories_in_place`) merging near-duplicate entries within `(scope, kind)` buckets via SimHash64 Hamming + shingle Jaccard while syncing FTS5/TurboQuant vectors and recording `Supersedes` edges.
- **Native Tool, Orchestrator & Dream Wiring (`crates/zenko-tools/src/{fs_tools,memory_cron}.rs`, `crates/zenko-runtime/src/{orchestrator/recon,runtime/turn,dream,policy}.rs`, `crates/zenko-memory/src/snapshot.rs`):**
  - `read_file` and `list_dir` natively resolve `zenko://...` URIs and `mode="l0"|"l1"|"l2"` (including local workspace Markdown files).
  - `memory_tool` adds `browse`, `retrieve` (`quick`/`deep`), `relations`, `link`, `unlink`, `consolidate` (dry-run permitted in Plan Mode), `kind="case"`, and automatic `DerivedFrom` session edges on `add_entry`.
  - Orchestrator `run_parallel_recon` and root-turn Tier-3 `<recalled_context>` automatically run zero-LLM hierarchical retrieval whenever relevant (zero `/commands`, protected by `MEMORY_INJECTION_BLOCKED_TAGS`); Tier-1 `<environment>` publishes `CONTEXT_FS_ENVIRONMENT_POLICY`.
  - Dream Stage-0 runs deterministic in-place memory consolidation, prompts for `case` extraction, and auto-links `DerivedFrom` session provenance edges for memories, proposed skills, and consolidated research dossiers.
- **WebUI Context Explorer & Consolidation Controls (`crates/zenko-webui/src/{lib,api/memory_skills_automation}.rs`, `webui/src/components/views/MemoryView.tsx`, `webui/src/lib/types.ts`):**
  - Added `GET /api/context/browse`, `GET /api/context/retrieve`, `GET /api/context/relations`, and `POST /api/memory/consolidate`.
  - Added a strict 60/30/10 **Consolidate** action and interactive **Unified Context (`zenko://`)** explorer in `MemoryView` with scope pills, `quick`/`deep` toggle, L0/L1/L2 tier switcher, relation chips, and observable retrieval trajectory display.

## [0.0.98] - 2026-12-03

Closed the self-improvement feedback loop across Zenko's Skills Engine, Dream Consolidation, and Token Economy Micro-Skills — adding zero-LLM skill telemetry, deterministic quality & trigger-collision linting, reviewable Dream skill-patch proposals, broadened flag/tool micro-skill mining, and WebUI visibility.

### Added
- **Closed-Loop Zero-LLM Skill Telemetry (`crates/zenko-memory/src/sqlite/skills.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added SQLite `skill_telemetry` tracking `recommended_count`, `loaded_count`, `turns_succeeded`, `turns_with_retries`, `total_tool_errors`, derived `adoption_rate`, `friction_rate`, and deterministic `SkillHealthStatus` (`healthy` | `low_adoption` | `high_friction` | `unused`) automatically at the end of every root turn.
  - Emits compact `NOTE_KIND_FRICTION_SIGNAL` session notes when a turn recovers after repeated tool errors (`>= 3` errors across `>= 5` tool calls) so Dream immediately surfaces high-value recovery lessons.
- **Deterministic Quality & Trigger-Collision Linter (`crates/zenko-memory/src/skill_lint.rs`, `crates/zenko-tools/src/context_tools.rs`):**
  - Pure zero-regex linter detecting missing/generic triggers, cross-skill trigger collisions (exact or Jaccard token overlap `>= 75%`), unknown `allowed_tools` checked against the live `ToolRegistry`, token bloat (`> 1500` tokens), description length hygiene, and blocked prompt-injection markup.
  - Runs automatically on `skill_manage(action="create"|"patch")` (attaching advisory `lint_warnings` to `SkillCrudRecord` and the turn-end WebUI popover) and adds read-only `skill_manage(action="lint")` (permitted in Plan Mode).
- **Reviewable Dream Skill-Patch Proposals (`crates/zenko-runtime/src/dream.rs`, `crates/zenko-memory/src/sqlite/skills.rs`, `crates/zenko-runtime/src/runtime/mod.rs`):**
  - Feeds `<skill_health_telemetry>` and `<underperforming_skill_excerpts>` into Dream Stage-1 and adds `proposed_skill_patches` (validated deterministically via `SnapshotManager::preview_skill_patch` for unique `old_text` match + unified diff) staged safely in SQLite `skill_patch_proposals` without mutating active skills until operator approval.
  - Gates newly Dream-proposed skills against lint errors before persisting.
- **Broadened Zero-LLM Micro-Skills (`crates/zenko-runtime/src/economy/{micro_skills,mod}.rs`):**
  - Extended shell micro-skill mining to capture **flag-delta retries** (`cargo test` -> `cargo test --workspace --offline`) alongside command-head swaps.
  - Added non-shell **`tool -> error -> recovery_tool`** mining (`ToolTraceEntry`, e.g. `web_fetch` 403/JS-wall -> `zbrowser(open)`) sharing the same cross-session corroboration, hit-rate, and 1-strike contradiction retirement pipeline.
- **Skill Health & Patch Proposal APIs + WebUI Controls (`crates/zenko-webui/src/api/memory_skills_automation.rs`, `crates/zenko-runtime/src/runtime/ipc.rs`, `webui/src/components/views/MemoryView.tsx`, `webui/src/components/chat/SkillCrudMenuButton.tsx`):**
  - Added `GET /api/skills/health`, `POST /api/skills/patches/{id}/apply`, `POST /api/skills/patches/{id}/dismiss`, and matching IPC methods (`skill_health`, `skill_patch_apply`, `skill_patch_dismiss`).
  - Added a strict 60/30/10 **Pending Skill Patch Proposals** review panel (inline Diff, 1-click Apply/Dismiss) plus per-skill telemetry & expandable lint notes in `MemoryView`, and inline `lint_warnings` in the turn-end `SkillCrudMenuButton` popover.

## [0.0.97] - 2026-12-03

Unified and hardened Zenko's core Skills Engine (built-in overrides, workspace trust/sanitization boundary, Tier-2 catalog token cap, recursive subfile discovery, live `allowed_tools` deferred activation, and KV-cache-safe mid-session sync) and added an interactive turn-end **Skill Changes** badge & review popover in WebUI right alongside Checkpoints.

### Added
- **Turn-End Skill CRUD Badge & Interactive Review Popover (`webui/src/components/chat/SkillCrudMenuButton.tsx`, `webui/src/components/chat/ChatStream.tsx`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Persists structured `SkillCrudRecord` operations as `EventKind::SystemNote` (`NOTE_KIND_SKILL_CRUD = "skill_crud"`) on the active session branch whenever `skill_manage` (direct or via `invoke_tool`) creates, patches, toggles, updates subfiles, rolls back, or deletes a skill — plus graceful fallback extraction for older turns.
  - Renders a compact, theme-native 60/30/10 **Skill Changes** button beside `CheckpointMenuButton` at the end of assistant turns (`Skills · N` or `N draft` in `var(--accent)` when drafts await approval).
  - Interactive popover lets operators inspect unified diffs or live skill content, 1-click **Approve** drafts, **Toggle** active skills on/off, **Undo / Restore** via `.history/` snapshot ID, or **Delete** directly from chat — synced live on WebSocket `skill_updated` events.
- **Built-in Skill Toggle Overrides & Source Attribution (`crates/zenko-memory/src/snapshot.rs`, `crates/zenko-core/src/types.rs`):**
  - Added `SkillSource` (`builtin` | `global` | `workspace`) to `SkillDoc` across Rust, CLI, IPC, MCP, and WebUI (`MemoryView`).
  - Added atomic `~/.zenko/skills/.overrides.json` persistence so compiled-in built-in skills can be cleanly disabled/re-enabled via `toggle_skill` without duplicating markdown files, while blocking accidental deletion of pure built-ins.
- **Workspace Skill Trust & Sanitization Boundary (`crates/zenko-core/src/config.rs`, `crates/zenko-core/src/constants.rs`, `crates/zenko-memory/src/snapshot.rs`):**
  - Added `WorkspaceSkillPolicy` (`sanitized` default | `draft` | `disabled`), `allow_workspace_overrides` (default `false` — prevents untrusted repos from hijacking built-in or global skills by slug), and `catalog_max_tokens` (default `2_400` tokens) to `SkillsConfig`.
  - Scrubs secrets and internal XML control tags (`available_skills`, `recommended_skills`, `environment`, `repo_micro_skills`, `system_reminder`, etc.) on workspace skill & subfile reads.
- **Live `allowed_tools` Auto-Activation & Zero-Cache-Break Skill Sync (`crates/zenko-tools/src/context_tools.rs`, `crates/zenko-runtime/src/tool_router.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`):**
  - `skill_view(slug)` now surfaces `Recommended tools:` and emits `allowed_tools` metadata; `tool_router` automatically activates permitted deferred tools for that session (strictly honoring role/Plan Mode permissions and `freeze_tool_schemas`) and persists `NOTE_KIND_DEFERRED_TOOLS`.
  - Added `AgentRuntime::notify_skill_updated` across `tool_router`, `dream`, `ipc`, `webui`, and `telegram` to broadcast a non-cache-breaking Tier-3 `<memory_delta>`, while Turn-N `<recommended_skills>` matches live workspace skills so newly approved skills appear immediately without invalidating frozen Tier-1/Tier-2 prefixes.

### Fixed
- **Deduplicated Overlapping Default Skills (`crates/zenko-core/src/registry.rs`, `crates/zenko-memory/src/builtin_skills.rs`, `crates/zenko-memory/src/snapshot.rs`):** Merged unique `design-taste-frontend` and `zbrowser-automation` guidance into compiled-in `frontend-taste` and `browser-automation-core`, removed the duplicate templates from `DEFAULT_SKILL_TEMPLATES`, and added `SUPERSEDED_SKILL_TEMPLATES` deduplication for unmodified legacy disk copies (preserving customized user copies).
- **Case-Insensitive Slug Merging, Workspace-Aware `skill_manage`, and Deep Subfile Discovery:** Normalized disk skill slugs to lowercase in `scan_skills_dir`, wired `ctx.workspace_dir` override into `SkillManageTool`, and replaced depth-2 subfile listing with a bounded iterative stack walker (`SKILL_SUBFILE_MAX_DEPTH = 6`, `SKILL_SUBFILE_MAX_COUNT = 128`) with canonical symlink-jail containment.

## [0.0.96] - 2026-12-03

Added zero-browser, zero-key social post/thread fast-paths and full-DOM `detailed` Markdown extraction directly inside Zenko's existing `web_fetch` and `zsearch` tools (synthesized from `supermemoryai/markdowner` without adding redundant tools or CLI bloat; 100% pure Rust, zero hardcoding, zero regex, zero `.unwrap()` in production paths).

### Added
- **Zero-Browser X/Twitter & Bluesky Thread Fast-Path (`crates/zenko-tools/src/social_fastpath.rs`, `crates/zenko-core/src/constants.rs`):**
  - **`x.com` / `twitter.com` status URLs**: Extracts full posts, Note Tweets, X Articles, quoted posts, polls, media alt-text, and engagement metrics (`♥ · ↻ · 💬 · 🔖 · 👁`) via FxTwitter JSON with an automatic fallback to Twitter's CDN Syndication API powered by a pure mathematical base-36 `PI` token algorithm (`compute_x_syndication_token`, zero hardcoded static token).
  - **`bsky.app` post URLs**: Resolves handle-to-DID (`com.atproto.identity.resolveHandle`) and fetches chronological parent thread context, focal post embeds/quotes/alt-text, and top replies (`app.bsky.feed.getPostThread`) at 0 MB browser RAM.
  - Wired into **both** `web_fetch` (with unified `fast_path_label` caching and `[x/twitter fast-path]` / `[bluesky fast-path]` receipts) and `zsearch` `extract.rs` (`read_top > 0` now extracts full Bluesky and X threads directly into SQLite FTS5 without hitting JS walls or launching `zenko-webkit`).
- **Full-DOM `detailed` Mode on `web_fetch` (`crates/zenko-tools/src/web.rs`):**
  - Added optional `detailed: bool` (default `false`) converting the full cleaned HTML DOM to Markdown (skipping only `<script>/<style>/<noscript>/<svg>/<template>`) without Readability main-article cropping, preserving sidebars, pricing tables, and navigation when needed.

## [0.0.95] - 2026-12-02

Real-world live audit & algorithmic hardening across `zsearch`, `zcrawl`, `web_fetch`, `research_vault`, and `zbrowser` / `zenko-webkit` — zero hardcoding, zero regex, zero `if/else` ladders, all constants centralized in `zenko-core`.

### Fixed
- **Zero-Key Community, Media & Academic Connectors (`crates/zenko-tools/src/zsearch/{connectors,extract}.rs`, `crates/zenko-core/src/constants.rs`):**
  - **`youtube` search & captions**: Switched primary YouTube search to zero-key InnerTube `POST /youtubei/v1/search?prettyPrint=false` (with 2 MB HTML balanced-brace fallback) and added deterministic zero-regex `parse_relative_time_to_iso_date` (`"2 weeks ago"` → `YYYY-MM-DD`). Upgraded `fetch_youtube_captions` to query InnerTube `POST /youtubei/v1/player` (`WEB` client) for clean XML captions and `videoDetails` fallback instead of truncated watch HTML.
  - **`bluesky`**: Switched primary ATProto endpoint to uncached `api.bsky.app/xrpc/app.bsky.feed.searchPosts` (resolving `public.api.bsky.app` unauthenticated 403s) with `public.api.bsky.app` and `site:bsky.app/profile` fallbacks.
  - **`reddit`**: Added fast-timeout direct JSON → automatic zero-key domain-scoped web fallback (`site:reddit.com` via Bing/DDG with recency relaxation and `r/<subreddit>` path extraction) so blocked/datacenter IPs never stall on Reddit `403`.
  - **`huggingface_papers`**: Added reusable deterministic byte-level streaming FSM `parse_json_array_prefix_items` so >512 KB responses truncated at `WEB_SEARCH_MAX_BYTES` cleanly parse leading complete JSON objects instead of failing with EOF errors.
  - **`hackernews`**: Enforced Algolia `numericFilters=created_at_i>{cutoff}` via declarative `ZSEARCH_RECENCY_WINDOW_SECS` so `recency="day"|"week"|"month"|"year"` never leaks multi-year-old threads.
  - **`polymarket`**: Filtered closed/resolved markets by default (unless historical query cues are present) and applied a deterministic multi-token lexical relevance gate so single-token collisions (e.g. `"Rust"` → `"Kamala Rust Belt"`) are rejected.
- **Authority Ranking, Peer Discovery, Site Map Scoping & Fetch Hygiene (`crates/zenko-tools/src/zsearch/{fusion,mod}.rs`, `crates/zenko-tools/src/{zcrawl/mod,web,research_vault_tool}.rs`):**
  - Split `source_tier="primary"` into declarative `AuthorityClass` tiers (`OfficialDocs` `1.75×` vs `CodeRegistry` `1.25×` with `★0..4` GitHub penalty `0.55×`, and `BlogFarm` `0.40×`) and excluded pure social/community engines (`ZSEARCH_PRIMARY_EXCLUDED_ENGINES`) from `primary` tier so official docs (`docs.rs`, `tokio.rs`, `doc.rust-lang.org`) consistently rank above 0-star hobby repos.
  - Upgraded `similar_to_url` to sublinear TF-saturated positional keyword extraction (`extract_distinctive_topic_keywords`: `zone_weight * (1 + ln(tf))`, stripping seed host/path identity slugs and boilerplate stopwords) so peer discovery finds real alternatives instead of hosted mirrors of the seed library.
  - Scoped `zcrawl(mode="map")` on multi-project hosts (e.g. `docs.rs/<crate>/...`) to filter unrelated global `/sitemap.xml` entries when subpath-matching URLs exist.
  - Guarded `web_fetch` `zbrowser` SPA fallback with `entry.status_code < 400` so HTTP 404/410/500 pages never waste 3s launching headless WebKit.
  - Surfaced `failed_engines` telemetry even when `zsearch` returns zero results, and formatted `research_vault(action="watch")` timestamps cleanly to seconds.
- **Headless `zenko-webkit` Exact Viewport Resizing & Live `resource_policy` Wiring (`crates/zenko-webkit/src/{engine,ffi}.rs`, `crates/zenko-browser/src/{backend,webkit,lib}.rs`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-memory/src/builtin_skills.rs`):**
  - Fixed GTK3/`GtkOffscreenWindow` viewport shrinking/growing by clearing rigid minimum size requests (`gtk_widget_set_size_request(..., -1, -1)`) before applying target `w×h`, calling `gtk_widget_queue_resize`, pumping pending GTK layout iterations, restoring default viewport on `emulate(reset=true)`, and spawning headless Xvfb at `>= 1920×1200` (`taste_responsive` now measures exact `1440×900`, `1024×768`, `768×1024`, `390×844` viewports).
  - Wired `resource_policy` end-to-end across `zbrowser(action="open")`, `BrowserBackend::set_resource_policy`, and `zenko-webkit` `"set_resource_policy"` RPC (dynamically detaching C++ `headless_asset_filter` and toggling MSE/WebAudio/image settings on `full_render`), plus added post-click navigation settle (`wait_settle_and_url`) in `click_compositor` and documented `gui`/`cdp` media guidance in `browser-automation-core`.

## [0.0.94] - 2026-12-02

Upgraded Zenko's native Rust research engine and compiled-in skills with the highest-leverage capabilities synthesized from `KnockOutEZ/wigolo`, `mvanhorn/last30days-skill`, `mattpocock/skills`, `firecrawl/skills`, `firecrawl/firecrawl-workflows`, `tavily-ai/skills`, `lllllllama/rigorpilot-skills`, `warpdotdev/common-skills`, and `affaan-m/ECC` (100% pure Rust + `rustls`, zero Node.js/Python at runtime, zero `.unwrap()` in production paths).

### Added
- **4 New Zero-Key Community & Media Connectors in `zsearch` (`crates/zenko-tools/src/zsearch/connectors.rs`, `crates/zenko-core/src/{constants,registry}.rs`):**
  - **`reddit`**: Public Reddit JSON search (`t=day|week|month|year`, returning subreddit + `▲score` + `💬comments` + excerpt).
  - **`bluesky`**: Public ATProto AppView post search (`public.api.bsky.app`, zero auth, returning `♥likes · ↻reposts · 💬replies`).
  - **`polymarket`**: Public Gamma search (`gamma-api.polymarket.com`, returning live outcome probabilities & market volume).
  - **`youtube`**: Zero-regex balanced-brace `ytInitialData` native YouTube search returning `youtube.com/watch?v=...` URLs (which automatically reuse Zenko's native XML caption transcript extractor when `read_top > 0`, making `category="videos"` fully native with zero `yt-dlp`).
- **Source-Tier Authority, Depth Presets, `similar_to_url` Discovery & Honest Evidence Telemetry (`crates/zenko-tools/src/zsearch/{mod,fusion}.rs`, `crates/zenko-core/src/types.rs`):**
  - Added `source_tier="all"|"primary"|"community"|"academic"` (`primary` boosts official docs/specs/repos/`.gov`/`.edu` and demotes secondary blog farms; `community` fans out to `reddit`, `hackernews`, `bluesky`, `youtube`, `polymarket`; `academic` routes to `arxiv`, `openalex`, `semantic_scholar`, `huggingface_papers`, `pubmed`, `crossref`).
  - Added `depth="quick"|"standard"|"deep"` presets (`quick` = 3 engines / no read_top; `deep` = max engines + automatic `read_top=2`).
  - Added Wigolo-style `similar_to_url` peer discovery (extracts conceptual tokens from a seed URL or local FTS5 cache and searches external peers excluding the seed host).
  - Added transparent evidence telemetry to every `zsearch` response (`unique_domains`, honest `failed_engines` degradation list, and `thin_evidence` warning when `< 2` independent domains corroborate results).
- **Fast Site Topology Mapper (`zcrawl(mode="map")`) (`crates/zenko-tools/src/zcrawl/mod.rs`):**
  - Added Firecrawl-style `mode="map"` (`map_limit` up to 500) discovering and ranking site URLs from `robots.txt` Sitemaps + `/sitemap.xml` (including nested indexes) + root HTML links in ~1s without downloading full page bodies.
- **Standalone Page Change Diff & Persistent URL Watch (`research_vault(action="diff"|"watch")`) (`crates/zenko-tools/src/research_vault_tool.rs`, `crates/zenko-core/src/types.rs`):**
  - Added one-call `action="diff"` and `action="watch"` (`watch_op="add"|"check"|"list"|"remove"`) with optional CSS `selector` scoping via `zcrawl::dom`, backed by SQLite `kv_state` SHA-256 + `compute_chunk_delta` snapshots (zero new DB migrations, zero extra idle RAM).
- **6 New Compiled-In Native Research & Engineering `.md` Skills (`crates/zenko-memory/src/builtin_skills.rs`):**
  - Added `primary-source-research`, `last30days-pulse`, `deep-research-dossier`, `research-repro-rigor`, `site-design-extract`, and `skill-doctor` (10 total compiled-in skills, 0ms load, cleanly overridable in `~/.zenko/skills/` or `.zenko/skills/`).

## [0.0.93] - 2026-12-02

Fixed the WebKit YouTube mid-stream `"Something went wrong"` playback failure, idle GUI window hibernation, `zsearch`/`web_fetch`/vault-recall noise, `memory_tool`/`tool_search` ergonomics, and `zbrowser` timeout/limit/locator bugs uncovered in live test sessions (`01M8VGJ9KXC72RD61A5KPDAF1K`, `01M8VGRZ2E3WTXVMK22R3DDFCN`).

### Fixed
- **Zenko Browser (`zenko-webkit`) YouTube Mid-Stream `"Something went wrong"` Playback Failure (`crates/zenko-webkit/src/{content_filter,engine,ffi}.rs`, `crates/zenko-browser/src/{bridge.js,lib.rs}`, `crates/zenko-core/src/constants.rs`):**
  - Exempted YouTube origins (`*youtube.com`, `*youtu.be`, `*youtube-nocookie.com`) via native WebKit `unless-domain` triggers on YouTube-sensitive Google ad/measurement & cosmetic filter rules so YouTube's anti-adblock checks no longer kill video playback after 1–3 minutes while keeping full C++ tracker/ad blocking across all other sites.
  - Stopped injecting Chromium-only `window.chrome` / Chrome PDF plugin spoofs on Safari/WebKit user agents (which broke YouTube's player feature detection and BotGuard integrity checks), updated `ZBROWSER_WEBKIT_DEFAULT_USER_AGENT` to `Version/18.3 Safari/605.1.15`, and fixed the `bridge.js` version guard (`__v === 16`).
  - Stopped falsely blocking `vp9`/`vp09`/HD/60fps queries in `MediaSource.isTypeSupported` (blocking only heavy unaccelerated `av01`/`hev1`/`hvc1`/`smpte2084`) so YouTube adaptive/SABR stream & ad transitions never abort MSE playback.
  - Raised GUI WebKit memory-pressure headroom (`ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB = 2560`, `conservative = 0.82`, `strict = 0.94`, `poll = 15s`, GUI `JSC_forceRAMSize = 512 MiB`) and enabled `WEBKIT_CACHE_MODEL_WEB_BROWSER` in GUI mode so WebKit doesn't evict live MSE `SourceBuffer`s mid-video (headless stays ultra-lean at 384 MB / `DOCUMENT_VIEWER`).
  - Prevented `BrowserManager`'s idle reaper from closing visible GUI windows while a tab is actively playing audio or in human takeover mode.
- **Search Precision, Google News `read_top`, Soft-Block `web_fetch`, & Ephemeral Vault Recall (`crates/zenko-tools/src/{zsearch/{fusion,connectors,mod},web}.rs`, `crates/zenko-memory/src/sqlite/web_research.rs`):**
  - Upgraded `zsearch` decoy filtering to exact word-boundary token matching (preventing `"net"` from matching `"Internet"` on Zhihu spam), rejected zero-overlap `yahoo_finance` mismatches & non-matching-script spam, and added a deterministic lexical-relevance multiplier in RRF so single-word coincidences (`Greg - Wikipedia`, `Maya Angelou`) cannot outrank multi-term matches.
  - Disabled `enableFuzzyQuery` on `YahooFinanceConnector` (eliminating `"Warren"` -> `"Warrior Met Coal"`) and stripped editorial/news filler tokens (`ZSEARCH_ENCYCLOPEDIA_STOPWORDS`) on `WikipediaConnector`.
  - Filtered opaque `news.google.com/rss/articles/` redirect shells out of `zsearch(read_top=...)` so every fetch reads a real publisher article.
  - Detected HTTP 200 WAF/CDN soft-block walls (`errors.edgesuite.net` Akamai Access Denied, Cloudflare `Just a moment...`) in `web_fetch` so they are never cached and surface cleanly as errors.
  - Added lexical-overlap gating to `recall_web_research` relaxed-OR tier so off-topic ephemeral web-cache chunks no longer leak into `research_vault(action="recall")`.
- **`memory_tool`, `tool_search`, & `zbrowser` Tool Ergonomics (`crates/zenko-tools/src/{coerce,memory_cron,browser_tool}.rs`, `crates/zenko-browser/src/{axtree,cdp,lib,bridge.js}`):**
  - Updated `format_compact_schema_hint` to display up to 20 enum values on required parameters (`action*`) so `tool_search(names=["memory_tool"])` exposes every valid action directly.
  - Added natural `memory_tool` action aliases (`list`/`list_entries` -> `search`, `add`/`save`/`remember` -> `add_entry`, `update`/`edit` -> `update_entry`, `delete`/`remove` -> `delete_entry`) plus valid-action hints on unknown actions.
  - Wired `timeout_ms` through `zbrowser(action="eval_js")` (clamped up to `180s` across `BrowserManager` and `CdpRpc`), wired `limit` through `zbrowser(action="tree")` (both `axtree=true` and DOM tree), and added automatic live-DOM snapshot refresh + tokenized name matching in `bridge.js` `resolveElement` for dynamically mounted SPA controls.

## [0.0.92] - 2026-12-02

Integrated the highest-value native browser capabilities and compiled-in skills inspired by `vercel-labs/agent-browser`, `nhrbuilds/flashbrowse`, `browser-act/skills`, and `leonxlnx/taste-skill` directly into pure Rust (zero Node.js / zero Python at runtime, zero `.unwrap()` in production paths).

### Added
- **Native API Flow Discovery & Direct-HTTP Replay (`crates/zenko-browser/src/{flow,lib}.rs`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-core/src/{constants,types}.rs`):**
  - Added `zbrowser(action="flow", flow_op="discover"|"save"|"list"|"replay")` powered by pure-Rust `zenko-browser::flow`.
  - Automatically filters telemetry/analytics beacons & static assets, classifies and strips all credential/tracing headers (`Authorization`, `*token*`, `*csrf*`, `Cookie`, `traceparent`, etc. — zero secrets saved to disk), parameterizes query strings into `{{param}}` slots saved under jailed `hub:artifacts/flows/<slug>.json`, and replays saved flows over SSRF-safe `rustls` direct HTTP at `0 MB` browser RAM (with optional in-memory `use_cookies=true` matching-origin cookie forwarding).
- **Strict Click Actionability & Occlusion Guard + Semantic Locators (`crates/zenko-browser/src/{bridge.js,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Upgraded `bridge.js` to v15 (`ZBROWSER_BRIDGE_VERSION = 15`): clicks now verify visibility, enabled state, and Shadow-DOM-piercing `deepElementFromPoint` occlusion before firing — refusing occluded/hidden/disabled clicks with exact blocker diagnostics (`Click intercepted by <selector>`) instead of reporting false success (with explicit `force=true` override).
  - Added semantic locator targeting (`role`, `name`, `placeholder`, `exact`) across `click`, `hover`, `type`, `select`, and `inspect`.
- **4-Breakpoint Frontend Taste & Visual Finish Gate (`crates/zenko-browser/src/{bridge.js,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Added `zbrowser(action="inspect", audit=true, audit_mode="taste"|"taste_responsive")` checking empty visual grounds (broken `<img>`, empty `<svg>`), left/right content-edge symmetry, hero above-the-fold presence, awkward second-section heading peek, body typography floor, dead `#` links, horizontal overflow, and WCAG 2.1 AA contrast across `1440x900`, `1024x768`, `768x1024`, and `390x844` viewports (auto-restoring the viewport afterwards).
- **Live `ResourcePolicy` & Enhanced AXTree Compression (`crates/zenko-browser/src/{axtree,lib}.rs`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Added live `zbrowser(action="emulate", resource_policy="agent_default"|"text_only"|"full_render")` network diets for ultra-low-RAM browsing vs faithful screenshot/visual auditing.
  - Hardened `compress_ax_tree` against duplicate Chromium `InlineTextBox` nodeIds, preserved distinct visible `StaticText` copy, and added `(required)`, `(readonly)`, `(focused)`, and `(invalid)` AX state badges.
- **4 Compiled-In Native Zenko Skills (`crates/zenko-memory/src/{builtin_skills,snapshot,lib}.rs`, `crates/zenko-core/src/types.rs`, `webui/src/lib/types.ts`):**
  - Added `SkillAuthor::Builtin` and embedded `frontend-taste`, `web-skill-forge`, `browser-automation-core`, and `browser-qa-dogfood` directly into Zenko (`0ms` load, auto-surfaced in `<available_skills>`, `skill_view`, CLI, and WebUI; cleanly overridable by local skills in `~/.zenko/skills/` or `.zenko/skills/`).

## [0.0.91] - 2026-12-02

Fixed the remaining search-routing, research-persistence, batch-error, and event-hygiene bugs caught in live session testing (`01M8V7RRG6QWSW0AP1W2EEMEYV`).

### Fixed
- **Academic-Override Category Routing for AI Agent & Coding Queries (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/zsearch/mod.rs`):**
  - Moved `"agent"` and `"llm"` out of `Science.signal_terms` into `It.signal_terms` alongside coding/leaderboard/agent software signals (`coding`, `leaderboard`, `swe-bench`, `openhands`, `aider`, `cline`, `opencode`, `goose`, `codex`, `langgraph`, `crewai`, `autogen`, `ollama`, `vllm`), and added declarative `ZSEARCH_ACADEMIC_OVERRIDE_TERMS` (`arxiv`, `paper`, `preprint`, `doi`, `pubmed`, `journal`, `theorem`, `citation`, weight `5`) so `"open source coding agent SWE-bench leaderboard"` routes cleanly to `it` while `"llm agent paper 2026"` still routes to `science`.
- **ZPowers Plan-First Gate Exemption for Knowledge Vault Persistence (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Added declarative `ZPOWERS_KNOWLEDGE_EXEMPT_TOOLS` (`research_vault`, `memory_tool`, `project_brain`, `knowledge_catalog`) and exempted non-code knowledge persistence (including via `invoke_tool` and `batch_tools`) from ZPowers' coding plan-first gate while keeping workspace code edits strictly gated and `PermissionMode::Plan` read-only protection intact.
- **`web_fetch` HTTP `>= 400` Error Surfacing & `batch_tools` `contains:` Diagnostics (`crates/zenko-tools/src/{web,batch}.rs`):**
  - Updated `web_fetch` to return `ToolOutput::err(...)` for HTTP `>= 400` responses (such as GitHub `HTTP 403` rate limits) so `batch_tools` counts and surfaces upstream errors instead of reporting `10/10 ok` with blank lines.
  - Updated `batch_tools` `extract="contains:<needle>"` to emit a concise `[extract contains:... matched 0 lines; head: ...]` diagnostic when a non-empty payload has zero matches instead of silent blank output.
- **Deduplicated `deferred_tools_activated` Notes & Optional `GITHUB_TOKEN` Auth (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/zsearch/{connectors,mod}.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Tracked session-persisted deferred tool activations across turns in `turn.rs` so calling `invoke_tool(tool="web_fetch")` repeatedly never appends duplicate `deferred_tools_activated` system notes.
  - Added optional `GITHUB_TOKEN` (`VAULT_KEY_GITHUB_TOKEN` / `GITHUB_TOKEN` / `GH_TOKEN`) Bearer auth header in `GitHubConnector` to prevent unauthenticated IP rate-limit 403s when configured.

## [0.0.90] - 2026-12-02

Fixed the real-world research & chat-badge regressions caught in live session testing (`zsearch` anti-bot decoy poisoning, GitHub/HN multi-word query failures, `science` misrouting, RRF engine monopoly, Research Vault off-topic recall leaks, and noisy WebUI vault badges).

### Fixed
- **Research Vault Recall Precision & Inline `zsearch` Filtering (`crates/zenko-core/src/constants.rs`, `crates/zenko-memory/src/sqlite/research_vault.rs`, `crates/zenko-tools/src/zsearch/mod.rs`):**
  - Added meaningful-term lexical overlap gating (`RESEARCH_VAULT_RECALL_STOPWORDS`, plural/inflection matching without false stems like `engine` -> `engineer`) and a real TurboQuant semantic cosine floor (`RESEARCH_VAULT_RECALL_MIN_COSINE = 0.48`) to `recall_research_vault`, calibrating RRF scores against actual relevance instead of normalizing weak single-word FTS5 `OR` / low-cosine noise to `1.0`.
  - Applied strict lexical + score floors (`RESEARCH_VAULT_RECALL_MIN_SCORE = 0.38`, `RESEARCH_VAULT_STANDALONE_MIN_SCORE = 0.56`) and restricted `zsearch`'s inline `recall_vault_inline` banner strictly to curated topic dossiers (`!topic_id.is_empty() && score >= RESEARCH_VAULT_INLINE_MIN_SCORE`), preventing unrelated dossiers (`hermes-agent`, `nvda-stock`) and unlinked `source:<domain>` pages from leaking into unrelated searches.
- **WebUI Vault Chat Badges (`webui/src/lib/elements.ts`):**
  - Excluded unlinked `source:<domain>` pseudo-slugs from `extractRecallHitSlugs`.
  - Updated `extractMemoryAndSkillChips` so speculative `research_vault(action="recall")` search-probe hits are skipped whenever the turn already opens or saves concrete dossiers (`get`/`upsert`/`update`/`patch`/`refresh`), and never fall through to emit raw query strings as vault badges.
- **Bing Web HTML `b_algo` Parser, `u=a1` Base64url Unwrapper & Anti-Bot Decoy Filter (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/zsearch/{xml_fsm,connectors,fusion,mod}.rs`):**
  - Replaced Bing's decoy-poisoned `format=rss` path in `bing_web` with a deterministic zero-regex Bing Web HTML `<li class="b_algo">` parser (`parse_bing_web_html`) using desktop Chrome headers (`ZSEARCH_WEB_HTML_USER_AGENT`) and zero-dependency base64url decoding (`decode_base64_url`) for `bing.com/ck/a?...&u=a1<b64url>` redirect URLs.
  - Added a query-aware `GeneralWeb` anti-bot decoy filter in `fuse_ranked_results` rejecting zero-overlap decoy pages (`WhatsApp`, `Instagram`, `Snapchat`) before RRF fusion, and computed `fused_engines` strictly from surviving post-filter results.
- **GitHub Comparison `OR` Query Builder, Hacker News `optionalWords`, Category Routing & RRF Balance (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/zsearch/connectors.rs`):**
  - Upgraded `GitHubConnector` to drop blind `sort=stars` (using GitHub's native best-match relevance) and added `build_github_search_query` to emit native GitHub `OR` queries for multi-entity comparisons (e.g. `SearXNG OR Meilisearch OR Typesense`, `Elasticsearch OR OpenSearch OR Vespa OR Solr`) instead of truncating to 4 generic words.
  - Upgraded `HackerNewsConnector` to pass Algolia `optionalWords` on multi-word (3+) natural-language queries so rich HN engineering threads surface instead of returning `0` hits.
  - Removed generic `"benchmark"` from `Science.signal_terms`, expanded `It.signal_terms` with core open-source/search/infra software terms, prioritized `bing_web` + `github` + `hackernews` at the head of `It.engines`, and tuned `ZSEARCH_RRF_K` (`60 -> 12`) + `ZSEARCH_CONSENSUS_BONUS` (`0.008 -> 0.035`) with balanced weights (`bing_web=1.25`, `github=1.18`, `hackernews=1.12`) so top results interleave cleanly across engines instead of letting one engine monopolize top-6.

## [0.0.89] - 2026-12-02

Upgraded Zenko's pure-Rust search & fetch stack (**`zsearch`**, **`zsearch_recall`**, **`web_fetch`**) with the strongest capabilities from `mcp-searxng`, `open-websearch`, and `duckduckgo-mcp-server` — expanding zero-key coverage to **23 native engines** (26 total), adding token-bucket rate limiting + `Retry-After` backoff, multi-replica SearXNG failover, `min_score` relevance filtering, live engine health telemetry, and paginated/section-aware `web_fetch` with a direct GitHub raw README fast-path.

### Added
- **4 Empirically Verified Zero-Key Search Connectors (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/zsearch/connectors.rs`):**
  - Added `ddg_instant` (DuckDuckGo Instant Answer JSON API — native Answers, Infoboxes, Official Website & Related Topics in ~120ms with zero SearXNG server), `openalex` (250M+ scientific works with citation counts & venues), `gitlab` (star-sorted public repositories), and `dockerhub` (official & community container images).
- **Per-Engine Token-Bucket Rate Limiter & `Retry-After` Cooldown (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/zsearch/{circuit,connectors,mod}.rs`):**
  - Declared per-engine `max_rpm` on `ZSearchEngineDescriptor` (`ZSEARCH_RATE_LIMIT_STRICT_RPM = 12` for DDG/Bing/GitHub/Semantic Scholar, `30` default, burst cap `3`).
  - Upgraded `CircuitBreakerTable` with zero-thread token-bucket pacing (`try_acquire_slot`) and HTTP `429`/`503`/DuckDuckGo `202` `Retry-After` header parsing (`record_rate_limit`) so bursts never trip IP blocks.
- **Multi-Replica SearXNG Failover, `min_score` Filtering & Live Engine Health Stats (`crates/zenko-tools/src/{lib.rs,zsearch/{connectors,mod}.rs}`):**
  - Updated `SearxngConnector` to split semicolon/comma-separated replica URLs in `searxng_url` with automatic failover.
  - Added normalized `min_score` (`0.0..=1.0`) relevance filtering on `zsearch` and wired live per-engine EMA latency, call/failure/rate-limit counts, and cooldown diagnostics into `zsearch_recall(action="stats")`.
- **Paginated, Section-Aware `web_fetch` & GitHub Raw README Fast-Path (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/web.rs`):**
  - Added `headings_only` (Markdown outline with char offsets ignoring fenced code blocks), `section` (extracts matched heading + nested subsections), and UTF-8-safe `start_char` pagination over the existing 15-min LRU cache (`0ms` cached reads).
  - Added automatic `https://github.com/<owner>/<repo>` -> `raw.githubusercontent.com/<owner>/<repo>/HEAD/README.md` fast-path (clean Markdown in ~150ms without GitHub HTML chrome).

## [0.0.88] - 2026-12-02

Upgraded **Zenko Browser (`bridge.js` v14, `zenko-browser`, `zenko-tools`)** to full **`alibaba/page-agent` parity** natively inside Rust — closing all 6 remaining DOM perception, rich-widget interaction, scrolling, and human-takeover gaps.

### Added
- **Dehydrated Semantic Page Tree, `*[N]` New-Element Diffs & Scrollable Container Map (`crates/zenko-browser/src/bridge.js`, `crates/zenko-core/src/constants.rs`):**
  - Upgraded `bridge.js` to v14 (`ZBROWSER_BRIDGE_VERSION = 14`): `pageAgentObserve` now builds a hierarchical dehydrated DOM tree (`buildDehydratedDomTree`) preserving semantic landmarks (`<nav>`, `<main>`, `<dialog>`, `<form>`, `<table>`, headings, and concise surrounding context text without duplicating interactive children), annotates newly appeared targets with `*[N]` (`new_refs`, `is_new`), previews native `<select>` options (`options=[...]`), and maps inner scrollable containers (`scrollable_containers` with `pixels_above`/`pixels_below`/`pixels_left`/`pixels_right`).
- **`cursor: pointer` Custom Widget Detection & 5-Point Hit-Test Occlusion Pruning (`crates/zenko-browser/src/bridge.js`):**
  - Added `isPointerClickable` with parent deduplication so React/Vue/Tailwind `<div>`/`<span>`/`<li>` cards and menu items styled with `cursor: pointer` are indexed cleanly once without spamming child spans.
  - Added `isTopElement` (5-point `deepElementFromPoint` piercing Shadow DOM + `<label>` containment) during `walkDom` and `buildDehydratedDomTree` so background buttons and scrollables hidden behind modals, dialogs, or overlays are pruned cleanly.
- **Horizontal Scrolling (`left` / `right`) & Custom ARIA Dropdown Selection (`crates/zenko-core/src/constants.rs`, `crates/zenko-browser/src/bridge.js`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Centralized `ZBROWSER_SCROLL_DIRECTIONS` (`down`, `up`, `top`, `bottom`, `left`, `right`) and upgraded `findScrollableContainer`/`scrollAction` for horizontal carousels, kanban boards, and wide tables (`scroll_x`, `pixels_left`, `pixels_right`, `at_right`), plus `scroll_horiz` step alias in `pageAgentAct`.
  - Upgraded `setNativeValue` for rich `contentEditable` editors (Lexical/ProseMirror/Slate/TipTap) using `Range` + `Selection` + `InputEvent('beforeinput')` + `document.execCommand('insertText')` with safe fallback.
  - Upgraded `selectAction` to handle custom ARIA `combobox`/`listbox`/`menu` dropdown triggers (auto-opens via `aria-controls`/`aria-owns` or global listbox/menu portals and selects matching options).
- **Enforced Human-Takeover (`Pause` / `Resume`) Gate & Lightweight `SimulatorMask` (`crates/zenko-core/src/constants.rs`, `crates/zenko-browser/src/{backend,webkit,lib,bridge.js}`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Centralized `ZBROWSER_PAGE_AGENT_OPS` (`observe`, `act`, `highlight`, `status`, `pause`, `resume`), added `BrowserBackend::is_human_takeover` / `set_human_takeover`, fixed non-forced `set_overlay` sync from clobbering in-page Pause clicks, and enforced pause gates across Rust compositor actions (`click_compositor`, `press_key`, `drag_drop`, `upload_file`, `move_cursor`, `page_agent(act)`) and `bridge.js` interactions.
  - Added a lightweight zero-blur `.zb-mask` input shield (`setSimulatorMask` + `withMaskPassThrough`) active only during GUI `pageAgentAct` sequences and always unlocked in `finally` or on Pause.

## [0.0.87] - 2026-12-02

Applied **Firefox**, **Helium**, and **Obscura**-inspired browser optimizations across `zenko-webkit`, `zenko-browser`, and the WebUI — cutting warm-cache heavy SPA navigation latency by **46%** (`9.2s -> 5.0s`), lowering `WebKitWebProcess` RAM further to **`482.3 MB` PSS** (`579.8 MB` total tree PSS, ~237 MB below `v0.0.85`), protecting audio-playing tabs from auto-unloading, and surfacing live physical RAM telemetry + 1-click memory trimming in Settings.

### Added
- **Persistent Pre-Compiled WebKit Content Filter Cache, Cosmetic Ad Hiding & Headless Asset Diet (`crates/zenko-core/src/constants.rs`, `crates/zenko-webkit/src/{ffi,content_filter,engine}.rs`):**
  - Replaced ephemeral `/tmp` filter compilation with a persistent FNV-1a versioned `WebKitUserContentFilterStore` in `<profile_dir>/webkit_filters/` (loads pre-compiled native C++ bytecode from disk via `webkit_user_content_filter_store_load` on startup so rules are active from request #1 with zero re-compile overhead).
  - Expanded `ZBROWSER_TRACKER_DOMAINS` to 81 telemetry/ad/tracking domains and added native WebKit C++ `css-display-none` cosmetic ad-slot hiding (`ZBROWSER_COSMETIC_AD_SELECTORS`) for zero-JS layout suppression (e.g. `ins.adsbygoogle`, `ytd-ad-slot-renderer`, promoted cards).
  - Added an Obscura-inspired headless C++ asset filter (`ZBROWSER_WEBKIT_HEADLESS_ASSET_FILTER_ID`, `ZBROWSER_WEBKIT_HEADLESS_BLOCKED_RESOURCE_TYPES`) blocking fonts & media (plus images when `block_images=true`) during headless scraping and automatically detaching it on `Headless -> GUI` reparenting so interactive GUI pages render fonts and video normally.
- **Audio-Safe Tab Unloading (`crates/zenko-core/src/types.rs`, `crates/zenko-webkit/src/{ffi,protocol,engine}.rs`, `crates/zenko-browser/src/lib.rs`):**
  - Bound `webkit_web_view_is_playing_audio` into `SidecarTab.playing_audio` -> `BrowserTabInfo.playing_audio` and updated `BrowserManager::suspend_stale_tabs_locked` to skip audio-playing background tabs (matching Firefox `about:unloads` priority).
- **Live Physical RAM Telemetry & 1-Click `Trim RAM` in WebUI (`crates/zenko-browser/src/{backend,webkit,lib}.rs`, `crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/lib/types.ts`, `webui/src/components/views/SetupView.tsx`):**
  - Added Linux `/proc/<pid>/smaps_rollup` PSS + renderer count measurement (`BrowserRuntimeStatus.pss_mb`, `renderer_count`) and `BrowserManager::trim_memory()` wired to `action: "trim_memory"` in `/api/browser/control`.
  - Displayed `{pss_mb} MB RAM · {renderer_count} proc` badge with themed `<ZenkoTooltip>` breakdown (PSS / RSS / renderers), `· audio` tab badges, and a 1-click **`Trim RAM`** button in Browser Settings.

### Improved
- **Lower-Overhead WebKit Defaults & Debounced GTK Title Updates (`crates/zenko-webkit/src/{ffi,engine}.rs`):**
  - Disabled speculative DNS prefetching, `<a ping>` hyperlink auditing, back/forward swipe gesture snapshots, and legacy offline appcache (`webkit_settings_set_enable_*`), and debounced redundant GTK tab/headerbar label updates in `on_view_title_changed`.
- **Firefox BiDi Low-RAM `user.js` & Helium/Chromium Linux GPU/Memory Flags (`crates/zenko-core/src/constants.rs`, `crates/zenko-browser/src/{bidi,cdp}.rs`):**
  - Added `ZBROWSER_FIREFOX_LOW_RAM_PREFS` in `bidi.rs` (capped content processes, disabled bfcache/telemetry/Pocket/speculative connections, enabled WebRender hardware compositing and `browser.tabs.unloadOnLowMemory`).
  - Added `ZBROWSER_CHROMIUM_GUI_GPU_FLAGS` for Linux GUI sessions in `cdp.rs` (Vulkan/VA-API/zero-copy raster) and enabled `HighEfficiencyModeAvailable` + `ThrottleDisplayNoneAndVisibilityHiddenCrossOriginIframes` in `ZBROWSER_LOW_RAM_FLAGS`.

## [0.0.86] - 2026-12-02

Slashed **Zenko Browser (`zenko-webkit` & `zenko-browser`)** renderer RAM consumption (`-155` to `-200 MB` PSS on heavy SPAs, `-204 MB` PSS / `-515 MB` RSS on suspended multi-tab sessions) and dropped idle GUI CPU to **`0.3%`** while keeping smooth **`~59 FPS`** scrolling and full WebKit Gigacage security.

### Improved
- **Bounded JSC JIT Pool & Compiler/GC Thread Diet (`crates/zenko-core/src/constants.rs`):**
  - Added `JSC_jitMemoryReservationSize=33554432` (32 MiB cap), `JSC_forceRAMSize=268435456`, `JSC_freeRetiredWasmCode=1`, `JSC_maxNumWasmFastMemories=0`, and single-threaded DFG/FTL/Wasm/GC workers to `ZBROWSER_WEBKIT_GUI_ENV` and `ZBROWSER_WEBKIT_RAM_DIET_ENV` — cutting `WebKitWebProcess` on YouTube Search from `769–816 MB` → `615.5 MB` PSS at `59.4 FPS` idle / `58.6 FPS` scroll (`0` jank).
  - Lowered `ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB` from `512` → `384 MiB` so leaving a heavy SPA for another origin reclaims renderer memory immediately.
- **Process-Terminating Background Tab Suspension & Stronger `trim_memory` (`crates/zenko-webkit/src/{ffi,engine}.rs`, `crates/zenko-browser/src/lib.rs`, `webui/src/components/views/SetupView.tsx`):**
  - Upgraded `suspend_tab` in `zenko-webkit` to call `webkit_web_view_terminate_web_process` after unloading to `about:blank`, reclaiming 100% of suspended background tabs' `WebKitWebProcess` RAM immediately (`3` tabs `507 MB` PSS / `1,127 MB` RSS → `1` tab `303 MB` PSS / `612 MB` RSS).
  - Upgraded `BrowserManager::spawn_idle_reaper` to an event-driven two-stage reaper that automatically suspends inactive background tabs after `tab_suspend_secs` (default tightened `120s` → `60s`) and hibernates the browser to `0 MB` after `idle_timeout_secs` (default tightened `300s` → `180s`), with matching defaults in `SetupView.tsx`.
  - Retained `WebKitWebsiteDataManager` on `EngineState` and wired `webkit_website_data_manager_clear(WEBKIT_WEBSITE_DATA_MEMORY_CACHE)` + in-page `trimMediaAndCaches()` into `clear_web_caches` / `trim_memory`.
- **Zero-Tick Idle BorderBeam (`crates/zenko-browser/src/bridge.js`, `crates/zenko-core/src/constants.rs`):**
  - Upgraded `bridge.js` to v13 (`ZBROWSER_BRIDGE_VERSION = 13`): automatically detaches BorderBeam & HUD dot CSS animations (`animation: none; will-change: auto` via `.zb-idle`) 4.5s after the last agent action while keeping the themed hairline frame visible, waking smoothly on the next action and dropping static-page idle CPU to **`0.3%`**.

## [0.0.85] - 2026-12-01

Fixed unthemed browser-native hover tooltips on Zenko chat provenance & token badges, and eliminated black screens, severe GUI lag, and defunct sidecar processes in **Zenko Browser (`zenko-webkit` & `zenko-browser`)** across both Headless and GUI modes (including in-place `Headless <-> GUI` reparenting).

### Fixed
- **Themed Hover Hints on Provenance Badges & Token Counters (`webui/src/components/chat/{ChatElements,ChatStream}.tsx`, `webui/src/components/assistant-ui/elements/memory-chips.tsx`):**
  - Replaced raw browser `title="..."` hover tooltips on `SkillAndMemoryBadges` (across all 6 badge styles + `+N` overflow pills), `MemoryChips`, and the compact token/cost counter in `ChatStream` with Zenko's Theme Studio-styled `<ZenkoTooltip>` component so hover hints inherit the active theme cleanly.
- **60fps Compositor-Only BorderBeam Overlay (`crates/zenko-browser/src/bridge.js`, `crates/zenko-browser/src/lib.rs`, `crates/zenko-core/src/constants.rs`):**
  - Upgraded `bridge.js` to v12 (`ZBROWSER_BRIDGE_VERSION = 12`): replaced the full-viewport `conic-gradient` + 9-blob `radial-gradient` + `-webkit-mask-composite` + `filter: blur(10px..14px)` + 30fps JS `requestAnimationFrame` CSS-variable loop + `.zb-menu` `backdrop-filter: blur(10px)` with GPU-composited `transform: translate3d(...)` / `opacity` `@keyframes` on lightweight perimeter strips across all 7 Theme Studio beam styles — lifting GUI YouTube frame rate from ~4 FPS (118% CPU, 346ms jank) to ~58–60 FPS (0 jank, ~22–38% CPU).
- **Zero Black Screens & Smooth Hardware Compositing in GUI + Reparented Modes (`crates/zenko-core/src/constants.rs`, `crates/zenko-webkit/src/{ffi,engine,input}.rs`):**
  - Enabled `WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS` and WebGL in GUI mode (with `ZENKO_WEBKIT_DISABLE_GPU=1` opt-out; headless stays `NEVER` unless `ZENKO_WEBKIT_WEBGL=1`), removing software-compositor fallback stalls (`12.8 FPS -> 58.4 FPS`) and immediate post-open black frames while preserving the AMD/Intel GStreamer VA-API software-sink video guard.
  - Raised WebKit memory-pressure ceilings (`1536 MiB` GUI / `384 MiB` headless, `0.75/0.90` GUI & `0.60/0.85` headless thresholds, `5s/4s` poll intervals, `512 MiB` cross-origin recycle trigger) and stripped JIT/allocator throttles (`JSC_useDFGJIT=0`, `JavaScriptCoreUseBMalloc=0`, `GSK_RENDERER=cairo`, `GALLIUM_THREAD=0`) from `ZBROWSER_WEBKIT_GUI_ENV` and `ZBROWSER_WEBKIT_RAM_DIET_ENV` so heavy sites stop triggering 2-second tile/backing-store purges and in-place `Headless -> GUI` reparenting stays ~60 FPS.
  - Added immediate `gtk_widget_queue_draw` + dynamic `apply_webkit_memory_pressure_diet` sync on `reparent_window_mode`, guarded `apply_webkit_focus_state` / `synthesize_gdk_key` against unrealized views (`get_win(view) == null`), and skipped `gdk_window_get_origin` on `GDK_WINDOW_OFFSCREEN` drawables (`0` GDK criticals in GUI).
- **Immediate Zombie Reaping for Exited Sidecars (`crates/zenko-browser/src/webkit.rs`):**
  - Wrapped `WebKitBackend::child` in a shared slot so the stdout EOF reader task reaps exited `zenko-webkit` processes promptly (e.g. after closing the GUI window), `is_alive()` clears dead children & `Xvfb`, and `Drop` kills/reaps both cleanly — preventing lingering `[zenko-webkit] <defunct>` zombies.

## [0.0.84] - 2026-12-01

Upgraded Zenko's **Zero-Key Search Engine (`zsearch`)**, **Unified Local-First Research Recall (`zsearch` <-> `research_vault`)**, **SPA-Resilient `web_fetch`**, **Lean Eager Tool Schemas**, **Native WebKit `HttpOnly` Cookie Manager + `zbrowser -> zcrawl` Cookie Bridge**, and **Self-Healing `@eN` Browser Refs**.

### Added
- **Four Empirically Verified Zero-Key Search Connectors (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-tools/src/zsearch/{connectors,mod}.rs`):**
  - Added `bing_web` (Bing Web RSS 2.0 with pagination & recency filters parsed via `xml_fsm::parse_rss_items`) so general web discovery never depends on DuckDuckGo as a single point of failure.
  - Added `mdn` (MDN Web Docs JSON API) for `it`, `huggingface_papers` (HuggingFace Daily Papers JSON API) for `science`, and `wikidata` (Wikidata `wbsearchentities` JSON API) for `general`.
- **Unified Local-First Recall & `web_fetch` SPA Auto-Escalation (`crates/zenko-tools/src/{zsearch/mod.rs,research_vault_tool.rs,web.rs,lib.rs}`):**
  - `zsearch` automatically surfaces matching permanent `research_vault` dossiers inline above live web results (unless `fresh=true`).
  - `research_vault(action="recall")` automatically surfaces non-duplicate ephemeral `zsearch_recall` SQLite FTS5 web-cache hits when permanent vault matches are below `limit`, preventing previously crawled pages from appearing as misses.
  - Wired optional `BrowserManager` SPA fallback (`looks_like_empty_spa_shell` + `render_spa_markdown`) into `WebFetchTool` so JS-only SPA shells auto-render cleanly without forcing a manual tool switch.
- **Native `WebKitCookieManager` (`HttpOnly` Cookies) & `zbrowser -> zcrawl` Cookie Bridge (`crates/zenko-webkit/src/{ffi,cookies,engine,main}.rs`, `crates/zenko-browser/src/{backend,webkit,lib}.rs`, `crates/zenko-tools/src/zcrawl/{resilience,mod}.rs`):**
  - Added `crates/zenko-webkit/src/cookies.rs` calling `webkit_cookie_manager_{get_cookies,get_all_cookies,add_cookie,delete_cookie}` and `soup_cookie_*` directly on both persistent and per-tab ephemeral `WebKitCookieManager` instances (`list_cookies`, `set_cookies`, `clear_cookies` RPCs).
  - Updated `WebKitBackend` and `BrowserManager::state(load)` to read/inject/clear native `HttpOnly` cookies pre-navigation on WebKit with full Chromium CDP parity.
  - Added non-spawning `BrowserManager::cookies_header_for_url()` (0 MB RAM when hibernated; RFC-style domain/path/`Secure` matching) bridged into `zcrawl`'s `DomainSessionPool` so authenticated `zbrowser` sessions flow seamlessly into static HTTP crawls.
- **Stale `@eN` Ref Self-Healing (`crates/zenko-browser/src/bridge.js`, `crates/zenko-core/src/constants.rs`):**
  - Upgraded `bridge.js` to v11 (`ZBROWSER_BRIDGE_VERSION = 11`) with deterministic zero-regex `refSignatureMap` snapshots (`id`, `data-testid`, `tag`, `role`, `label`, `name`, `href`, `placeholder`, `type`) and `healStaleRef()` token-Jaccard scoring inside `resolveElement()`, reporting `healed_ref: true` when detached/re-rendered SPA nodes are automatically rebound.

### Changed
- **Weighted Auto-Category Routing (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/zsearch/mod.rs`):**
  - Weighted generic temporal terms (`ZSEARCH_GENERIC_TEMPORAL_TERMS`, weight `1`) below domain-specific terms (`ZSEARCH_SPECIFIC_SIGNAL_WEIGHT = 2`) so queries like `"rust 2026 roadmap"` and `"llm agent paper 2026"` route accurately to `it` and `science` instead of `news`.
- **Lean Eager Tool Schemas (`crates/zenko-tools/src/{zcrawl/mod.rs,browser_tool.rs}`, `crates/zenko-runtime/src/runtime/tests.rs`):**
  - Moved `zcrawl` from `ToolExposure::Eager` to `ToolExposure::Deferred` and compacted self-explanatory property boilerplate in `ZBrowserTool::spec()` while preserving 100% of parameters and actions — saving ~1,900 prompt schema tokens on every chat turn.

## [0.0.83] - 2026-12-01

Upgraded Zenko's built-in **WebKit2GTK Browser (`zenko-webkit` & `zenko-browser`)** with zero-state-loss in-place `Headless <-> GUI` reparenting (`GtkOffscreenWindow`), real native `GDK_FOCUS_CHANGE` + `GdkEventKey` keyboard synthesis, deterministic 96 DPI lock, native C++ `WebKitUserContentFilterStore` ad/tracker blocking, cross-origin memory recycling, zero-reparse lazy bridge eval, WebKit file uploads & ephemeral isolated tabs, stealth hygiene + smart media codec steering, and multi-engine launch fallback with failure cooldowns.

### Added
- **Zero-State-Loss `GtkOffscreenWindow` & In-Place `show`/`hide` Reparenting (`crates/zenko-webkit/src/{ffi,engine}.rs`, `crates/zenko-browser/src/{backend,discovery,webkit,lib}.rs`):**
  - Switched desktop Linux headless launches to native `GtkOffscreenWindow` on X11/XWayland (`GDK_BACKEND=x11`, zero `Xvfb` required; automatic `Xvfb` fallback preserved for displayless servers/CI).
  - Added `set_window_mode` RPC and `BrowserBackend::set_window_mode` so `show`/`hide` reparents the live `GtkNotebook` and open `WebKitWebView` tabs between `GtkOffscreenWindow` and the themed GUI `GtkWindow` in place with zero process restart and zero DOM/JS/auth state loss.
- **Native `WebKitUserContentFilterStore` Ad/Tracker Blocker & Cross-Origin Memory Governor (`crates/zenko-webkit/src/content_filter.rs`, `crates/zenko-webkit/src/engine.rs`, `crates/zenko-core/src/constants.rs`):**
  - Added `--block-trackers` compilation of centralized `ZBROWSER_TRACKER_DOMAINS` into native WebKit bytecode filters (zero regex disjunctions) applied across main and isolated tabs, with stale `/tmp/zenko-webkit-ucf-*` cleanup.
  - Added `Malloc=1` + single-tier JSC diet (`ZBROWSER_WEBKIT_RAM_DIET_ENV`), `WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER`, headless MSE/WebAudio/autoplay gating, `trim_memory` RPC, and automatic cross-origin renderer recycling when aggregate tree PSS exceeds `ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB` (reclaiming ~547 MB PSS on `YouTube -> GitHub` hops while avoiding WebKit2GTK 2.52+ compositing-disable `SIGSEGV` crashes).
- **WebKit Feature Parity: `upload_files`, Ephemeral `open_isolated_tab`, Stealth Hygiene & Multi-Engine Fallback (`crates/zenko-browser/src/{bridge.js,webkit.rs,lib.rs}`, `crates/zenko-webkit/src/engine.rs`):**
  - Implemented `WebKitBackend::upload_files` (`DataTransfer`/`File` injection + sorted O(log K) `ZBROWSER_UPLOAD_MIME_TYPES` lookup) and true `open_isolated_tab` backed by ephemeral `WebKitWebsiteDataManager` + `WebKitWebContext` per isolated Space tab.
  - Upgraded `bridge.js` to v10 with `DOCUMENT_START` stealth fingerprint hygiene, smart media codec steering (VP9/AV1 -> H.264 `<= 720p30` + `#cinematics` pruning), non-blocking configurable JS dialog traps, and a lighter throttled/memoized GUI overlay compositor.
  - Added priority-ordered multi-engine fallback in `BrowserManager::open()` with `ZBROWSER_BACKEND_FAILURE_COOLDOWN_SECS` cooldown demotion and automatic 1-shot dead-channel recovery in `navigate()`.

### Fixed
- **Broken Non-Enter `press_key` & Headless Focus Drop (`crates/zenko-webkit/src/{input,protocol,engine}.rs`, `crates/zenko-core/src/constants.rs`):**
  - Replaced `gtk_test_widget_send_key` (which returned `true` while dropping printable keys) with `crates/zenko-webkit/src/input.rs` delivering `GDK_FOCUS_CHANGE` + authentic `GdkEventKey` (`hardware_keycode` lookup via declarative `ZBROWSER_KEY_DESCRIPTORS` + sorted ASCII table) via `gtk_widget_event` plus upgraded JS fallback (`setRangeText` + `InputEvent`).
  - Locked `GDK_SCALE=1`, `GDK_DPI_SCALE=1`, and `gtk-xft-dpi = 96 * 1024` (opt-out via `ZENKO_WEBKIT_RESPECT_HOST_DPI=1`) so host Wayland fractional scaling never shrinks viewports or skews clicks.
- **Per-RPC 117 KB Bridge Reparse, Overlay Duplication, Tab Close UAF, Reentrant Signal Panic & `state(load)` Cookie Order (`crates/zenko-webkit/src/engine.rs`, `crates/zenko-browser/src/lib.rs`):**
  - Eliminated prepending `bridge.js` on every `eval_bridge` RPC (dropping avg eval latency to `~0.19 ms` and YouTube PNG capture from `2,276 ms` to `~132 ms`), only re-injecting lazily if `window.__zbrowser.__v` is missing.
  - Deduplicated `sync_overlay_locked` via `last_overlay_payload` and avoided redundant WebKit bridge evals on every action.
  - Fixed a `close_tab` double-destroy UAF by holding a strong GObject ref across `gtk_notebook_remove_page`, switched all synchronous GTK/WebKit C signal callbacks to `try_borrow`/`try_borrow_mut`, and fixed `state(load)` on WebKit/BiDi to navigate to the target origin before writing `document.cookie`.

## [0.0.82] - 2026-12-01

Fixed Zenko's native **WebKit2GTK Browser (`zenko-webkit` & `zenko-browser`)** headless crash, `about:blank` amnesia after sidecar restarts, redirect settle races, video rendering, daemon GUI display discovery, multi-statement `eval_js`, and Snap Firefox BiDi confinement.

### Fixed
- **Eliminated Headless WebKit2GTK 2.52+ `SIGSEGV (-11)` Crash (`crates/zenko-core/src/constants.rs`, `crates/zenko-browser/src/webkit.rs`):**
  - Removed `WEBKIT_DISABLE_DMABUF_RENDERER=1`, `WEBKIT_DISABLE_COMPOSITING_MODE=1`, and `GDK_GL=disable` from headless Xvfb launches (and scrubbed inherited overrides), switching headless Xvfb to Mesa software GL (`LIBGL_ALWAYS_SOFTWARE=1`) with GStreamer VA-API DMABuf bypass (`WEBKIT_GST_DMABUF_SINK_DISABLED=1`, `GST_PLUGIN_FEATURE_RANK`) so composited & video pages (e.g., YouTube) render, play, click, and screenshot cleanly without crashing.
  - Raised headless WebKit memory budget (`ZBROWSER_WEBKIT_RAM_LIMIT_MB` `192 -> 384` MB) and removed restrictive `JavaScriptCoreUseBMalloc=0` / `JSC_forceRAMSize=128MB` caps while preserving `MALLOC_ARENA_MAX=2`, `NO_AT_BRIDGE=1`, `kill_threshold=0.0`, and `malloc_trim(0)`.
- **Redirect-Aware Navigation Settle, Media/DPI Parity & Snapshot Fallback (`crates/zenko-webkit/src/{main,ffi,engine}.rs`):**
  - Updated `on_nav_settle_done` to check `webkit_web_view_is_loading()` after the settle window and wait up to `ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES` when client-side redirects (such as YouTube `&themeRefresh=1`) start mid-settle, preventing stale pre-reload refs.
  - Added `ensure_positive_screen_dpi` (`96.0` DPI + `gtk-xft-dpi`) for virtual displays, unified media/inline/autoplay settings (`enable_media`, `media_playback_allows_inline`, `media_playback_requires_user_gesture(0)`), wired `--mute-audio` -> `webkit_web_view_set_is_muted`, applied a clean desktop Safari/WebKit default User-Agent, added `gtk_widget_draw` Cairo fallback when WebKit snapshots return null, and added bounded auto-reload recovery on `web-process-terminated`.
- **Crash-Resilient Tab Restoration, Daemon GUI Display Discovery, `eval_js` & Snap Firefox BiDi (`crates/zenko-browser/src/{lib,webkit,bidi}.rs`):**
  - Tracked `last_known_urls` on `ActiveSession` so any unexpected sidecar relaunch restores open HTTP(S) tabs instead of silently stranding sessions on `about:blank`, and recorded `web_process_terminated` events in `SidecarRpc` diagnostics.
  - Added zero-`unsafe` Linux Wayland/X11 socket discovery (`$XDG_RUNTIME_DIR/wayland-{0,1}`, `/tmp/.X11-unix/X{0,1}`) for GUI launches when `zenko web` runs without inherited display env vars.
  - Added declarative zero-regex `normalize_eval_js_expression` in `BrowserManager::eval_js` so multi-statement scripts (`const ...; return ...;`) execute cleanly across all backends.
  - Updated `BidiBackend` to place Snap-confined Firefox profiles under `~/snap/firefox/common/zenko-bidi/` (avoiding AppArmor denial on `~/.zenko/`) and surface early-exit stderr diagnostics.

## [0.0.81] - 2026-12-01

Added **Customizable Compact Token Formatting** (`417k tok · 363k cached`) and **Zenko Internal Skills & Vault Loaded Badges** with full **Theme Studio** style and placement controls strictly inheriting Zenko's 60/30/10 theme palette.

### Added
- **Customizable Chat Token Format (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Added `components.chat_page.token_format` (`compact_whole` default: `417k tok · 363k cached`, `compact_decimal`: `417.3k tok · 363.5k cached`, `grouped`: `417,340 tok · 363,520 cached`, `raw`: `417340 tok · 363520 cached`) via a declarative `TOKEN_FORMATTERS` dispatch table.
  - Added exact comma-grouped hover tooltips (`417,340 tokens · 363,520 cached · $0.0192`) on chat turn metadata and wired live Theme Studio previews (`chat_layout`, `message_actions`, `chat_metadata`) plus `CompactionCheckpointPill`.
- **Zenko Internal Skills & Vault Loaded Badges + Theme Studio Customization (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/lib/elements.ts`, `webui/src/components/chat/{ChatElements,ChatStream}.tsx`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Upgraded `extractMemoryAndSkillChips` to unwrap `invoke_tool` and `batch_tools` (using untruncated `raw_args` on persisted turns and `args_preview` while streaming live) and strictly surface ONLY Zenko's internal loaded skills and vault sources (`skill_view`/`skill_manage`, `research_vault`/`zsearch_recall`, `memory_tool`, `project_brain`/Hub Wiki, `knowledge_catalog`, `session_search`, `context_inspect`) while skipping failed calls and empty vault misses.
  - Added deterministic zero-regex recall hit slug extraction so `research_vault(action="recall")` displays the exact loaded dossier slugs.
  - Upgraded `SkillAndMemoryBadges` to render all internal Zenko badge kinds across all 6 visible Theme Studio styles (`aui_memory_chips`, `pill_glow`, `minimal_outline`, `segmented_tag` split kind tag, `accent_solid`, `compact_chip`) plus `hidden`, with theme-pack-aware icons and click-to-toggle steps.
  - Added `components.chat_page.skill_badge_placement` (`header_inline` default, `below_header`, `steps_row`) wired to both completed turns, active live streaming turns (`LiveTurnBubble`), and a live Theme Studio preview (`memory_badges`).

## [0.0.80] - 2026-12-01

Refactored the **Internal Research Vault** to eliminate all remaining hardcoded domain lists, scattered numeric literals, duplicated helpers, frontend regexes, and nested `if/else` branches in favor of pure algorithmic scoring and centralized declarative constants.

### Changed
- **Algorithmic Bayesian Domain Reputation + Structural Content Density (`crates/zenko-core/src/{constants,config,types,registry}.rs`, `crates/zenko-memory/src/sqlite/research_vault.rs`, `crates/zenko-tools/src/zsearch/extract.rs`):**
  - Removed the hardcoded 35-domain `RESEARCH_SOURCE_DOMAIN_TIERS` and `RESEARCH_PATH_TIER_HINTS` tables from `zenko-core`.
  - Replaced static site classification with **Laplace/Beta-Binomial Bayesian learned domain reputation** (`compute_bayesian_domain_reputation`) computed dynamically from SQLite historical `citation_count`, `fetch_count`, `fail_count`, and `pinned` signals, combined with a unified zero-regex **structural content density** scorer (`compute_structural_content_density`: readable volume, heading diversity, and structured code/table/list lines).
  - Added optional user-configurable `[research_vault].domain_tier_overrides` in `zenko.toml` (`resolve_domain_tier_override`) so custom domain tiers live in configuration rather than Rust source.
- **Zero-Hardcoding Constant Centralization & Flat `match` Dispatch (`crates/zenko-core/src/constants.rs`, `crates/zenko-memory/src/{research_dossier,sqlite/research_vault}.rs`, `crates/zenko-tools/src/{research_vault_tool,zsearch/extract}.rs`, `crates/zenko-runtime/src/{context_engine,dream}.rs`, `crates/zenko-webui/src/api/research_vault.rs`):**
  - Centralized `RESEARCH_VAULT_TRACKING_QUERY_KEYS`, claim dedup thresholds, density/Bayesian priors, topic/recall weighting constants, preview caps, and HTTP `Accept` headers in `zenko-core/src/constants.rs`.
  - Converted nested `if/else if` blocks in hybrid RRF aggregation and conditional HTTP status dispatch into flat exhaustive `match` expressions, and reused `zsearch::extract::resolve_redirect_url` directly instead of duplicating redirect resolution.
- **Zero-Regex Frontend Cleanup (`webui/src/components/views/ResearchVaultPanel.tsx`):**
  - Replaced the `split(/[,\n]/)` regex literal with deterministic `replaceAll('\n', ',').split(',')`, removed duplicated `FALLBACK_VOLATILITIES`, and removed hardcoded `'ai'` default category.

## [0.0.79] - 2026-12-01

Introduced Zenko's **Internal Research Vault** (persistent hybrid SQLite FTS5 + TurboQuant vector RAG + `hub:research/` Markdown dossiers), **Recall-First Conditional Delta Refresh**, **Autonomous Self-Improvement via Dream**, and the **Zero-Hallucination LLM-Sovereign Epistemic Grounding Policy**.

### Added
- **2-Tier Hybrid Research Vault Storage (`crates/zenko-core/src/{constants,config,types,registry}.rs`, `crates/zenko-memory/src/sqlite/research_vault.rs`, `crates/zenko-memory/src/research_dossier.rs`):**
  - Added permanent SQLite tables (`research_topics`, `research_sources`, `research_topic_sources`, `research_chunks`, `research_fts` FTS5 BM25, `research_vectors` 4-bit TurboQuant quantized embeddings, and `research_revisions` append-only delta audit log) with zero external vector database and `0 MB` extra idle RAM.
  - Added atomic OKF-compatible Markdown dossier mirroring to `hub:research/<slug>/DOSSIER.md` with `.history/` rollback snapshots, auto-generated `hub:research/index.md`, and compact Level-0 `<research_vault_index>` progressive disclosure in Tier-2 prompt snapshots (`crates/zenko-memory/src/snapshot.rs`).
  - Added zero-regex, zero-`if/else`-ladder declarative scoring & decay algorithms: continuous exponential freshness decay (`exp(-ln(2) * age_hours / half_life_hours)`) across `Realtime` (1h), `FastMoving` (3d), `Evolving` (14d), and `Evergreen` (90d) volatility classes; declarative `SourceTier` domain/path authority scoring; and Reciprocal Rank Fusion (FTS5 BM25 + TurboQuant cosine) blended with value and freshness scores.
- **`research_vault` Full CRUD Tool & Conditional Delta Refresh Engine (`crates/zenko-tools/src/research_vault_tool.rs`, `crates/zenko-tools/src/zsearch/extract.rs`):**
  - Registered eager core tool `research_vault` with exhaustive enum dispatch across 16 CRUD & lifecycle actions: `recall`, `get`, `list`, `stats`, `upsert`, `update`, `add_source`, `pin`, `refresh`, `merge`, `archive`, `delete_topic`, `delete_source`, `prune_stale`, `export`, and `import`.
  - Implemented parallel SSRF-hardened conditional HTTP refresh (`If-None-Match` ETag / `If-Modified-Since` -> `304 Not Modified` zero-parse verification, `SHA-256` content hashing, and section-level SimHash + Jaccard delta diffing) so revisited topics reuse and update stored canonical URLs cleanly instead of re-researching from scratch.
  - Wired passive high-value source staging into `zsearch` and `zcrawl` extraction (`[research_vault].auto_stage_sources` / `auto_stage_min_score`) with live config hot-reload.
- **Zero-Hallucination Epistemic Grounding, Context Engine & Dream Self-Improvement (`crates/zenko-runtime/src/{context_engine,dream,policy,orchestrator/guard,runtime/mod}.rs`):**
  - Injected `EPISTEMIC_GROUNDING_POLICY` and the recall-first `ZSEARCH_ENVIRONMENT_POLICY` into the frozen Tier-1 KV-cache prefix (and `researcher` subagent profile) so the LLM orchestrator automatically checks local/vault truth first, verifies live external/real-time facts via tools instead of trusting pretraining weights, and invokes `ask_user` whenever user-owned ambiguity remains.
  - Added `ContextSourceKind::ResearchVault` to `retrieve_ranked_context` and Plan Mode read/write enforcement (`is_research_vault_args_mutating`).
  - Extended Dream consolidation Stage-0 (dead unpinned URL pruning + conditional refresh of aging pinned topics) and Stage-1/2 (autonomous consolidation of researched web sessions into durable Research Vault dossiers).
- **WebUI Research Vault Management (`crates/zenko-webui/src/api/research_vault.rs`, `webui/src/components/views/{ResearchVaultPanel,MemoryView}.tsx`):**
  - Added full REST CRUD + `/recall` + 1-click `/refresh` + `/prune` + `/config` endpoints under `/api/research-vault/*`.
  - Added the theme-inheriting **Research Vault** view inside the Memory, Research & Skills Vault page with hybrid recall search, freshness & RAG telemetry strip, inline policy toggles, full topic/URL CRUD, claim/revision inspection, and 1-click conditional delta refresh.

## [0.0.78] - 2026-12-01

Restored the **authentic Libraries.dev `border-beam` organic multi-blob Aura Glow** across both live Zenko Browser viewports and WebUI Theme Studio / Settings previews, and integrated the new **Zenko Fox-Z Browser App Icon** across native GTK3 chrome, Wayland/X11 docks, and WebUI.

### Added
- **Zenko Fox-Z Browser App Icon (`assets/zenko-browser-icon.png`, `webui/public/zenko-browser-icon.png`, `crates/zenko-webkit/src/{ffi,chrome,engine}.rs`, `crates/zenko-core/src/constants.rs`, `webui/src/components/views/BrowserOverlayStudio.tsx`):**
  - Embedded a crisp 256×256 rounded Zenko Fox-Z PNG directly into `zenko-webkit` via `include_bytes!` and decoded it dynamically through `libgdk_pixbuf-2.0.so.0` (`gdk_pixbuf_loader_*`, `gdk_pixbuf_scale_simple`) to set `gtk_window_set_icon`, `gtk_window_set_default_icon`, and a crisp 18×18 top-bar app badge inside `headerbar#zenko-topbar`.
  - Wired `g_set_prgname("zenko-browser")`, `g_set_application_name("Zenko Browser")`, `gtk_window_set_icon_name`, and automatic user XDG icon + `.desktop` registration (`~/.local/share/icons/hicolor/256x256/apps/zenko-browser.png`, `~/.local/share/applications/zenko-browser.desktop`) so Wayland compositors (KDE/GNOME/Hyprland) and X11 taskbars/docks display the Zenko Fox-Z icon cleanly.
  - Added the matching Fox-Z icon (`webui/public/zenko-browser-icon.png`) into the Theme Studio / Settings live browser preview top bar.

### Changed
- **Authentic Libraries.dev `border-beam` 3-Layer Organic Aura Engine (`crates/zenko-browser/src/bridge.js`, `__v: 9`):**
  - Replaced the flat conic border stroke with Libraries.dev's signature 3-layer organic light-on-glass architecture: 9 drifting perimeter `radial-gradient` light blobs bleeding softly inward (`.zb-beam-inner`), a delicate 1.5px specular edge rim (`.zb-beam-stroke`), and a blurred atmospheric bloom halo (`.zb-beam-bloom`, `blur(10px..26px)`).
  - Ported Libraries.dev's lightweight 30fps `requestAnimationFrame` oscillator loop to drive organic 4-quadrant breathing, hue cycling, conic sweep (`md`/`sm`), and traveling bottom glow (`line`) directly via CSS custom properties—working 100% natively inside Shadow DOM on WebKit2GTK, Chromium, and Firefox with zero `@property` issues and 0% CPU when paused or hidden.
- **Real `<BorderBeam>` Component Restored Across Theme Studio & Settings (`webui/src/components/views/BrowserOverlayStudio.tsx`):**
  - Restored Libraries.dev's `<BorderBeam>` (`npm: border-beam`) across `md`, `sm`, `line`, `pulse-inner`, `pulse-outside`, `aura` (`size="pulse-inner"`, boosted `glowSize={1.65}`), and `orbit`, using `<BorderBeam>`'s official `css` prop to tint the 9 organic blobs cleanly to `var(--accent)` whenever `theme_accent` is selected.

## [0.0.77] - 2026-12-01

Fixed the **`zenko-webkit` YouTube `SIGSEGV` crash**, the **Border Beam & Ambient Aura customization bugs** (both in live browsers and Theme Studio live previews), and WebKit2GTK diagnostics audited from session `01M8PTTKE0KJRYCVH7GKRGB3AK`.

### Fixed
- **`zenko-webkit` `SIGSEGV` (`exit code -11`) Crash on YouTube & Video Sites (`crates/zenko-browser/src/webkit.rs`, `crates/zenko-webkit/src/engine.rs`):**
  - Removed forced `WEBKIT_DISABLE_DMABUF_RENDERER=1` in GUI mode after 5-case live bisect & GDB backtrace proved WebKit2GTK 2.52.6 segfaults inside `libwebkit2gtk-4.1.so.0` when DMABUF/GL is disabled during accelerated `<video>` playback (kept DMABUF disabled only in headless Xvfb software rendering).
  - Fixed WebKit `CRITICAL` startup assertion (`webkit_memory_pressure_settings_set_conservative_threshold`: `value < strictThresholdFraction`) by setting `strict_threshold(0.80)` before `conservative_threshold(0.55)`.
  - Connected WebKit's `web-process-terminated` signal to emit structured NDJSON events and captured the last 10 `zenko-webkit` stderr lines in `SidecarRpc` so any unexpected sidecar exit includes diagnostic context instead of a bare broken pipe.
- **Border Beam & Ambient Aura Not Applying on `open()` & Navigation (`crates/zenko-browser/src/{lib,cdp,bridge.js}`, `crates/zenko-core/src/constants.rs`):**
  - Fixed a JavaScript `SyntaxError` in `BrowserManager::open()` (`configureOverlay(...); showBanner(...)` had a bare semicolon inside `zenko-webkit`'s `return await (<expr>);` wrapper), which had silently discarded user-customized beam/aura/cursor settings on initial launch.
  - Wired `set_overlay` **before** `navigate()` on `open()`, synced overlays when reusing open GUI sessions, and implemented persistent `set_overlay` via `Page.addScriptToEvaluateOnNewDocument` on `CdpBackend` so Chrome/Chromium also keeps customized Border Beam / Aura / Bibata Cursor across every navigation.
  - Added `box-sizing: border-box` and explicit `mask-clip`/`mask-origin` to `.zb-beam-ring` in `bridge.js` (`__v: 8`), enhanced `corners` and `aura` visibility, and added `window.__zbrowser_pending_overlay` handoff so document-start scripts and bridge init never race.
- **Theme Studio & Settings Live Preview Parity (`webui/src/components/views/{BrowserOverlayStudio,AppearanceStudio}.tsx`, `webui/src/index.css`):**
  - Rebuilt `BrowserBeamFrame` so every beam style (`md`, `aura`, `sm`, `line`, `pulse-inner`, `pulse-outside`, `orbit`, `corners`, `none`) and color variant—including true `var(--accent)` for `theme_accent` instead of hardcoded orange `sunset`—renders a distinct, GPU-animated 1:1 live preview matching the real browser, and keyed `<BorderBeam>` cleanly so prop changes update immediately.
  - Fixed decimal formatting on `0.05`-step Theme Studio sliders (`beam_strength`) to display `0.75` instead of rounding to `0.8`.

### Verified
- Verified live on `https://www.youtube.com/watch?v=q0hyYWKXF0Q` in `zenko-webkit --mode gui`: `EXIT CODE: 0`, zero CRITICAL warnings, `<video>` buffered at `readyState: 4` (`854px`), `corners` + Bibata SVG mounted immediately, and live switch to `aura` + `ocean` updated Shadow DOM instantly.
- Expanded `live_phase14_webkit_trusted_html_and_gui_headerbar_click_precision_e2e` to assert immediate `aura` + `bibata_modern_ice` application on `open()` and live `sync_overlay()` switch to `corners`; all 3 live E2E suites (`live_phase13`, `live_phase14`, `live_phase7`) and full workspace unit tests passed.

## [0.0.76] - 2026-11-30

Completed **Phase 14 (Zenko Browser Reliability & Parity Overhaul: TrustedHTML CSP Fix, Wayland/GTK3 CSD Click Precision, GPU Border Beam & Ambient Aura, Media/Video Playback & GUI Memory Headroom, and Theme Studio Zenko Browser Customization)** — resolving every root cause audited from live GUI session `01M8PQKCFYNP6TR7F47C7W73D6` so Zenko's native `zenko-webkit` browser matches or beats Chromium on complex modern sites (YouTube, Google, strict Trusted Types apps) with zero overlay breakage, pixel-accurate GUI clicks, smooth GPU aura/beam visuals, working video rendering, and full Theme Studio customization.

### Fixed
- **Strict `TrustedHTML` CSP Crash on YouTube & Modern Web Apps (`crates/zenko-browser/src/bridge.js`, `__v: 7`):**
  - Replaced every `.innerHTML` assignment in `bridge.js` (0 remaining) with pure `document.createElementNS('http://www.w3.org/2000/svg', ...)` + `replaceChildren` (`createBibataSvgElement`) and defensive `try/catch` guards around overlay rendering.
  - Eliminated `TypeError: This assignment requires a TrustedHTML` that previously broke `fill_form`, `type`, Border Beam, Bibata Cursor, and Floating Menu mounting on YouTube and strict Trusted Types CSP pages.
- **Wayland / GTK3 CSD `GtkHeaderBar` GUI Click Offset (`crates/zenko-webkit/src/{ffi,engine}.rs`):**
  - Added `widget_to_gdk_window_coords` (`gtk_widget_get_has_window`, `gtk_widget_get_toplevel`, `gtk_widget_translate_coordinates`, `gtk_widget_get_allocation`, `gdk_window_get_origin`) plus monotonic `gdk_event_timestamp_ms()` across `synthesize_gdk_motion`, `synthesize_gdk_click`, and `synthesize_gdk_drag`.
  - Fixed ~60px vertical click drift in GTK3 `--mode gui` windows with `GtkHeaderBar` CSD (where clicking `@e22` previously hit elements above it), verified end-to-end against real `zenko-webkit --mode gui`.
- **Frozen Border Beam Animation in Shadow DOM & Bibata Cursor Polish (`crates/zenko-browser/src/bridge.js`):**
  - Replaced CSS `@property --zb-angle` inside Shadow DOM (ignored by CSS spec in WebKit2GTK and Chromium) with GPU-composited `transform: translate(-50%,-50%) rotate(...)` keyframes so `md`, `sm`, `line`, `orbit`, `pulse-inner`, `pulse-outside`, `corners`, and the new `aura` styles animate smoothly across all engines.
  - Aligned the `ful1e5/Bibata_Cursor` pointer hotspot (`left:-4px;top:-3px`), added tactile click-press dip (`scale(0.84)`), and ensured immediate GUI visibility on `syncOverlayVisuals`.
- **Blank White `<video>` & GUI Memory Starvation on WebKit2GTK (`crates/zenko-core/src/constants.rs`, `crates/zenko-webkit/src/{ffi,engine}.rs`, `crates/zenko-browser/src/webkit.rs`):**
  - Separated GUI memory headroom (`ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB = 640`, `ZBROWSER_WEBKIT_GUI_ENV`) from headless RAM diet (`192 MB`) so heavy media pages don't thrash or drop frames in GUI mode.
  - Defaulted `WEBKIT_DISABLE_DMABUF_RENDERER=1` for Linux GUI `zenko-webkit` (unless overridden by user env), enabled MediaSource/WebGL/WebAudio/EncryptedMedia/SmoothScrolling via `WebKitSettings`, and matched `webkit_web_view_set_background_color` to active theme `bg` to prevent white flashes.
- **WebKit Parity & Agent Tool Loop Polish (`crates/zenko-browser/src/{backend,webkit,lib}.rs`, `crates/zenko-webkit/src/engine.rs`, `crates/zenko-runtime/src/tool_router.rs`):**
  - Added `set_overlay` RPC + `on_view_load_overlay_sync` so Border Beam, Bibata Cursor, and Floating Menu automatically re-inject and survive full page navigations, plus synced `human_takeover_toggled` events back to `WebKitBackend`.
  - Fixed `ensure_visual_backend(require_pdf=true)` omitting `ZBROWSER_BACKEND_ID_WEBKIT`, avoided double-submit in `dispatch_key("Enter")`, added 1-line automatic media/ad/skip telemetry to `snapshotTree` headers, and limited `Expected params for ...` hints in `tool_router.rs` strictly to argument-validation errors.

### Added
- **Ambient Aura Border Style & Customizable Zenko Browser Chrome (`crates/zenko-core/src/{constants,types,config,registry}.rs`, `crates/zenko-webkit/src/{main,chrome}.rs`):**
  - Added **Ambient Aura** (`aura`) soft breathing multi-edge border glow alongside existing Libraries.dev Border Beam presets.
  - Added customizable Zenko Browser Top Bar styles (`minimal`, `compact`, `stealth`) and Window Control styles (`minimal_glyphs`, `macos_dots`, `pill_icons`) wired through `--theme-chrome` / `--theme-controls` and live `set_theme` updates, strictly honoring Zenko's 60/30/10 theme palette.
- **Zenko Browser Live Customization in Theme Studio + 2-Way Settings Sync (`crates/zenko-core/src/{ui,studio_schema}.rs`, `crates/zenko-webui/src/api/{ui_models,mcp_lsp}.rs`, `webui/src/lib/{types,api}.ts`, `webui/src/components/views/{AppearanceStudio,BrowserOverlayStudio,StudioPreviews,SetupView}.tsx`):**
  - Added a dedicated **Zenko Browser** category (`Top Bar & Chrome`, `Border Beam & Ambient Aura`, `Bibata Cursor & HUD`) right inside **Theme Studio (`AppearanceStudio`)** with an interactive live gliding-cursor & beam/aura preview (`ZenkoBrowserLivePreview`) and inline Bibata SVG previews on cursor cards.
  - Wired bidirectional live persistence between Theme Studio (`PUT /api/ui/customization`, `POST /api/ui/profiles/:id/activate`), Settings -> Browser (`PUT /api/browser/config`), `zenko.toml`, and running `zenko-webkit` windows.
- **Phase 14 Live E2E Regression Test (`crates/zenko-browser/src/lib.rs`):**
  - Added `live_phase14_webkit_trusted_html_and_gui_headerbar_click_precision_e2e` proving zero `TrustedHTML` errors under `Content-Security-Policy: require-trusted-types-for 'script'`, live GPU Ambient Aura + Bibata Cursor mounting, and pixel-accurate GTK3 `--mode gui` `GtkHeaderBar` click delivery.

## [0.0.75] - 2026-11-30

Completed **Phase 13 (Themed Zenko Browser Chrome, Full Chrome-Parity WebKit Controls & DevTools, Animated Border Beam + Bibata Cursor + Floating Menu, First-Class Page Agent, Multimodal Browser Sight, and Session `01M8PG5VVKDKETMC232GANR06Y` Bug Fixes)** — upgrading Zenko's native `zenko-webkit` browser to match Chromium's full interactive/debug control set, adding customizable live viewport overlays, giving agents true visual + structured browser sight, and fixing form/key focus bugs found during live YouTube GUI testing.

### Added
- **Minimal Theme-Matched Zenko Browser Chrome (`crates/zenko-webkit/src/{chrome,ffi,engine,main}.rs`, `crates/zenko-core/src/types.rs`):**
  - Replaced stock gray GTK headerbar and cyan `wk-tab-1` tab pill with a sleek single-row native chrome inheriting Zenko's active 60/30/10 theme (`bg`, `surface`, `surface_2`, `text`, `text_muted`, `accent`, `border`) via `GtkCssProvider` (`BrowserThemeColors::from_ui`), featuring minimal back/forward/reload/DevTools controls, auto-updating page title, `Take Over` toggle, and custom minimal `—` Minimize / `□` Maximize-Restore / `×` Close buttons.
  - Styled slim theme-matched notebook tabs (auto-hidden when only one tab is open) and wired live theme propagation (`set_theme`) whenever the user changes themes in WebUI Settings (`PUT /api/ui/customization`).
- **Full Chrome-Parity Controls & Debug Tools on Zenko Browser (`crates/zenko-webkit/src/{ffi,engine,protocol}.rs`, `crates/zenko-browser/src/{backend,webkit,bidi,cdp,lib}.rs`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Implemented native GDK pointer/click/drag synthesis (`mouse_move`, `mouse_click`, `drag_drop`), native GTK key synthesis (`gtk_test_widget_send_key` with full `map_key_descriptor` keyvals), `zbrowser(action="move_cursor")`, and `zbrowser(action="devtools")` (toggling WebKit2GTK's built-in Web Inspector).
  - Added full `WebKitBackend` parity for accessibility trees (`accessibility_tree` + clickable `[axN]` refs via `resolve_backend_node_center`), JS `script-dialog` interception (`dialog` / `handle_dialog`), jailed `download-started` tracking (`downloads`), in-memory Cairo PDF export (`pdf`), iframe enumeration/switching (`frames` / `frame`), `fetch`-level route mocking (`route` / `routes` / `clear_routes`), emulation (`emulate`), and custom user-agent updates.
- **Animated Border Beam + `ful1e5/Bibata_Cursor` + Floating Control Menu (`crates/zenko-browser/src/bridge.js`, `crates/zenko-core/src/{config,registry,constants}.rs`, `crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/{BrowserOverlayStudio,SetupView}.tsx`):**
  - Built an isolated Shadow DOM live browser overlay (`#__zbrowser_overlay_host`, bridge `__v: 6`) rendering animated **Libraries.dev Border Beam** styles (`md`, `sm`, `line`, `pulse-inner`, `pulse-outside`, plus `orbit`, `corners`, `none`) with 9 color palettes (`theme_accent`, `colorful`, `mono`, `ocean`, `sunset`, `forest`, `candy`, `ice`, `gold`) and adjustable glow `strength` (`0..1`).
  - Added all 7 **`ful1e5/Bibata_Cursor`** SVG pointer presets (`modern-classic`, `modern-ice`, `modern-amber`, `original-classic`, `original-ice`, `original-amber`, `zenko-vermilion`) with smooth pointer glide before clicks, click ripple feedback, contextual cursor states (`default`/`pointer`/`text`/`wait`), and a compact draggable-corner Floating Control Menu (`Pause`, `Page Agent`, `Hide`).
  - Automatically hides the overlay during `screenshot()` capture and restores it afterward so screenshots stay crisp.
  - Added **Browser Overlay Studio** (`BrowserOverlayStudio.tsx`, powered by `border-beam`) in WebUI Settings with an interactive live preview card, full style/color/strength/cursor/size/menu customization, and instant live push (`PUT /api/browser/config` -> `BrowserManager::sync_overlay`), plus a `DevTools` button in Browser Mission Control.
- **First-Class Page-Agent Integration (`crates/zenko-browser/src/{bridge.js,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Added `zbrowser(action="page_agent", page_agent_op="observe"|"act"|"highlight"|"status")` combining compact interactive element indexing, media/video playback state, ad/skip-button detection, live viewport highlights, and batched micro-step execution (`click`, `type`, `key`, `scroll`, `wait`, `focus`).
- **Multimodal Browser Sight ("See the Browser") (`crates/zenko-core/src/types.rs`, `crates/zenko-providers/src/{dialect,client}.rs`, `crates/zenko-runtime/src/runtime/turn.rs`, `crates/zenko-tools/src/browser_tool.rs`):**
  - `zbrowser(action="screenshot")` now returns both a rich Page-Agent visual/media/ad summary AND attaches the bounded PNG (`ImageAttachment`, last 2 screenshots per turn) as multimodal `image_url` content for vision-capable models, with automatic 1-shot text-only fallback on HTTP `400`/`422` so text-only providers never break.
- **Live End-to-End `zenko-webkit` & CDP Test Coverage (`crates/zenko-browser/src/lib.rs`, `crates/zenko-webkit/src/chrome.rs`):**
  - Added `live_phase13_webkit_e2e_verifies_click_cursor_page_agent_axtree_dialog_and_pdf` testing real `zenko-webkit` under Xvfb end-to-end (themed chrome, Border Beam + Bibata cursor, `fill_form` + `press_key(Enter, ref)`, `move_cursor`, `click`, Page Agent, AXTree `[axN]`, JS dialog interception, Cairo PDF, and clean screenshot capture) and expanded `live_phase7_cdp_e2e`.

### Fixed
- **`press_key(key="Enter", ref="@e3")` Ignoring Target Element & `fill_form` Losing Focus (`crates/zenko-browser/src/{bridge.js,lib.rs}`, `crates/zenko-webkit/src/protocol.rs`, `crates/zenko-tools/src/browser_tool.rs`):** Fixed the session `01M8PG5VVKDKETMC232GANR06Y` bug where typing `"dance monkey"` into YouTube's search bar left focus on `<body>` and pressing `Enter` with `ref="@e3"` never submitted the search; `fill_form` now preserves focus on the filled input, `press_key` focuses the specified `ref`/`selector` before dispatching keys, and `Enter` on inputs triggers proper SPA/form submission.
- **Stale Bridge Version Check in `zenko-webkit` (`crates/zenko-webkit/src/engine.rs`):** Replaced hardcoded `window.__zbrowser.__v !== 1` check with `ZBROWSER_BRIDGE_VERSION` (`6`) so updated bridge capabilities are always active without stale-bridge mismatches.
- **Blind Screenshot Responses & Unskipped Ad Delays (`crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-browser/src/bridge.js`, `crates/zenko-core/src/registry.rs`):** Agents now receive immediate media/ad/skip-button telemetry plus multimodal screenshot sight instead of guessing blindly or sleeping through skippable ads.

## [0.0.74] - 2026-11-30

Completed **Phase 12 (Customizable Browser Priority Order, Native Firefox BiDi Backend, and Live Session Bug Fixes)** — prioritizing Zenko's native browser first (`zenko-browser` -> `firefox` -> user choice `helium`/`safari`/`brave`/`vivaldi`/`edge` -> `chrome`) for both GUI and Headless modes, exposing full browser customization in WebUI Settings, and fixing all 7 defects identified from real-world GUI browser testing.

### Added
- **Customizable Browser Priority Order for GUI & Headless (`crates/zenko-core/src/{constants,types,config,registry}.rs`, `crates/zenko-browser/src/{discovery,lib}.rs`):**
  - Default `backend = "auto"` now follows `ZBROWSER_DEFAULT_PRIORITY_ORDER` (`webkit -> firefox -> helium -> safari -> brave -> vivaldi -> edge -> cdp`) identically in both `gui` and `headless` modes, with full user override via `[browser].priority_order` in `zenko.toml` or WebUI Settings.
  - Added `BrowserBackendKind` variants and binary/macOS app discovery tables for **`firefox`** (Firefox / LibreWolf / Zen), **`helium`**, **`safari`**, **`brave`**, **`vivaldi`**, and **`edge`**, plus `BrowserEngineDescriptor` registry (`ZBROWSER_ENGINE_DESCRIPTORS`).
  - Added Ubuntu snap-stub detection inside `is_executable_file` so placeholder `/usr/bin/firefox` installer wrappers are skipped cleanly instead of failing at launch.
  - Added `is_webkit_ready(mode)` verifying `zenko-webkit` (plus `Xvfb` for headless mode) before selecting `webkit`.
- **Native Pure-Rust Firefox WebDriver BiDi Backend (`crates/zenko-browser/src/bidi.rs`):**
  - Implemented `BidiBackend` speaking W3C WebDriver BiDi over WebSocket (`--remote-debugging-port`, `session.new`, `script.addPreloadScript`, `browsingContext.*`, `script.evaluate`, `input.performActions`, `captureScreenshot`, `print`) with automatic `user.js` GUI audio/autoplay preferences — zero Node.js, zero geckodriver.
- **Full Browser Customization in WebUI Settings (`crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/SetupView.tsx`, `webui/src/lib/types.ts`, `webui/src/lib/themed-lucide.tsx`):**
  - Extended `/api/browser/status` with `engines` and `default_priority_order`, extended `PUT /api/browser/config` with `priority_order`, `mute_audio_in_gui`, `viewport_width`, and `viewport_height`, and generalized `/api/browser/action` to switch cleanly to any registered backend.
  - Added an interactive **Browser Priority Order** editor in `SetupView` (reorder up/down, remove, add engine, reset default, live `ready` / `not found` status pills) plus controls for `mute_audio_in_gui`, `block_images_in_headless`, `allow_private_lan`, `idle_timeout_secs`, `viewport_width`, and `viewport_height` following Zenko's strict 60/30/10 theme tokens.
- **Bounded `wait_ms` Delay in `zbrowser(action="wait_for")` (`crates/zenko-tools/src/browser_tool.rs`):**
  - Added bounded `wait_ms` (`100..=15000`) to `wait_for` so agents wait for ads, media, or async UI transitions inside `zbrowser` without resorting to `shell_exec("sleep")` or triggering workspace shadow checkpoints.

### Fixed
- **Silent Audio in GUI Mode (`crates/zenko-core/src/{constants,config}.rs`, `crates/zenko-browser/src/{backend,cdp,bidi}.rs`, `crates/zenko-webkit/src/{ffi,engine}.rs`):** Removed `--mute-audio` from shared `ZBROWSER_LOW_RAM_FLAGS` so Chromium/Firefox/Zenko Browser play audible media in GUI mode by default (`mute_audio_in_gui = false`), while remaining muted in headless mode; added `--autoplay-policy=no-user-gesture-required` in GUI Chromium and `webkit_settings_set_media_playback_requires_user_gesture(FALSE)` in `zenko-webkit` GUI.
- **Untrusted Synthetic Clicks Blocking Media Autoplay (`crates/zenko-browser/src/{backend,cdp,bidi,lib}.rs`, `crates/zenko-tools/src/browser_tool.rs`):** `zbrowser(action="click")` now defaults to trusted OS-level compositor clicks (`click_smart`) on CDP and Firefox BiDi whenever the target element is visible and unoccluded, falling back cleanly to DOM JS click only if needed.
- **Unclickable `[axN]` Accessibility Tree Refs (`crates/zenko-browser/src/{axtree,backend,cdp,lib}.rs`):** Cached `axN -> backendDOMNodeId` per active page (cleared on navigation/reload/tab switch) so `zbrowser(action="click", ref="axN")` scrolls via `DOM.scrollIntoViewIfNeeded`, resolves box coordinates via `DOM.getBoxModel`, and dispatches a trusted compositor click.
- **Stale Overlay Banner & Off-Screen Video Scroll Clipping (`crates/zenko-browser/src/{bridge.js,lib.rs}`):** Auto-faded the `"Zenko Browser · ..."` toast banner after 2.4s, hid it automatically before `screenshot()`, and replaced unconditional `scrollIntoView({block:'center'})` with viewport-aware `ensureInViewport()` (`block:'nearest'` only when out of view).
- **`zbrowser` Schema Bloat & `zsearch` Token Economy Soft-Pruning (`crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-core/src/{constants,registry}.rs`):** Tightened `zbrowser` tool & parameter descriptions (~50% smaller per-turn schema budget) while preserving all actions/parameters, protected `zsearch`, `zcrawl`, and `zbrowser` in `ECONOMY_PROTECTED_CORE_TOOLS`, and refreshed `zbrowser-automation.md`.

## [0.0.73] - 2026-11-30

Completed **Phase 11 (Full Legitimate Parity Across Remaining Web, Scraping, Browser & QA Projects — `Scrapling`, `Crawl4AI`, `Crawlee`, `Agent-Browser`, `Browser-Harness`, `Netzhaut`, `Page-Agent`, and `Kitesurf`)** — all in 100% pure Rust with zero new external Cargo dependencies and zero regex.

### Added
- **Scrapling & Crawl4AI Upgrades (`crates/zenko-tools/src/zcrawl/{dom,structured,mod}.rs`, `crates/zenko-core/src/{constants,types}.rs`):**
  - Extended pure-Rust flat-arena CSS selector engine (`dom.rs`) with balanced-parenthesis **`:not(...)`**, **`:has(...)`** (descendant & direct-child `>`), **`:contains("text")`**, **`:first-of-type`**, **`:last-of-type`**, **`:nth-of-type(N)`**, and **`:empty`** pseudo-selectors.
  - Added deterministic media quality scoring (`ExtractedMediaItem` for `<img>`/`<video>`/`<source>` filtering `1x1` trackers/spacers) and RFC 4180 CSV serialization (`tables_to_csv`, `records_to_csv`) in `structured.rs`.
  - Added `zcrawl(export_format="json"|"jsonl"|"csv")` dataset export under `hub:artifacts/scrapes/<slug>.<ext>` with Vault secret scrubbing across all formats.
  - Added Crawl4AI-style **Virtual Scroll / infinite-scroll capture** (`virtual_scroll=true`, `scroll_steps=1..20`) in both `zbrowser(action="scroll")` and `zcrawl` browser renders, plus rendered DOM HTML extraction so `extract_schema`, `selector`, `similar_to`, `adaptive`, `structured`, and outbound link discovery now work seamlessly on live JS-rendered SPAs.
- **Agent-Browser, Browser-Harness & Netzhaut Upgrades (`crates/zenko-browser/src/{png_diff,har,backend,cdp,lib}.rs`, `bridge.js`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Added first-class **`zbrowser(action="emulate")`** with declarative `ZBROWSER_DEVICE_PRESETS` (`desktop`, `laptop`, `tablet`, `mobile`, `iphone`, `pixel`, `reset`), `timezone`, `locale`, `geolocation` (`latitude`/`longitude`/`accuracy`), `color_scheme` (`light`/`dark`), and `reduced_motion`.
  - Added nested iframe control via **`zbrowser(action="frame", frame_op="list"|"select"|"main")`** using CDP `Page.getFrameTree` + `Page.createIsolatedWorld` execution contexts so all `zbrowser` bridge actions seamlessly target nested iframes.
  - Added pure-Rust RFC 2083 **PNG visual pixel-diff engine** (`crates/zenko-browser/src/png_diff.rs`, using workspace `flate2`) wired into `zbrowser(action="diff", visual=true, diff_op="baseline"|"compare", tolerance=...)` generating Zenko Vermilion (`#ea5829`) diff PNGs under `hub:media/images/`.
  - Added pure-Rust **HAR 1.2 network trace builder** (`crates/zenko-browser/src/har.rs`) wired into `zbrowser(action="network", export_name=...)` exporting secret-scrubbed `.har` archives under `hub:artifacts/traces/<slug>.har` (`HUB_SUBDIR_ARTIFACTS_TRACES`).
  - Added Netzhaut-style **page-wide layout & WCAG 2.1 AA contrast audit** (`zbrowser(action="inspect", audit=true)`) detecting horizontal overflow, clipped text, broken images, overlapping interactive controls, small touch targets (`<24px`), missing labels, and low text contrast ratios.
  - Upgraded `zbrowser(action="scroll", ref="@eN")` to walk up and scroll the nearest inner overflow container (`overflow-y: auto|scroll|overlay`) when targeting elements inside scrollable panels.
- **Crawlee & Kitesurf Resilience & Parallelism (`crates/zenko-tools/src/zcrawl/{resilience,mod}.rs`, `crates/zenko-core/src/config.rs`):**
  - Added persisted **dead-letter failed-URL retry queue** inside `CrawlCheckpoint` (`zcrawl(checkpoint_id=..., retry_failed=true)`).
  - Added `ProxyClientPool` round-robin egress rotation for operator-configured `[web_search].proxy_urls`.
  - Upgraded `zcrawl(render_mode="browser")` to use Kitesurf-style bounded multi-tab worker slots (`ZCRAWL_BROWSER_POOL_MAX_TABS = 3`).
- **Updated Built-In Skills (`crates/zenko-core/src/registry.rs`):** Refreshed `design-taste-frontend.md`, `zbrowser-automation.md`, and `zcrawl-scraping.md` (strictly ASCII) to cover emulation, iframe targeting, layout/WCAG audits, visual pixel-diff, HAR traces, virtual scroll, extended CSS selectors, dead-letter retries, and JSONL/CSV exports.

## [0.0.72] - 2026-11-30

Completed **Phase 10 (`searchxyz`, `flutterff-rs`, and `searxng-mcp` Full Native Rust Parity)** — adding pure-Rust bounded PDF extraction, `sitemap.xml` / `sitemap_index.xml` / `.xml.gz` seeding, portable jailed research bundles, full SearXNG query & answer/infobox/suggestion parity, three new zero-key connectors (`pypi`, `semantic_scholar`, `pubmed`), and full `flutterff-rs` WebKit2GTK RAM diet + in-window GUI takeover bar.

### Added
- **Full `varlabz/searxng-mcp` Parity & 3 New Zero-Key Connectors (`crates/zenko-core/src/{constants,types,registry}.rs`, `crates/zenko-tools/src/{web_search.rs,zsearch/{connectors,mod}.rs}`):**
  - Extended `zsearch` with `pageno` (`1..=5`), `language`, and `safesearch` (`0`/`1`/`2`) parameters (included cleanly in SQLite query cache keys), forwarding `categories`, `pageno`, `time_range`, `language`, `safesearch`, and pass-through `engines` to `SearxngConnector`.
  - Added `parse_searxng_full_json` and `SearchConnector::search_full` parsing SearXNG `answers`, `infoboxes`, `suggestions`, and `publishedDate`, sanitized and rendered cleanly in `zsearch` output & metadata.
  - Added zero-key structured Tier-0 connectors **`pypi`** (`PyPiConnector`), **`semantic_scholar`** (`SemanticScholarConnector` with citation counts & pagination), and **`pubmed`** (`PubMedConnector` via NCBI E-utilities), wired into `ZSEARCH_ENGINE_REGISTRY` and `ZSEARCH_CATEGORY_REGISTRY`.
- **`aswin402/searchxyz` Completion: Pure-Rust PDF Extractor, Sitemap Seeding & Portable Research Bundles (`crates/zenko-tools/src/zsearch/{pdf,extract,mod}.rs`, `crates/zenko-tools/src/zcrawl/{robots,mod}.rs`, `crates/zenko-memory/src/sqlite/web_research.rs`):**
  - Created pure-Rust, zero-regex bounded PDF text extractor (`crates/zenko-tools/src/zsearch/pdf.rs`) decoding uncompressed and `/FlateDecode` zlib streams (`flate2` pure-Rust backend already in `Cargo.lock`), literal escapes/octal, UTF-16BE hex strings, and `TJ` kerning arrays — wired automatically into both `zsearch(read_top=...)` and `zcrawl`.
  - Extended `RobotsRules` (`crates/zenko-tools/src/zcrawl/robots.rs`) with global `Sitemap:` parsing, pure-Rust `<urlset>` + `<sitemapindex>` + `.xml.gz` decoding, and `zcrawl(use_sitemap=true)` frontier seeding.
  - Added `zsearch_recall` actions `export_bundle` and `import_bundle` jailed strictly under `hub:artifacts/research/<slug>.json` (`HUB_SUBDIR_ARTIFACTS_RESEARCH`) with Vault secret scrubbing on export and untrusted markup sanitization on import.
- **`aswin402/flutterff-rs` Completion: Deep WebKit2GTK RAM Diet & In-Window GUI Takeover Bar (`crates/zenko-browser/src/webkit.rs`, `crates/zenko-webkit/src/{ffi,engine}.rs`):**
  - Applied declarative `ZBROWSER_WEBKIT_RAM_DIET_ENV` (`JavaScriptCoreUseBMalloc=0`, `MALLOC_ARENA_MAX=2`, `JSC_forceRAMSize=134217728`, `G_SLICE=always-malloc`) on every launched `zenko-webkit` sidecar.
  - Dynamically loaded optional `WebKitMemoryPressureSettings` (`limit=192MB`, conservative `0.50`, strict `0.75`, kill disabled) and libc `malloc_trim(0)` (called on `close_tab` and `suspend_tab`) via `dlopen`/`dlsym`.
  - Added an in-window GTK3 `HeaderBar` in GUI mode displaying **Zenko Browser** status (`Zenko Active` / `Human Control Active`) with a live **Take Over / Hand Back to Zenko** toggle button.

## [0.0.71] - 2026-11-30

Hardened **Zero-Hardcoding & Declarative Dispatch Discipline** across `zenko-core`, `zenko-browser`, and `zenko-tools` following a full audit of Phase 8 & Phase 9 modules.

### Changed
- **Centralized All Remaining Tables & Scoring Weights (`crates/zenko-core/src/constants.rs`):** Moved local constant arrays and numeric scoring weights out of `axtree.rs`, `dom.rs`, `adaptive.rs`, `html_md.rs`, `zcrawl/mod.rs`, and `zenko-browser/src/lib.rs` into single-source-of-truth constants (`ZBROWSER_AXTREE_*`, `ZBROWSER_NAV_CONTEXT_ERROR_MARKERS`, `ZCRAWL_VOID_HTML_TAGS`, `ZCRAWL_RAW_TEXT_TAGS`, `ZCRAWL_VOLATILE_TOKEN_PREFIXES`, `ZCRAWL_FIT_BOILERPLATE_CUES`, `ZCRAWL_ADAPTIVE_WEIGHT_*`, `ZCRAWL_ADAPTIVE_PEER_BAND`, and `ZCRAWL_SCORE_*`).
- **Declarative Table & `match` Dispatch Refactor (`crates/zenko-browser/src/{lib,axtree}.rs`, `crates/zenko-tools/src/zcrawl/{dom,mod,structured}.rs`):** Replaced the 6-branch imperative `if/else if` engine ladder and duplicated GUI fallbacks in `resolve_effective_backend` with declarative priority tables (`HEADLESS_AUTO_PRIORITY` / `VISUAL_AUTO_PRIORITY`) + `select_first_available`; deduplicated adaptive save/relocate logic into a shared `resolve_nodes_with_adaptive` helper; converted remaining `else if` chains in `wildcard_match_ci`, `parse_compound_selector`, `parse_attr_selector`, `structured.rs`, and `zcrawl/mod.rs` to pure `match` dispatch (zero regex across the entire web/browser/crawl stack).

## [0.0.70] - 2026-11-30

Completed **Phase 9 of ZCrawl 2.0 (`BestFirst` Priority Deep Crawling, Pure-Rust Flat-Arena DOM & Zero-LLM CSS Schema Extraction, Scrapling-Style Adaptive Self-Healing Element Relocation & `find_similar`, Crawl4AI Fit Markdown Pruning & Numbered Citation Footnotes, Resumable SQLite Crawl Checkpoints, Jailed JSON Dataset Export & Built-In `zcrawl-scraping.md` Skill)** — synthesizing the best ideas from `unclecode/crawl4ai`, `D4Vinci/Scrapling`, and `jethronap/rust-webscraper` in 100% native Rust with zero new Cargo dependencies and zero regex.

### Added
- **Pure-Rust Flat-Arena HTML DOM & Zero-LLM CSS Schema Engine (`crates/zenko-tools/src/zcrawl/dom.rs`, `crates/zenko-core/src/{constants,types}.rs`):**
  - Built a linear-pass flat-arena `DomTree` (bounded by `ZCRAWL_MAX_DOM_NODES`) and zero-regex CSS selector engine supporting tag, `#id`, `.class`, `[attr]`/`=`/`^=`/`$=`/`*=`/`~=`, `:first-child`/`:last-child`/`:nth-child(n)`, comma lists, and descendant/child/sibling combinators (` `, `>`, `+`, `~`).
  - Implemented Crawl4AI-style declarative `extract_schema` (`CssExtractSchema`: `base_selector` + typed `text`/`attribute`/`list`/`attr_list`/`nested` fields with automatic relative URL resolution) and `rust-webscraper`-style quick `selector` extraction (`[{tag, text, attrs}]`).
- **Scrapling-Style Adaptive Self-Healing Element Fingerprinting, Relocation & `find_similar` (`crates/zenko-tools/src/zcrawl/adaptive.rs`):**
  - Implemented `ElementFingerprint` persisting stable tag, attributes (`ZCRAWL_ADAPTIVE_STABLE_ATTRS`), volatile-hash-filtered CSS classes (`looks_hashed_token`), parent/grandparent context, symmetric repeating-list sibling context, ancestor path LCS, and byte-level text shape into SQLite KV (`zcrawl_adaptive_v1:<host>:<key>`).
  - Added automatic self-healing relocation (`adaptive=true`) with synthesized resilient CSS selectors (`generate_css_selector`) when site redesigns break selectors, plus `similar_to` (`find_similar_elements`) peer card discovery.
- **Crawl4AI Fit Markdown Pruning & Numbered Citation Footnotes (`crates/zenko-tools/src/html_md.rs`, `crates/zenko-tools/src/web.rs`):**
  - Added `prune_to_fit_markdown` (`PruningContentFilter`: block-level visible word density, link ratio, sentence punctuation, and boilerplate cue pruning while preserving code fences, tables, and headings with surviving content) and `markdown_with_citations` (inline links -> `[1]` footnotes + deduplicated `## References` footer), wired into both `zcrawl` and `web_fetch`.
- **Best-First Deep Crawling, Resumable Checkpoints, Jailed JSON Export & Procedural Skill (`crates/zenko-tools/src/zcrawl/{mod,structured}.rs`, `crates/zenko-core/src/registry.rs`):**
  - Upgraded `zcrawl` with polymorphic `CrawlFrontier` (`strategy="best_first"|"bfs"|"dfs"`), anchor-text extraction (`extract_html_links_with_anchors`), and deterministic `KeywordRelevanceScorer` (`score_crawl_candidate`) on a `BinaryHeap` max-heap.
  - Added SQLite KV pause/resume crawl checkpoints (`checkpoint_id` / `reset_checkpoint`) and secret-scrubbed jailed JSON dataset export (`export_name` -> `hub:artifacts/scrapes/<slug>.json`, `HUB_SUBDIR_ARTIFACTS_SCRAPES`).
  - Registered built-in procedural skill **`zcrawl-scraping.md`** in `DEFAULT_SKILL_TEMPLATES` and updated `ZSEARCH_ENVIRONMENT_POLICY` so Zenko's orchestrator and researcher subagents leverage all Phase 9 capabilities automatically.

## [0.0.69] - 2026-11-30

Completed **Phase 8 of ZBrowser & Built-In Procedural Skills (`obscura` 5-Tier Engine Router, Pure-Rust CDP Accessibility Tree Compression & Quiet-Window Settle, Event-Driven CDP Fetch Route Mocking/Blocking, Portable Jailed Session State, Named Structural Snapshot Diffing, Domain Allowlist & Built-In Frontend Taste + ZBrowser Automation Skills)** — synthesizing high-value ideas from `nhrbuilds/flashbrowse`, `h4ckf0r0day/obscura`, `vercel-labs/agent-browser`, `leonxlnx/taste-skill`, and `browser-act/skills` in 100% native Rust with zero new Cargo dependencies.

### Added
- **5-Tier Engine Router (`Obscura` + `Moli` + `Lightpanda` + `CDP` + `WebKit2GTK`) & Headless Tracker Blocking (`crates/zenko-core/src/{constants,types,config}.rs`, `crates/zenko-browser/src/{backend,discovery,cdp,lib}.rs`):**
  - Added `BrowserBackendKind::Obscura` (`obscura serve --port <free>`) with automatic binary discovery (`discover_obscura_binary`) and 5-tier headless `auto` routing (`moli` -> `obscura` -> `lightpanda` -> `cdp` -> `webkit`), automatically escalating to Chromium/WebKit on visual captures (`screenshot`/`pdf`) or GUI mode (`show`).
  - Added `[browser].block_trackers` (default `true`) backed by declarative `ZBROWSER_TRACKER_URL_PATTERNS` combined into CDP `Network.setBlockedURLs` to strip analytics, ad beacons, and telemetry scripts without breaking CSS layout.
- **Pure-Rust CDP Accessibility Tree Compressor, Quiet-Window Stability & Named Snapshot Diffing (`crates/zenko-browser/src/{axtree.rs,cdp.rs,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Created `crates/zenko-browser/src/axtree.rs` implementing zero-regex CDP `Accessibility.getFullAXTree` pruning (`compress_ax_tree`: removes ignored/generic wrappers, deduplicates child `StaticText`, preserves headings/landmarks/interactive controls & ARIA states for 3x–23x token reduction), FNV-1a tree fingerprinting (`fingerprint_text`), two-pointer wildcard matching (`wildcard_match_ci`), and line-level `diff_snapshots`.
  - Added `tree(axtree=true, wait_stable=true)` using quiet-window fingerprint settling so dynamic SPAs are captured cleanly after render quiescence.
  - Added `action="diff"` (`diff_op="baseline"|"compare"`, `name`) to store and compare named structural snapshots before and after UI mutations (read-only in Plan Mode).
- **Event-Driven CDP Fetch Network Mocking/Blocking, Portable Jailed Session State & Domain Allowlist (`crates/zenko-browser/src/{ssrf.rs,cdp.rs,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/SetupView.tsx`):**
  - Added `action="route"` (`route_op="block"|"mock"|"list"|"clear"`, `pattern`, `status_code`, `content_type`, `body`) powered by event-driven CDP `Fetch.enable`/`Fetch.requestPaused` interception in `CdpRpc` (echoing flattened `sessionId` and replying `Fetch.fulfillRequest`/`Fetch.failRequest`/`Fetch.continueRequest` with zero polling).
  - Added `action="state"` (`state_op="save"|"load"|"list"`, `name`) saving and restoring portable browser sessions (URL, cookies, `localStorage`, `sessionStorage`) jailed strictly under `hub:artifacts/browser_states/<slug>.json` (`0o600` permissions on Unix) and re-validating saved URLs through SSRF + domain allowlist checks on load.
  - Added `[browser].allowed_domains` enforced in `ssrf.rs` (`is_host_in_allowed_domains`, exact host + `.domain` suffix matching) across all navigations and state restores, plus accurate read-only vs. mutating classification in `is_zbrowser_args_mutating`.
  - Updated WebUI Settings **ZBrowser Mission Control** (`SetupView.tsx`) with `Obscura`, `Allowed Domains Whitelist`, and `Block analytics & ad trackers (headless)` controls strictly following Zenko's 60/30/10 theme tokens.
- **Built-In Procedural Skills (`crates/zenko-core/src/registry.rs`):**
  - Added `design-taste-frontend.md` (Pre-Code Design Read, calibrated `DESIGN_VARIANCE`/`MOTION_INTENSITY`/`VISUAL_DENSITY` dials, strict 60/30/10 anti-slop discipline, and live `zbrowser` visual/occlusion self-verification) and `zbrowser-automation.md` (Right-Tool Routing Ladder, AXTree/ref Snapshot-Act-Verify loop, `inspect`/compositor recovery, Spaces/state/route mocking, and human-in-the-loop `show` + `ask_user` handoff) to `DEFAULT_SKILLS` for automatic Turn-0 skill routing.
  - Extended the live Chromium E2E test (`live_phase7_cdp_e2e_verifies_inspect_compositor_dialog_downloads_spaces_and_cdp`) to 12 live checks covering AXTree compression + stability settling, named snapshot diffing, event-driven `Fetch` route mocking, and portable `state` save/clear/load roundtrip.

## [0.0.68] - 2026-11-30

Completed **Phase 7 of ZBrowser (`moli` 4-Tier Engine Router, Compositor Mouse/Drag Input, Event-Driven JS Dialogs & Jailed Downloads, Isolated BrowserContext Spaces, DOM/CSS Occlusion Inspection, BYOC `DevToolsActivePort` Discovery & Safe Raw CDP)** — synthesizing the best ideas from `lexmount/moli`, `browser-use/browser-harness`, `citrolabs/ego-lite`, and `dajofrey/Netzhaut` in 100% native Rust.

### Added
- **4-Tier Engine Router (`Moli` + `Lightpanda` + `CDP` + `WebKit2GTK`) & Resource Control (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-browser/src/{backend,discovery,cdp,lib}.rs`):**
  - Added `BrowserBackendKind::Moli` (`moli serve --port <free>`) with automatic binary discovery (`PATH`, `~/.local/bin`, `~/.cargo/bin`, `/usr/local/bin`) and 4-tier headless `auto` routing (`moli` -> `lightpanda` -> `cdp` -> `webkit`), automatically escalating to Chromium/WebKit on visual captures (`screenshot`/`pdf`) or GUI mode (`show`).
  - Replaced hardcoded Chromium blocked-URL literals with declarative `ZBROWSER_BLOCKED_ASSET_PATTERNS` blocking images, video, audio, and web fonts in low-RAM headless extraction sessions.
- **Compositor Input (`click` `(x,y)`/`button`/`double_click`/`compositor` & `drag_drop`) & DOM/CSS Occlusion Inspector (`crates/zenko-browser/src/{cdp.rs,bridge.js,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Added CDP `Input.dispatchMouseEvent` compositor coordinate clicking (piercing cross-origin iframes, closed Shadow DOM, and `<canvas>` UIs) and smooth interpolated multi-step `drag_drop` (`from_ref`/`from_index`/`x,y` -> `to_ref`/`to_index`/`to_x,to_y`).
  - Added `action="inspect"` (`window.__zbrowser.inspect`, bridge `__v: 3`) returning exact bounding boxes (`x`, `y`, `center_x`, `center_y`, `width`, `height`, `in_viewport`), computed CSS styles, and real `document.elementFromPoint` occlusion detection (`occluded` + `occluded_by`).
- **Event-Driven CDP Push Listeners: JS `dialog`, Jailed `downloads` & Safe Raw `cdp` (`crates/zenko-browser/src/{cdp.rs,lib.rs}`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-runtime/src/runtime/mod.rs`, `crates/zenko-cli/src/debug.rs`):**
  - Upgraded `CdpRpc`'s WebSocket reader to capture asynchronous `Page.javascriptDialogOpening`/`Closed` and `Browser.downloadWillBegin`/`downloadProgress` events with zero polling.
  - Added `action="dialog"` (`status`/`accept`/`dismiss` + `prompt_text`) and auto-surfaced active blocking dialogs in status and action receipts.
  - Configured Chromium `Browser.setDownloadBehavior` (`allowAndName`) jailed strictly to `hub:artifacts/downloads/` (`HUB_SUBDIR_ARTIFACTS_DOWNLOADS`), auto-renaming completed GUID files to sanitized filenames and exposing `action="downloads"`.
  - Added `action="cdp"` raw DevTools escape hatch guarded by declarative `ZBROWSER_DENIED_CDP_METHODS` (blocking jail-escape upload/download/filesystem methods) and Vault secret scrubbing.
- **BYOC Auto-Discovery, Tab-Clobber Protection & Isolated BrowserContext Spaces (`crates/zenko-browser/src/{discovery,cdp,lib}.rs`, `crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/SetupView.tsx`):**
  - Added `discover_running_cdp_endpoint()` reading live Chrome/Chromium/Brave/Edge `DevToolsActivePort` files (with 150 ms TCP liveness check) for zero-config `attach` mode, filtered out fake internal targets (`ZBROWSER_IGNORED_URL_PREFIXES`), and guaranteed `attach` mode opens a fresh agent tab rather than clobbering the user's active tab.
  - Added `isolated: true` on `navigate` using CDP `Target.createBrowserContext({disposeOnDetach: true})` so parallel agents can run in cookie/storage-isolated Spaces inside the same browser process.
  - Updated WebUI Settings **ZBrowser Mission Control** (`SetupView.tsx`) with `Moli`, live JS dialog `Accept`/`Dismiss` banner, download counter, and `space` tab badges.
  - Added an end-to-end live Chromium integration test (`live_phase7_cdp_e2e_verifies_inspect_compositor_dialog_downloads_spaces_and_cdp`) verifying all 8 capabilities against a real local HTTP server and headless Chromium.

## [0.0.67] - 2026-11-30

Completed **Phase 5 & Phase 6 of ZBrowser (3-Tier Lightpanda + CDP + WebKit2GTK Routing, Multi-Agent Browser Ergonomics, New Interactive/Export Actions & Live WebUI Mission Control)** — adding zero-paint `lightpanda` CDP discovery and automatic visual escalation, cross-engine proxy support, non-focus-stealing GUI windows, per-session subagent tab workspace isolation, idle background tab suspension with transparent restore, stable `@e1` DOM refs, `hover`, jailed `upload_file`, redacted `cookies`, `pdf` export to `hub:artifacts/`, Linux `/proc` process-tree RSS telemetry, and a live WebUI Browser Mission Control panel.

### Added
- **3-Tier Engine Router & Cross-Engine Proxy Support (`crates/zenko-core/src/{constants,types,config}.rs`, `crates/zenko-browser/src/{backend,discovery,cdp,webkit,lib}.rs`):**
  - Added `BrowserBackendKind::Lightpanda` (`auto` -> `lightpanda` zero-paint headless CDP -> `cdp` Chromium -> `webkit` native Linux sidecar) with automatic `lightpanda` binary discovery (`PATH` / `~/.local/bin` / `/usr/local/bin`), `lightpanda serve --host 127.0.0.1 --port <free>` process management, and automatic transparent tab-preserving escalation to Chromium/WebKit whenever `screenshot`, `pdf`, or `show` (GUI) is requested.
  - Added `[browser].proxy_url` applied consistently across Chromium (`--proxy-server`), WebKit2GTK (`http_proxy`/`https_proxy`/`all_proxy`), and Lightpanda (`--proxy`).
  - Added Linux `/proc/<pid>/status` process-tree `VmRSS` aggregation (`measure_process_tree_rss_mb`) reporting live `rss_mb` across browser parent + renderer subprocesses.
- **Zero-Focus-Stealing GUI & Multi-Agent Tab Governance (`crates/zenko-webkit/src/{ffi,main,engine}.rs`, `crates/zenko-browser/src/{bridge.js,lib.rs}`):**
  - Dynamically loaded `gtk_window_set_focus_on_map` in `zenko-webkit` (`--no-focus-steal`, `[browser].no_focus_steal = true` default) so GUI browser windows never steal desktop keyboard focus on open while staying clickable for human logins/CAPTCHAs.
  - Added per-session/subagent tab `workspace` tagging (defaulting to `ctx.session_id`) so parallel subagents automatically receive isolated tabs without clobbering each other's active page.
  - Added `suspend_idle` (plus configurable `[browser].tab_suspend_secs = 120`) unloading idle background tabs to `about:blank` across both CDP (`Target.attachToTarget` -> `Page.navigate` -> `Target.detachFromTarget`) and WebKit2GTK (`suspend_tab` RPC) while preserving saved URLs/titles and transparently restoring them on `switch_tab`.
- **Stable `@e1` Element Refs & High-Value `zbrowser` Actions (`crates/zenko-browser/src/bridge.js`, `crates/zenko-tools/src/browser_tool.rs`):**
  - Upgraded `bridge.js` (`__v: 2`) with `WeakMap`-backed stable element refs (`[0] @e1 link "Next →"`) accepted via `ref` across `click`, `hover`, `type`, `fill_form`, `select`, `scroll`, and `upload_file` (zero regex).
  - Added `hover` (pointer + mouse hover sequence with inline `ui_diff`), `upload_file` (strictly jailed through `resolve_readable_path` + CDP `DOM.setFileInputFiles`), `cookies` (`list` redacting sensitive token names as `[REDACTED]` by default + Vault scrubbing, and `clear`), `pdf` (CDP `Page.printToPDF` saved to `hub:artifacts/zbrowser_<ts>.pdf`), and `suspend_idle`, with accurate Plan Mode read-only vs. mutating classification in `is_zbrowser_args_mutating`.
- **Live WebUI Browser Mission Control (`crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/SetupView.tsx`):**
  - Extended `/api/browser/status`, `/api/browser/config`, and `/api/browser/action` (`suspend_idle`, `lightpanda`, `proxy_url`, `no_focus_steal`, `tab_suspend_secs`, live `rss_mb`, `suspended_tab_count`, `workspaces`, `last_action`, per-tab metadata).
  - Upgraded the Settings **ZBrowser** card into a live Mission Control panel displaying engine, live `MB RSS` badge, last action, open tabs with workspace/suspended badges, `GUI` / `Headless` / `Suspend Idle` / `Close` buttons, 3-tier engine selector, proxy URL, idle-tab suspend seconds, and `No focus steal (GUI windows)` toggle following Zenko's 60/30/10 theme tokens.

### Fixed
- Synced `browserBackend` cleanly in `SetupView.tsx`'s `config?.browser` effect so saved engine selections always reflect immediately on reload.

## [0.0.66] - 2026-11-30

Introduced **Phase 4 (`zcrawl` + Crawlee Adaptive Resilience + Lightpanda-Style Structured Extraction)** — a native 100%-Rust, zero-regex multi-page site crawler with `/proc` CPU/RAM autoscaling, learned per-domain Static-HTTP vs. JS-Browser routing, per-domain session/backoff pooling, cached RFC 9309 `robots.txt` compliance, zero-regex JSON-LD/OpenGraph/HTML table extraction, and automatic SQLite FTS5 indexing into `zsearch_recall`.

### Added
- **New `crates/zenko-tools/src/zcrawl/` Subsystem (`mod.rs`, `structured.rs`, `robots.rs`, `resilience.rs`):**
  - Registered eager **`zcrawl`** (`ToolSet::Web`, `RiskLevel::Safe`, read-only Plan Mode & `Read-Less` preserved, allowlisted on `explorer`/`architect`/`researcher` subagents, wired into WebUI search cards and Tier-1 `ZSEARCH_ENVIRONMENT_POLICY`).
  - Built bounded BFS frontier crawling (`max_pages`, `max_depth`, `same_domain`, zero-regex `CompiledGlob` `include_glob`/`exclude_glob`, canonical deduplication, and BM25 multi-page excerpt packing when `query` is provided), automatically indexing all crawled pages into SQLite FTS5 (`zsearch_recall`).
  - Built Crawlee-inspired resilience (`resilience.rs`): `/proc/meminfo` & `/proc/loadavg` `AutoscaledPool` dynamic concurrency governor and per-domain `DomainSessionPool` (cookie jar + `429`/`503` `Retry-After` jitter backoff).
  - Built zero-regex RFC 9309 `robots.txt` parser & SQLite cache (`robots.rs`, `web_robots_cache`) honoring `Allow`/`Disallow` longest-match rules, wildcards, and `Crawl-delay`.
  - Built zero-regex structured data extractor (`structured.rs`) harvesting Schema.org `application/ld+json` (`@graph` aware), OpenGraph, Twitter Cards, canonical/RSS/Atom feeds, HTML `<table>` grids, and outbound links.
- **Learned Per-Domain Render Profiles & Live DOM Structured Extraction (`crates/zenko-memory/src/sqlite/web_research.rs`, `crates/zenko-tools/src/zsearch/extract.rs`, `crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-browser/src/bridge.js`):**
  - Added idempotent SQLite `web_domain_profiles` table learning whether each host succeeds via static HTTP or requires JS rendering so `zsearch` and `zcrawl` skip wasted static round-trips on known SPAs automatically.
  - Extended `zbrowser(action="extract")` with `format="markdown" | "structured" | "both"` backed by `window.__zbrowser.extractStructured()` for live JS-rendered JSON-LD, OpenGraph, feeds, and HTML tables.

### Fixed
- **Multi-`<article>` Readability Preservation & RFC 3986 Dot-Segment Normalization (`crates/zenko-tools/src/html_md.rs`, `crates/zenko-browser/src/bridge.js`):**
  - Fixed `extract_primary_content_region` (and `bridge.js` `extractMarkdown`) to prefer `<main>` over `<article>` and only isolate a single `<article>` when it accounts for ≥70% of all article markup on the page — preventing catalog/feed pages with multiple sibling `<article>` cards from dropping all cards after the first.
  - Added stack-based RFC 3986 dot-segment collapsing (`./`, `../`) to `html_md::resolve_href` so relative links resolve cleanly for both Markdown extraction and `zcrawl` URL deduplication.

## [0.0.65] - 2026-11-30

Introduced **Phase 3 of ZBrowser (`zenko-webkit`)** — an ultra-light native Linux WebKit2GTK-4.1 sidecar binary behind `BrowserBackend` with dynamic `dlopen` bindings (zero new external crate dependencies, zero compile-time GTK/WebKit headers required), framed NDJSON stdio RPC, private `Xvfb -displayfd 1` headless framebuffer isolation, persistent SQLite cookies, and seamless live `cdp` ↔ `webkit` switching.

### Added
- **New `crates/zenko-webkit/` Sidecar Crate (`ffi.rs`, `protocol.rs`, `engine.rs`, `main.rs`):**
  - Built a standalone native Rust binary (`zenko-webkit`) using runtime `dlopen`/`dlsym` bindings to `libwebkit2gtk-4.1`, `libjavascriptcoregtk-4.1`, `libgtk-3`, `libgdk-3`, `libcairo`, `libglib-2.0`, and `libgobject-2.0` so Zenko compiles cleanly across all OSes/CI environments without `-dev` packages or `gtk-rs` crate bloat.
  - Implemented an event-driven GTK3 + WebKit2GTK-4.1 multi-tab `GtkNotebook` engine communicating over strict 1-line NDJSON stdio pipes (zero open TCP ports), with persistent per-profile `WebKitWebsiteDataManager` + SQLite cookies, automatic `bridge.js` user-script injection at document start, native `webkit_web_view_call_async_javascript_function` Promise resolution, deterministic `load-changed` (`WEBKIT_LOAD_STARTED` → `WEBKIT_LOAD_FINISHED`) navigation waiters, and in-memory Cairo PNG viewport & full-document snapshots.
  - Added `--check` self-verification flag and clean EOF/`shutdown` exit via `gtk_main_quit()`.
- **Multi-Engine `WebKitBackend`, Discovery & Live Switching (`crates/zenko-browser/src/{webkit,discovery,lib}.rs`, `crates/zenko-core/src/{constants,types,config}.rs`):**
  - Added `BrowserBackendKind` (`auto`, `cdp`, `webkit`), `[browser].backend` config field, `configured_backend` / `available_backends` runtime status metadata, and declarative `.so`/sidecar/`Xvfb` discovery.
  - Implemented `WebKitBackend` behind `BrowserBackend` with atomic `Xvfb -displayfd 1` virtual framebuffer isolation in headless mode (`GDK_BACKEND=x11`, `GDK_GL=disable`, `WEBKIT_DISABLE_COMPOSITING_MODE=1`, `WEBKIT_DISABLE_DMABUF_RENDERER=1`, `kill_on_drop`), preserving open HTTP(S) tab URLs across both `headless` ↔ `gui` and `cdp` ↔ `webkit` transitions.
  - Extended navigation-on-click context-reset recovery to catch WebKitGTK 2.52 `"completion handler no longer reachable"` / `"frame load interrupted"` errors seamlessly.
- **Tool Schema, Build Script & WebUI Controls (`crates/zenko-tools/src/browser_tool.rs`, `crates/zenko-webui/src/api/mcp_lsp.rs`, `webui/src/components/views/SetupView.tsx`, `scripts/build.sh`):**
  - Exposed optional `backend` (`auto` | `cdp` | `webkit`) on `zbrowser(action="open")`, `PUT /api/browser/config`, `POST /api/browser/action`, and the WebUI Settings **ZBrowser** card with live engine & ready-backends indicators.
  - Updated `scripts/build.sh` (`build`, `release`, `dev`) to compile `zenko-webkit` alongside `zenko` automatically.

## [0.0.64] - 2026-11-30

Introduced **ZBrowser (`zbrowser`)** — Zenko's native 100%-Rust, dual-mode (Headless + GUI + Attach) autonomous agent browser powered by a pure-Rust Chrome DevTools Protocol (CDP) client, an embedded zero-regex semantic DOM bridge (`bridge.js`), event-driven idle auto-hibernation to `0 MB RAM`, automatic JS-SPA escalation from `zsearch`, and live WebUI controls.

### Added
- **New `crates/zenko-browser/` Crate (`backend.rs`, `cdp.rs`, `bridge.js`, `discovery.rs`, `ssrf.rs`, `lib.rs`):**
  - Defined a clean `BrowserBackend` trait (`backend.rs`) so Phase 3 native WebKit2GTK sidecars plug in without changing tool or runtime wiring.
  - Built a pure-Rust multiplexed CDP WebSocket backend (`cdp.rs`) using `tokio-tungstenite` (zero Node.js, zero Playwright runtime, zero OpenSSL) with automatic Chromium / `chrome-headless-shell` binary discovery (`discovery.rs`), low-RAM launch flags, persistent isolated profiles, multi-tab management, and `kill_on_drop` + `Browser.close` cleanup.
  - Embedded a zero-regex `window.__zbrowser` DOM bridge (`bridge.js`) providing Dehydrated Semantic Trees (`[0],[1]` interactive/heading indices piercing open Shadow DOM and same-origin iframes), differential `tree(diff=true)` and inline `ui_diff` action receipts, Prune4Web `query`/`role`/`viewport_only` filters, clean Markdown `extract`, framework-safe native value setters for React/Vue/Angular/Svelte, batch `fill_form` (including smart radio/checkbox value matching), MutationObserver `wait_for`, 60-entry `fetch`/`XHR` & `console` ring buffers, password/card `[MASKED]` redaction, full-page & viewport Set-of-Mark `#ea5829` screenshot badges, and subtle GUI live banner/pulse highlights.
  - Added `BrowserManager` (`lib.rs`) with lazy on-demand startup, event-driven idle auto-hibernation (`0 MB RAM` when idle), live Headless ↔ GUI switching (`show`/`hide`) preserving open tabs and profile cookies, seamless navigation-on-click CDP context-reset recovery, zero-regex SSRF URL validation (`ssrf.rs`, blocking `file://`/`chrome://`/`javascript:` and cloud metadata endpoints), and Vault secret scrubbing across all bridge responses.
- **Unified `zbrowser` Tool, SPA Escalation & Orchestrator Wiring (`crates/zenko-core/`, `crates/zenko-tools/`, `crates/zenko-runtime/`, `crates/zenko-memory/`, `crates/zenko-cli/`):**
  - Centralized all `zbrowser` constants, actions, display modes, SPA shell markers, sensitive-action keywords, low-RAM flags, `BrowserConfig`, `ResourceLockKey::Browser`, and Tier-1 `ZBROWSER_ENVIRONMENT_POLICY` in `zenko-core` & `zenko-memory` (zero hardcoding, zero `/commands`).
  - Registered eager `zbrowser` (`crates/zenko-tools/src/browser_tool.rs`) with Plan Mode action-level read-only vs. mutating enforcement (`is_zbrowser_args_mutating`), sensitive-click confirmation gate (`confirm_sensitive`), `Read-Less` preservation for semantic trees & `ui_diff`, and subagent allowlisting (`explorer`, `architect`, `researcher`).
  - Wired automatic JS-SPA escalation in `zsearch(read_top=...)` (`crates/zenko-tools/src/zsearch/{extract,mod}.rs`): when static HTTP returns an empty JS shell (`#root`/`#app`/`__NEXT_DATA__`), `zsearch` seamlessly renders it via headless `zbrowser` and closes the ephemeral tab.
- **WebUI Browser API & Settings Control Card (`crates/zenko-webui/src/api/mcp_lsp.rs`, `crates/zenko-webui/src/lib.rs`, `webui/src/components/views/SetupView.tsx`):**
  - Added `GET /api/browser/status`, `PUT /api/browser/config`, and `POST /api/browser/action` (`show`/`hide`/`close`/`status`).
  - Added a live **ZBrowser** control card in Settings (`SetupView.tsx`) displaying runtime status (`Hibernated · 0 MB RAM` / `Running`), one-click `GUI` / `Headless` / `Close` controls, default mode selector, custom binary/CDP endpoint inputs, and `auto_escalate_spa` / `allow_localhost` toggles strictly following 60/30/10 theme tokens.

## [0.0.63] - 2026-11-30

Introduced **ZSearch (`zsearch` & `zsearch_recall`)** — Zenko's native 100%-Rust, zero-regex, zero-hardcoding parallel metasearch engine with category-routed structured APIs, Weighted Reciprocal Rank Fusion, per-engine circuit breakers, Readability Markdown extraction, BM25 token-budget excerpt packing, and zero-RAM SQLite FTS5 local research caching.

### Added
- **Declarative ZSearch Registries & Constants (`crates/zenko-core/src/{constants,registry,types,config}.rs`):**
  - Centralized all engine URLs, RRF/BM25/circuit-breaker/TTL parameters, readability boilerplate skip lists, API stopword tables, `ZSearchCategory` (`auto`, `general`, `it`, `science`, `news`, `finance`, `videos`), `ZSEARCH_ENGINE_REGISTRY` (15 engines), `ZSEARCH_CATEGORY_REGISTRY`, and Tier-1 `ZSEARCH_ENVIRONMENT_POLICY`.
  - Extended `WebSearchConfig` with backward-compatible defaults (`cache_ttl_secs`, `max_concurrent_engines`, `max_read_pages`, `default_category`) and `ToolAvailabilityContext` with `web_search_enabled` so `zsearch` exposes eagerly when enabled and hides cleanly (0 wasted tokens) when disabled.
- **Native Parallel Metasearch, RRF Fusion & Extractors (`crates/zenko-tools/src/zsearch/{mod,connectors,fusion,extract,circuit,xml_fsm}.rs`, `crates/zenko-tools/src/html_md.rs`):**
  - Implemented `SearchConnector` trait + pure `match` dispatch across 15 engines: Tier-0 structured APIs (`wikipedia`, `github`, `crates_io`, `npm`, `stackexchange`, `arxiv`, `crossref`, `hackernews`, `google_news`, `bing_news`, `yahoo_finance` with live Yahoo Chart quotes) + Tier-1 general web engines (`duckduckgo` HTML + Lite fallback, `searxng`, `tavily`, `brave`).
  - Added deterministic zero-regex XML/RSS/Atom/TimedText parser (`xml_fsm.rs`), URL canonicalization & tracking-param stripping, Weighted Reciprocal Rank Fusion with multi-engine consensus boost (`fusion.rs`), and per-engine health/cooldown circuit breaker (`circuit.rs`).
  - Added Readability-focused `html_to_readable_markdown` + `strip_html_tags_text_only` (`html_md.rs`), concurrent SSRF-safe `read_top` page reader with `crates.io` JSON+README, GitHub raw `README.md`, and YouTube captions fast-paths, Markdown-header-aware chunking, and Okapi BM25 token-budget excerpt packing (`extract.rs`).
- **Zero-Idle-RAM SQLite FTS5 Research Cache & Recall (`crates/zenko-memory/src/sqlite/{web_research,mod}.rs`):**
  - Added idempotent SQLite tables (`web_search_cache`, `web_research_pages`, `web_research_chunks`, and `web_research_fts` with `porter unicode61` tokenizer) reusing Zenko's existing SQLite WAL database for sub-millisecond offline recall via `zsearch_recall` (`search`, `stats`, `delete_source`, `clear`).
- **Orchestrator, CLI Debug, Read-Less & WebUI Wiring (`crates/zenko-tools/src/{lib,web_search,web}.rs`, `crates/zenko-runtime/src/`, `crates/zenko-cli/src/debug.rs`, `crates/zenko-webui/src/`, `webui/src/`):**
  - Registered eager `zsearch`, deferred `zsearch_recall`, and backward-compatible `web_search` backed by the shared `ZSearchEngine`; granted `zsearch`/`zsearch_recall` to `explorer`, `architect`, and `researcher` subagent roles; added `ZSEARCH_ENVIRONMENT_POLICY` to Tier-1 prompt snapshots (zero `/commands`).
  - Added `GET /api/web-search/stats` and `DELETE /api/web-search/cache`, wired `zsearch`/`zsearch_recall` into WebUI smart search cards (`webui/src/lib/elements.ts`) & `SetupView.tsx`, and registered Phase 7/9 tools in `zenko debug tool`.

### Fixed
- **Prevented `Read-Less` Build-Log Over-Compression on Web Research (`crates/zenko-runtime/src/read_less/mod.rs`, `crates/zenko-core/src/constants.rs`):**
  - Excluded Markdown web research tools (`zsearch`, `zsearch_recall`, `web_fetch`, `web_search`) from the `build_log` head/tail line dropper so financial tables, citations, and BM25-packed excerpts are never truncated mid-research.
- **Upgraded `web_fetch` Markdown Extraction (`crates/zenko-tools/src/web.rs`):**
  - Routed `web_fetch(format="markdown")` through `html_to_readable_markdown` to strip navbars, cookie banners, sidebars, and footers automatically.

## [0.0.62] - 2026-11-30

Decluttered the prompt composer, moved Model Thinking inside the Select Model menu, moved Streaming ON/OFF to Settings with flexible Chatbox / Right Dock placement, cleaned up Dashboard operations panels, upgraded Tool Latency & Model Spend to interactive ECharts visualizations, expanded custom input cursors to 8 styles, and restructured Appearance Studio into cleanly separated hierarchical sub-components with dedicated live previews.

### Changed
- **Model Thinking Inside Select Model Menu (`webui/src/components/chat/{ModelPicker,ThinkingControl,PromptComposer}.tsx`):**
  - Embedded the 5-level Model Thinking selector (`Auto` / `Fast` / `Balanced` / `Deep` / `Max`) directly inside the Select Model popover across all picker layouts (`drilldown`, `split_pane`, `compact_inline`, `rareui_picker`), removing the extra standalone pill from the composer bar while showing a compact depth badge inside the trigger pill when pinned.
- **Streaming ON/OFF in Settings & Flexible Chatbox / Right Dock Control Placement (`crates/zenko-core/src/ui.rs`, `crates/zenko-webui/src/api/setup_gateways.rs`, `webui/src/components/views/SetupView.tsx`, `webui/src/components/beui/FloatingDock.tsx`, `webui/src/App.tsx`):**
  - Added a live **Response Streaming (`ON` / `OFF`)** toggle in Settings (`SetupView`) backed by `POST /api/setup` (`enable_streaming`) and hid `show_streaming_toggle` from the default Chatbox composer (`false` by default).
  - Added optional quick controls (`show_streaming_toggle`, `show_zmode_control`, `show_policy_control` — all hidden by default) to `RightMenubarSlotConfig` and `FloatingDock` across all 6 dock styles so users can place Streaming, ZMode, and Execution Policy in the Chatbox, in the Right Dock, or hide them freely.
- **Dashboard Cleanup & Visual Analytics Charts (`webui/src/components/views/DashboardView.tsx`, `crates/zenko-core/src/ui.rs`):**
  - Removed the embedded `Async Subagents & Git Worktrees`, `ZenkoTasks Control Plane`, and `Categorized Flight Recorder` panels from Dashboard.
  - Upgraded **Tool Latency & Reliability** to a dual-axis Apache ECharts visualization (horizontal avg latency bars + reliability % scatter markers + summary KPI badges) and **Model Usage & Spend** to a stacked KV-Cached vs. Uncached token chart with per-model spend breakdown bars strictly following 60/30/10 theme tokens.
- **8 Selectable Chat Input Cursor Styles (`webui/src/components/skiperui/smooth-caret.tsx`, `crates/zenko-core/src/studio_schema.rs`, `webui/src/lib/types.ts`):**
  - Expanded `input_caret_style` from 3 to 8 declarative cursor modes: `Smooth Accent Beam`, `Luminous Halo Beam`, `Terminal Solid Block`, `Hollow Frame Block`, `Underline Bar`, `Bold Accent Pillar`, `Native Accent Caret`, and `System Default` — working identically in single-line and multiline inputs with live font-cell width sizing.
- **Separated Appearance Studio Hierarchy & Dedicated Live Previews (`crates/zenko-core/src/studio_schema.rs`, `webui/src/components/views/StudioPreviews.tsx`):**
  - Split crowded Studio pages across **Layout & Typography** (8 atomic sub-components under `Canvas & Spacing`, `Typography`, and `Motion & Theme Switch`), **Chat Input Box** (`Container & Cursor` + `Toolbar Controls`, including dedicated interactive `Input Cursor` sandbox), **Buttons & Surfaces** (11 atomic sub-components across `Buttons`, `Surfaces & Links`, `Controls & Disclosure`, and `Overlays & Feedback`), **Chat Page** (`Stream & Column` + `Badges & Metadata`), **Right Menubar** (`Dock Shell`, `Active Indicator`, `Quick Controls`), and **Dashboard** (`Grid & Narrative Recap`, `Analytics Charts`, `Activity Heatmap`, `Meters, Vault & FAQ`), each backed by its own focused live preview.

## [0.0.61] - 2026-11-30

Added full-stack model thinking depth customization (`Auto` / `Fast` / `Balanced` / `Deep` / `Max`), a unified Motion-Brew collapsed left sidebar icon rail across all frame styles, one-click Copy on user chat messages, encrypted Vault API Key Manager + UIArc Usage Meter in Dashboard, and theme-native Interior, Dissolve, BeUI Pro, Kobra, and Transitions.dev component packs in Appearance Studio.

### Added
- **Model Thinking Depth Control (`Auto` / `Fast` / `Balanced` / `Deep` / `Max`):**
  - Extended `ReasoningEffort` (`crates/zenko-core/src/types.rs`, `config.rs`, `registry.rs`) with `Max` (`xhigh` on OpenRouter, `high` on OpenAI-compatible reasoning models, `budget_multiplier` scaling for output/thinking token headroom on MiniMax and all providers) plus declarative `THINKING_LEVEL_REGISTRY`.
  - Wired `reasoning_effort` through `zenko-providers/src/dialect.rs`, `zenko-runtime/src/orchestrator/mod.rs`, `zenko-runtime/src/runtime/{mod,turn}.rs`, `PATCH /api/sessions/{id}`, `POST /api/setup`, and `/api/bootstrap`.
  - Added `ThinkingControl` (`webui/src/components/chat/ThinkingControl.tsx`) directly in `PromptComposer` (togglable via `components.composer.show_thinking_control`).
- **Unified Collapsed Left Sidebar Capsule Rail (`webui/src/components/chat/Sidebar.tsx`):**
  - Replaced the lone collapsed expand icon with a floating Motion-Brew-styled rounded icon rail (`CollapsedSidebarRail`: fox mark, expand sidebar, New Session accent icon, hairline divider, Sessions icon with live accent badge dot, bottom divider, Settings gear, and Clear Active Session) across **all** 5 sidebar frame styles (`floating_panel`, `solid_rail`, `glass_rail`, `borderless`, `motion_brew_nav`).
- **One-Click Copy on User Prompts (`webui/src/components/chat/ChatStream.tsx`):**
  - Added a `Copy` action button (with instant `Copied` checkmark feedback) right beside `Edit` under every user prompt message.
- **Dashboard Encrypted API Keys Manager & Segmented Usage Meter (`crates/zenko-core/src/vault.rs`, `crates/zenko-webui/src/api/setup_gateways.rs`, `webui/src/components/beui-pro/api-keys.tsx`, `webui/src/components/uiarc/usage-meter.tsx`, `webui/src/components/views/DashboardView.tsx`):**
  - Added `SecretVault::masked_preview` and `/api/vault/keys` (`GET`, `POST`, `DELETE`) with strict non-reversible masked previews and `VAULT_KEY_WEBUI_ADMIN` protection.
  - Added `BeuiApiKeysManager` (live Add/Rotate/Verify/Revoke encrypted provider & gateway keys) and `UiArcUsageMeter` (precision segmented meters for Daily Spend, KV Cache Hit %, VmRSS vs. 64 MB budget, and Active Skills) to `DashboardView` + Appearance Studio preview.
- **Theme-Native Appearance Studio Component Packs (`crates/zenko-core/src/{ui,studio_schema}.rs`, `webui/src/components/{interior,dissolve,beui-pro,kobra,transitions}/`, `webui/src/index.css`):**
  - **Interior:** `InteriorStreamingText` (`interior_stream` with zero-shift layout, caret, reduced-motion guard, and SSE `liveAppend`) and `InteriorTaskSteps` (`interior_task_steps`).
  - **Dissolve:** Web-native `TaskCheck` / `DissolveTaskList` (`dissolve_task_check` with spring checkbox, 220ms SVG drawn checkmark, strike-through sweep, and dust-dissolve motion).
  - **BeUI Pro:** `BeuiProThinkingLoader` (`beui_pro_thinking`), `beui_pro_input` composer shell, autonomous `BeuiProContextMeter` (`beui_pro_meter`), `BeuiProDiffReviewFiles` (`beui_pro_diff`), and `BeuiProQuestionnaire` (`beui_pro_questionnaire`).
  - **Kobra:** `KobraStreamingText` (`kobra_stream`), `KobraCodeBlock` (`kobra_code`), `KobraTaskList` (`kobra_task_list`), `KobraPlanCard` (`kobra_plan_card`), `KobraQuestionCard` (`kobra_question_card`), `KobraReasoningSteps` (`kobra_reasoning`), `KobraMarker` (`kobra_marker`), and `kobra_hover_card` tooltips.
  - **Transitions.dev:** Verbatim `.t-*` CSS motion tokens + reduced-motion guards wrapped in `TransitionsThinkingStates` (`transitions_thinking`), `TransitionsMatrixLoader` (`transitions_matrix`), `TransitionsReasoningStream` (`transitions_reasoning`), and `TransitionsStreamingText` (`transitions_stream`).
  - Added `tasks_plans` and `questionnaires` sub-components and live interactive previews in Appearance Studio (`StudioPreviews.tsx`), strictly honoring Zenko's 60/30/10 theme token discipline.

## [0.0.60] - 2026-11-29

Upgraded Zenko's autonomous orchestration so every non-trivial request reliably follows a **Skills-First → Plan-First → Auto-Generated Sequential Todos → Execute 1-by-1 → ZPowers Superpowers & Iron Law Verification** discipline.

### Added
- **Zero-Token Turn-0 Skill Relevance Matching (`crates/zenko-runtime/src/context_engine.rs`, `crates/zenko-runtime/src/runtime/turn.rs`, `crates/zenko-core/src/constants.rs`):**
  - Added deterministic `match_relevant_skills` (zero LLM calls, zero regex, declarative scoring weights in `zenko-core/src/constants.rs`) that scores active installed skills against exact trigger phrases, trigger tokens, slug/name tokens, and description tokens (with inflection-aware matching and exclusion of inactive/draft/meta skills).
  - Surfaces top matching skills in a KV-cache-safe Tier-3 `<recommended_skills>` block on iteration 0 for non-trivial root turns, instructing the agent to load matching playbooks via `skill_view(slug)` BEFORE planning or editing while keeping Tier-1/Tier-2 prefixes 100% frozen.

### Changed
- **Eager First-Class `zpowers` Tool & Auto-Sequenced Todo DAG (`crates/zenko-tools/src/zpowers_tool.rs`, `crates/zenko-core/src/types.rs`, `crates/zenko-runtime/src/zpowers.rs`, `crates/zenko-runtime/src/runtime/mod.rs`, `crates/zenko-runtime/src/orchestrator/brainstorm.rs`):**
  - Promoted `ZPowersTool` from `Deferred` to `Eager` for root sessions whenever `ZPowersMode != Off` (gated via `ToolAvailabilityContext::zpowers_enabled && !is_subagent`) so the agent invokes `zpowers(action="write_plan" | "write_spec" | "log_debug" | "run_review" | "write_walkthrough" | "fast_track")` directly without nested `invoke_tool` friction.
  - Upgraded `parse_markdown_plan_tasks` to parse checkboxes, numbered lists, AND plain bullet plans (filtering out metadata headers), auto-wire sequential 1-by-1 `depends_on` chains when explicit dependencies are omitted, and auto-activate Step 1 as `in_progress`.
  - Updated `zpowers(action="write_plan")` to return the live `<active_task_dag>` (with task IDs, `[CURRENT]`, and `[NEXT]`) directly in its tool output, and updated `ExecutionGuard::configure_zpowers` to also reset `plan_recorded` cleanly when all prior todos are `Done` (even on `hub:`-only workstreams).
- **Strict 1-by-1 Execution Guidance & Strengthened ZPowers Playbooks (`crates/zenko-runtime/src/orchestrator/{plan,guard}.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`, `crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-memory/src/snapshot.rs`):**
  - Added `select_current_and_next_tasks` and upgraded `<active_task_dag>`, `session_task` progress summaries, `check_todo_drift` (tightened `TODO_DRIFT_STALE_ITERS` from `5` to `4`), and `check_completion_gate` to explicitly mark `[CURRENT]` and `[NEXT]` tasks and direct strict one-by-one execution, verification, and status promotion.
  - Updated `ZPOWERS_ENVIRONMENT_POLICY`, `<available_skills>`, and the default `using-zpowers.md` / `zpowers-*.md` skill templates to call eager `zpowers(...)` directly and reinforce the 4-step Skills-First → Plan-First → 1-by-1 Execution → Superpowers & Verification workflow.

## [0.0.59] - 2026-11-28

Resolved six real-world runtime, shell-pipe exit-code, malformed tool-JSON, edit-thrash breaker, phase-gate, and wrap-up KV-cache bugs uncovered during forensic analysis of session `01M8HHFB4SCS1XT585K4ECKW12`.

### Fixed
- **Safe `pipefail` Shell Execution (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/shell.rs`, `crates/zenko-runtime/src/jobs.rs`):**
  - Added quote-aware `should_enable_pipefail` + shared `build_shell_command` (used by both `ShellExecTool` and `LocalJobSupervisor::spawn_shell`) that runs `/bin/bash -o pipefail -c` for pipelines whose downstream stages do not close stdin early (e.g. `node script.mjs 2>&1 | tail -60`, `cargo test 2>&1 | tail -20`), so crashed processes propagate their real non-zero exit code instead of masquerading as `exit_code: 0` and bypassing Failure-Tee and verification gates.
  - Explicitly skips `pipefail` for early-closing pipe readers (`head`, `grep -q/-m`, `sed ...q`) via declarative `SHELL_PIPE_EARLY_CLOSERS` / `SHELL_GREP_EARLY_CLOSE_FLAGS` constants so commands like `find . | head -50 && ls` never suffer false `SIGPIPE` (`141`) failures.
- **Explicit Malformed/Truncated Tool-JSON Diagnostics (`crates/zenko-runtime/src/tool_router.rs`):**
  - Added `diagnose_unrecovered_raw_args` in Stage 2 right after `coerce_and_repair_args`: when a streamed tool call's JSON was truncated/malformed and remains wrapped in `{"_raw": "..."}`, `ToolRouter` immediately returns an exact parse error and recovery hint without executing the tool — eliminating misleading `missing 'tool' name` errors and blind retries.
- **Eliminated 2x `file_edit_counts` Over-Counting & False Plan-First Redirects on `$(...)` Probes (`crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Deduplicated normalized paths in `ExecutionGuard::record_tool_outcome` via `BTreeSet` across `arguments.path` and `metadata.edited_files`, stopping single `apply_patch`/`write_file`/`hash_edit` calls from counting twice and falsely tripping the `Repeated edit thrashing` circuit breaker after 3 edits.
  - Split `scan_shell_syntax` into write-redirections vs. command substitutions so `is_read_only_shell_command` remains 100% strict for Plan Mode & ExecPolicy while `is_shell_mutation_command` only classifies definite write redirections (`>`/`>>`) and in-place mutations (`sed -i`, `find -delete`/`-exec`) as `ToolCategory::Mutation` — stopping read-only browser probes like `for b in chromium node; do printf ... "$(command -v $b)"; done` from tripping ZPowers Plan-First Gate.
- **Wrap-Up KV-Cache Preservation, Same-Wave DAG Deduplication & `hub:` Checkpoint Hygiene (`crates/zenko-runtime/src/{compaction,lib,runtime/mod,runtime/turn}.rs`):**
  - Added `microcompact_messages_at_pinned_cut` and deferred Stage-A microcompaction advances during the final `ORCH_ITER_WRAPUP_REMAINING` iterations (when comfortably below Stage-B) and wrap-up synthesis — preventing late-turn 36K-token KV-cache busts that hurt latency right before completion.
  - Deduplicated `<active_task_dag>` injection when `todo_sync` and `pacing` fire on the exact same iteration, and skipped `workspace_dir` `shadow_git` checkpoints when `MUTATING_FILE_TOOLS` exclusively target `hub:` paths outside the workspace.

## [0.0.58] - 2026-11-28

Resolved Todo-DAG follow-through drift, silent recon stalls, false `shadow_git` recon checkpoints, and wasted LLM tool-alias errors uncovered during forensic analysis of session `01M8GZP8TZH5M0KZ7ZEB2VAQP5`.

### Fixed
- **Active Todo-DAG Follow-Through, Stale-Iteration Drift Detection & Atomic Plan Replacement (`crates/zenko-core/src/{constants,traits}.rs`, `crates/zenko-runtime/src/{orchestrator/brainstorm,orchestrator/guard,runtime/turn}.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`):**
  - Removed the `wave_mutated_files || wave_updated_tasks` blindfold on `ExecutionGuard::check_todo_drift` and added `TODO_DRIFT_STALE_ITERS` (`5`) alongside `TODO_DRIFT_MUTATION_ITERS` (`2`, with `TODO_DRIFT_MAX_NUDGES = 4`) so prolonged read-only exploration with open todos actively nudges execution or plan synchronization instead of drifting silently across 20+ iterations.
  - Added atomic `replace_existing: true` to `session_task(action="batch")` (`OrchestratorBridge::batch_upsert_session_tasks` & `ClarificationHub`) so when workspace discovery reveals an existing implementation that obsoletes earlier todos, the orchestrator can replace the Task DAG cleanly under a single lock, SQLite write, and `SessionTasksUpdated` broadcast.
  - Re-anchored the live `<active_task_dag>` into Tier-3 `tail_builder` whenever Stage-A microcompaction advances (`stage_a_advanced`) while open todos exist, preventing older microcompacted turns from pushing active tasks out of sight without busting Tier-1/Tier-2 KV caches.
  - Made `check_iteration_pacing` task-aware (with `ORCH_ITER_WRAPUP_REMAINING = 4`) to embed remaining open todos before turn budget exhaustion, prevented read-only `session_task(action="list")` from resetting drift counters, and strengthened wrap-up synthesis `honesty_notes` to enumerate remaining open tasks and forbid claiming full completion while todos remain open.
- **Mutating Shell Classification & Read-Only Pipeline Allowlist (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Upgraded `classify_tool_category` for `shell_exec` to classify file-mutating shell commands (`cat >> file`, `echo ... > file`, `sed -i`) as `ToolCategory::Mutation` (feeding `wave_mutated_files` and `check_todo_drift`) and prevented mutating shell commands from falsely satisfying post-edit `verification_ran`.
  - Added `cut`, `sort`, `uniq`, `tr`, and non-in-place `sed` (guarded by `READ_ONLY_SED_MUTATING_FLAGS = ["-i", "--in-place"]`) to `READ_ONLY_SHELL_CMD_PREFIXES` so read-only grep/sed/cut recon pipelines no longer trigger false `shadow_git` workspace checkpoints.
- **Canonical Tool-Name Aliases & `code_search` Parameter Aliases (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/tool_router.rs`, `crates/zenko-tools/src/search.rs`):**
  - Added declarative `TOOL_NAME_ALIASES` (`bash_exec`/`bash`/`run_command`/`shell` -> `shell_exec`, `read` -> `read_file`, `write` -> `write_file`) normalized in `classify_tool_call` and `dispatch_tool_call` strictly before `ExecPolicy`, HITL approval, and sandbox gates so misnamed calls neither bypass security nor waste late-turn iterations.
  - Updated `CodeSearchTool` to accept `query` and `regex` as fallbacks for `pattern` so searches succeed on the first call.

## [0.0.57] - 2026-11-28

Made context compaction 100% autonomous and orchestrator-managed — removing manual click-to-compress UI controls from the WebUI context meter, fixing live context-window occupancy accuracy, hardening reasoning-model Stage-B checkpointing, and warming model pricing metadata on cold daemon boot.

### Fixed
- **Read-Only Live WebUI Context Meter (Zero Manual Compression) (`webui/src/components/chat/PromptComposer.tsx`, `webui/src/components/kokonutui/ai-context-meter.tsx`, `webui/src/lib/types.ts`, `crates/zenko-core/src/types.rs`, `crates/zenko-runtime/src/runtime/mod.rs`):**
  - Removed the manual `onCompact` / `"Compact now"` button from `KokonutContextMeter` and removed the interactive ZMode compression mutation buttons from inside the Context Breakdown popover so clicking the context meter is strictly a read-only live inspector.
  - Auto-synced live `/api/sessions/:id/context` occupancy on session open and turn completion across all context meter variants (`progress_ring`, `motion_brew_ring`, `linear_bar`, `compact_text`, `smoothui_meter`, `kokonut_meter`), fixing the visual jump where closed meters previously showed cumulative lifetime billed tokens and abruptly dropped to active window tokens on click.
  - Added `microcompact_trigger_ratio`, `compaction_trigger_ratio`, and `proactive_compaction_window` to `ContextBreakdown` and synced `SessionControl::last_microcompact_cut` so `inspect_session_context` mirrors live ROI-guarded microcompaction byte-for-byte.
- **Orchestrator-Driven & Reasoning-Safe Stage-B Auto-Compaction (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`, `crates/zenko-runtime/src/{compaction,orchestrator/brainstorm,runtime/mod,runtime/turn}.rs`):**
  - Added `compact_context` + `compact_focus` to `orchestrate_control` so Zenko's orchestrator can proactively schedule a lossless Stage-B `CompactionCheckpoint` at natural phase transitions without manual UI buttons.
  - Added `COMPACTION_REASONING_MAX_CHECKPOINT_TOKENS` (`6_144`) so reasoning-capable compaction models (e.g. `MiniMax-M2.7`) do not starve summary text behind internal thinking tokens, and wired `hydrate_usage_cost` into `run_stage_b_compaction`.
  - Fixed `plan_checkpoint_split_calibrated(..., force_overflow = true)` to bound `tail_budget` against `available.min(active_tokens)` so forced orchestrator compaction cleanly splits multi-turn histories on large (`128k`–`204k`) context windows.
- **Cold-Start Model Metadata & Fallback Pricing Warmup (`crates/zenko-cli/src/daemon.rs`):**
  - Added a non-blocking one-shot background `list_models(false)` warmup task on `zenko web` boot so fresh cold-start CLI/IPC turns immediately resolve exact `context_window` (`204,800` for `MiniMax-M2.7`) and live fallback USD pricing without waiting for a browser session to hit `/api/models`.

## [0.0.56] - 2026-11-28

Resolved seven real-world runtime, KV-cache compaction, transcript hygiene, cost tracking, task-DAG broadcasting, and logging bugs uncovered during live session forensics (`01M8FCER9T84184CYFS9J89Y60`).

### Fixed
- **Cache-Safe ROI-Guarded Microcompaction & Historical Write Payload Stubbing (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/{compaction,lib,runtime/mod,runtime/turn}.rs`):**
  - Added `microcompact_messages_guarded` with sticky `cut_units` retention, widened quantized epoch step (`MICROCOMPACT_EPOCH_STEP = 8`), and a warm KV-cache ROI guard (`MICROCOMPACT_MIN_MARGINAL_TOKENS = 8_000`, refusing cut advances unless near Stage-B or marginal savings cover `>= 50%` of the invalidated cache tail) — eliminating late-iteration 78s prefill stalls caused by busting 40K+ cached tokens for small savings.
  - Added `compact_historical_write_call` to stub oversized historical `write_file`, `apply_patch`, and `hash_edit` assistant `tool_calls` payloads (`>= 4,096` chars) while retaining file path, line count, and byte count, and replayed the held cut identically into wrap-up synthesis.
- **Pre-Persistence Suppression & Sanitization of Leaked Tool-Call Markup (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added declarative `LEAKED_TOOL_MARKUP_MARKERS` and deterministic zero-regex `has_leaked_tool_markup` / `strip_leaked_tool_markup` helpers.
  - Moved `truncation_recovery` ahead of `store.append_event` so retryable responses containing raw unparsed MiniMax/XML tool markup (`]<]minimax[>[<invoke ...>`, `<tool_call>`) are suppressed before persistence instead of polluting WebUI transcripts and downstream prompt history, with trailing markup stripped cleanly if retries exhaust or during wrap-up synthesis.
- **Dynamic Fallback USD Cost Hydration (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`):**
  - Added `resolve_model_pricing`, `hydrate_usage_cost`, and pure `compute_fallback_usage_cost` applying `PROMPT_CACHE_READ_COST_MULTIPLIER` (`0.10x` for cached input tokens) from live cached model metadata (`models_cache_v1` / `models_dev_compact_v2`) whenever providers (MiniMax, OpenAI, DeepSeek, Gemini) omit `usage.cost` — fixing `$0.00` session cost reporting and restoring `daily_spend_limit_usd` protection across both main iterations and wrap-up synthesis.
- **Atomic Single-Broadcast `session_task(action="batch")` (`crates/zenko-core/src/traits.rs`, `crates/zenko-runtime/src/orchestrator/brainstorm.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`):**
  - Added `OrchestratorBridge::batch_upsert_session_tasks` and implemented it in `ClarificationHub` under one DAG lock, one validation/normalization pass, one SQLite write, and one atomic `SessionTasksUpdated` broadcast + `plan.md` sync — eliminating racing out-of-order task count bursts.
- **Read-Only Shell Probe Classification & `git -C` Normalization (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Expanded `READ_ONLY_SHELL_CMD_PREFIXES` with environment/version probes (`printf`, `command -v`, `type`, `hostname`, `node`/`npm`/`pnpm`/`bun`/`python3`/`cargo`/`rustc`/`git` version checks, `git remote -v`) and normalized `git -C <dir> <subcmd...>` in `segment_is_read_only_shell` so read-only recon commands no longer false-trigger `shadow_git` workspace checkpoints.
- **Visible `todo_sync` Drift Telemetry (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added `ORCH_STAGE_TODO_SYNC` and emitted `AgentEvent::OrchestratorUpdated` whenever `ExecutionGuard::check_todo_drift` nudges stale open todos.
- **Priority-Ordered Hono Log Tool Argument Previews (`crates/zenko-core/src/logger.rs`):**
  - Updated `compact_tool_args` to honor `TOOL_ARG_PREVIEW_PRIORITY_KEYS` ahead of remaining keys so `write_file` terminal and SSE logs display `path="..."` before `content="..."`.

## [0.0.55] - 2026-11-28

Upgraded Zenko's orchestrator and knowledge architecture with a modular **Context Assembly & Multi-Source Relevance Engine** (explicitly separating Instruction Precedence from Context Relevance while preserving Tier-1/Tier-2 KV-cache stability) and a dual-scope **Karpathy LLM Wiki** layer (`hub:wiki/` + `raw/` + `index.md` + `log.md` + deterministic `lint`).

### Added
- **Context Assembly Engine & Multi-Source Ranked Retrieval (`crates/zenko-core/src/{constants,traits,types}.rs`, `crates/zenko-runtime/src/{context_engine,lib,runtime/bridges,runtime/mod,runtime/turn}.rs`, `crates/zenko-tools/src/context_tools.rs`):**
  - Introduced a declarative 7-level `InstructionPrecedence` hierarchy (`PlatformSafety > ActiveTaskState > ProjectRules > CompiledTruth > ScopedMemory > RuntimeSignals > UserDefaultsAndPersona`) documented statically once in Tier 1 (`INSTRUCTION_PRECEDENCE_POLICY`, zero KV-cache drift).
  - Extracted `TailContextBuilder` to replace ad-hoc Tier-3 `<system_reminder>` assembly in `turn.rs`: sorts all volatile blocks deterministically by `(precedence_rank, insertion_order)` and enforces `CONTEXT_TAIL_MAX_TOKENS` while guaranteeing mandatory safety/task blocks are never dropped.
  - Added pure-Rust `retrieve_ranked_context` combining 5 weighted signals (`relevance` blended with query-term coverage, `scope_match`, `authority`, `freshness`, `confidence`) across Repo Project Brain, Personal Hub Wiki, OKF Knowledge Catalog, SQLite Memories, and Progressive Skills — exposed on demand via `context_inspect(query="...", limit=8)` with exact just-in-time `load_hint` tool calls.
- **Dual-Scope Karpathy LLM Wiki (`crates/zenko-memory/src/{brain,okf,snapshot}.rs`, `crates/zenko-tools/src/brain_tool.rs`, `crates/zenko-runtime/src/{dream,policy}.rs`):**
  - Extended `project_brain` with `scope: "workspace" | "hub"` (`<workspace>/brain/` for git-tracked repo truth; `<hub_dir>/wiki/` for personal compounding knowledge), immutable `raw/` source drops (`action="ingest_raw"`), auto-maintained `index.md` (grouped by category with backlink counts), and append-only `log.md` (`## [YYYY-MM-DD] <op> | <target>`).
  - Added zero-token deterministic `project_brain(action="lint")` detecting orphan pages, broken links / dangling `affects`, missing local source files, stale/drifted pages, uncompiled `raw/` sources, and suggested missing concepts (referenced by >= 2 pages), wired into both `PermissionMode::Plan` (read-only) and autonomous Dream Stage-0 hygiene.
  - Added bounded Tier-2 `<hub_wiki_index>` and `<knowledge_catalog_index>` progressive disclosure catalogs in `WorkspaceSnapshot` (0 bytes when unused; session-frozen for full KV-cache reuse).

## [0.0.54] - 2026-11-28

Resolved five runtime, ZPowers orchestration, telemetry, and WebUI bugs uncovered during live end-to-end testing with `MiniMax-M2.7` and `MiniMax-M3.1-Flash`.

### Fixed
- **Cold-Start Compact Metadata Registry Fallback (`crates/zenko-providers/src/{discovery,lib}.rs`, `crates/zenko-runtime/src/runtime/mod.rs`):**
  - Added `CompactModelRegistry::lookup_model` (preferred provider keys first, exact / ASCII case-insensitive / vendor-suffix fallback) and wired `resolve_compact_model_meta` into `resolve_context_window`, `resolve_supports_reasoning`, and `resolve_max_output_tokens`.
  - Models omitted from a provider's live `/models` endpoint (such as `MiniMax-M2.7` at `204,800` tokens) now resolve their exact context window, max output budget, and reasoning support immediately from SQLite `models_dev_compact_v2` instead of falling back to `64,000`.
- **Same-Wave Planning + Mutation Two-Stage Execution (`crates/zenko-runtime/src/orchestrator/{guard,mod}.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added deterministic `call_satisfies_plan_gate` and `ExecutionGuard::apply_same_wave_planning_outcome` helpers.
  - When a model emits a planning/fast-track tool (`session_task(batch|create|update|claim)`, `plan_update`, `record_brainstorm`, `zpowers(write_plan|write_spec|fast_track)`) in the same parallel tool wave as workspace edits (`write_file`, `hash_edit`, etc.), `turn.rs` now executes the planning stage first, applies its real outcome to `orch.guard`, and then evaluates sibling mutations against the freshly recorded plan — eliminating false redirects while still blocking mutations if planning fails.
- **Expanded Verification Command Table (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Added `node --test`, `node --check`, `just verify`, `just test`, `just check`, `just build`, `deno test`, `deno check`, `dotnet test`, and `dotnet build` to `VERIFICATION_CMD_PREFIXES` so ZPowers `state.json` records `last_verification` receipts accurately for Node.js, Just, Deno, and .NET test suites.
- **Deduplicated Stage-A Microcompaction Logs (`crates/zenko-runtime/src/runtime/turn.rs`):**
  - Tracked `last_logged_microcompact_tools` per turn so `ORCH_STAGE_MICROCOMPACT` events emit only when the compacted tool-result count actually increases instead of repeating on every LLM iteration.
- **Priority-Ordered Tool Argument Previews & POSIX Signal Exit Code Parsing (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/tool_router.rs`, `webui/src/components/chat/ChatStream.tsx`, `webui/src/lib/elements.ts`):**
  - Added declarative `TOOL_ARG_PREVIEW_PRIORITY_KEYS` and `format_prioritized_args_preview` (plus matching WebUI `compactArgsPreview`) so identifying fields (`path`, `command`, `action`, `query`) always serialize first inside valid compact JSON ahead of large `content`/`patch` bodies — ensuring `write_file` step rows display the filename instead of truncated file contents.
  - Updated `parseShellOrCodeTool` to parse leading integer exit codes via `Number.parseInt(..., 10)` so POSIX signal headers like `exit_code: 143 (terminated by signal 15: SIGTERM)` display `143` instead of falling back to `1`.

## [0.0.53] - 2026-11-27

Aligned Zenko's session grounding with **Hermes Agent**, **Oh My Hermes**, and **Prime Agent** — removing turn-based pre-turn reconnaissance and ephemeral Turn-1 message-0 injections in favor of a purely frozen session snapshot plus orchestrator-driven on-demand recon.

### Changed
- **Zero Turn-Based Pre-Turn Recon & Pure KV-Cache Stability (`crates/zenko-core/src/{config,constants}.rs`, `crates/zenko-runtime/src/{orchestrator/triage,orchestrator/mod,orchestrator/brainstorm,runtime/mod,runtime/turn}.rs`, `crates/zenko-cli/src/{mcp,debug}.rs`):**
  - Removed `is_first_turn`, `FIRST_TURN_RECON_MIN_WORDS`, automatic pre-turn `run_parallel_recon`, and ephemeral `first_turn_recall_block` message-0 injections — eliminating ~200ms pre-stream latency and Turn-1 → Turn-2 KV-cache prefix busts.
  - Kept `prepare_turn` zero-I/O and stateless (profiling only `PermissionMode::Plan`, mentioned paths, prior errors, and multiline structure).
  - Kept `run_parallel_recon` strictly on-demand via `orchestrate_control(refresh_recon=true)` (emitting `ORCH_STAGE_RECON` and returning as a normal persisted tool result with zero prefix drift) alongside the frozen per-session `WorkspaceSnapshot` (`SOUL.md`, `AGENTS.md`, `USER.md`, `MEMORY.md`, `PROJECT_MEMORY.md`, skills index).

## [0.0.52] - 2026-11-27

Resolved six runtime, auto-compaction, todo-system, KV-cache, and shell-diagnostic bugs uncovered in forensic analysis of real-world session `01M8EZDHMM54PGBHYZ0SNK3NDB`.

### Fixed
- **Proactive Auto-Compaction on 1M–2M Context Models & Cold-Start Window Hydration (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-runtime/src/{compaction,runtime/mod,runtime/turn}.rs`):**
  - Added declarative per-`ZMode` soft compaction window ceilings (`compaction_window_cap`: Lite `200K`, Balanced `128K`, High `96K`, Ultra `72K`) via `effective_compaction_window`, so ultra-large context models like `MiniMax-M3.1-Flash` (1M window) actively trigger Stage-A microcompaction (~61K on Balanced) and Stage-B auto-compaction (~87K) before context rot and runaway token spend instead of waiting until 541K/767K (physical overflow recovery still uses the raw model window).
  - Updated `resolve_context_window` to lazily hydrate from SQLite `kv_state` (`models_cache_v1:<provider>`) on cold boot so CLI, Telegram, headless, and subagent runs always resolve exact model metadata before `/api/models` is hit.
- **Todo System Overhaul — Native Batching, Live Drift Guard, Unified Turn Persistence & Honest Wrap-Up Synthesis (`crates/zenko-core/src/{constants,types}.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`, `crates/zenko-runtime/src/{orchestrator/guard,runtime/turn}.rs`, `webui/src/components/chat/ChatStream.tsx`):**
  - Added `session_task(action="batch", tasks=[...])` (also accepting `tasks` arrays on `create`/`update`) so the orchestrator creates and transitions multiple todos in ONE tool call, and returns a live `Progress (done/total)` checklist on every task mutation.
  - Added `ExecutionGuard::check_todo_drift` (`TODO_DRIFT_MUTATION_ITERS = 2`, capped at `2` nudges/turn) to surface a cache-safe `<active_task_dag>` reminder whenever workspace mutations progress across iterations without updating open todos.
  - Persisted one unified per-turn `execution_plan` snapshot whenever `session_task` or `zpowers.write_plan` updates the DAG, surfaced live `done/total todos` progress inline inside `ChatStream` activity headers, and injected live open-todo & unverified-edit status into wrap-up synthesis so Zenko never claims `"Done"` when todos remain open or verification failed.
- **MiniMax Synthesis KV-Cache Preservation (`crates/zenko-providers/src/dialect.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Kept `"tool_choice": "auto"` for `ProviderDialect::MiniMax` on tool-free wrap-up synthesis (MiniMax's server strips `tools[]` whenever `tool_choice == "none"`, busting ~94% of the conversation KV cache after the system prompt), included tool-spec tokens in synthesis prefix sizing, and avoided triggering a fresh microcompaction epoch on the final synthesis pass.
- **Clear POSIX Shell Signal Diagnostics & `pkill -f` Self-Kill Hint (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/jobs.rs`, `crates/zenko-tools/src/shell.rs`):**
  - Mapped Unix signal-terminated child processes (`st.code() == None`) to standard POSIX `128 + signal` codes (`exit_code: 143 (terminated by signal 15: SIGTERM)`) instead of opaque `exit_code: -1`, and surfaced a concise hint when `pkill -f` kills its own subshell command line.
- **Subagent Explorer Budget & Turn-1 Structural Greeting Guard (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-runtime/src/{orchestrator/triage,runtime/turn}.rs`):**
  - Raised `SUBAGENT_SUMMARY_MAX_CHARS` (`2,400` -> `6,000`) and bumped `explorer` / `architect` iteration caps (`8`/`10` -> `12`) so reconnaissance subagents finish cleanly without dropping half their citations.
  - Skipped unnecessary Turn-1 disk recon on short greetings (`< 4` words, single line, zero paths, non-Plan mode) and deferred initial workspace grounding to the first substantive turn, eliminating Turn 1 -> Turn 2 ephemeral reminder cache busts.

## [0.0.51] - 2026-11-27

Resolved three runtime bugs uncovered in forensic analysis of real-world session `01M8EVBZ05N3E006N5SSBADVT6` and streamlined the WebUI chat experience so plans, todos, brainstorms, and user-input receipts render borderlessly inside Agent Activity while keeping the prompt composer toolbar clean.

### Fixed
- **Batched Planning Support in ZPowers Plan-First Gate (`crates/zenko-runtime/src/{orchestrator/guard,runtime/turn}.rs`, `crates/zenko-tools/src/orchestrator_tools.rs`):**
  - Extracted `ExecutionGuard::record_planning_outcome` and applied it both for top-level planning tools and for every successful `"ok"` step inside `batch_tools`, so creating tasks via `batch_tools([session_task(action="create"), ...])` immediately unlocks the ZPowers plan-first gate and refreshes `ExecutionGuard.active_plan` instead of falsely blocking the first `write_file`.
  - Updated `plan_update` output to report the exact synced task IDs so follow-up `session_task` calls never reference stale pre-plan IDs.
- **Standard Workspace File Permissions in Jailed Atomic Writes (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/jail.rs`):**
  - Added `JAIL_NEW_FILE_MODE` (`0o644`) and updated `unix_confined::atomic_write_jailed` to apply `fchmod` on the open file descriptor before atomic `renameat` — preserving existing file mode bits (such as `0755` executable scripts) on overwrite and using `0644` for new workspace/hub files instead of leaking `0600` temp-file permissions (`vault.enc` and session secret paths continue using `write_owner_only_atomic` at `0600`).
- **Frozen `tools[]` KV-Cache Preservation on Final Synthesis (`crates/zenko-core/src/types.rs`, `crates/zenko-providers/src/dialect.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added `ChatRequest::disable_tool_calls` (emitting `"tool_choice": "none"` while keeping the exact sorted/canonicalized `tools[]` prefix intact) and reused `last_active_tool_specs` on the final wrap-up synthesis pass, preventing the ~85K-token KV-cache bust caused by stripping `tools[]` to empty.
- **Clean Single-Row Composer & Borderless Inline Agent Activity (`webui/src/App.tsx`, `webui/src/components/chat/{ChatStream,AskUserCard}.tsx`, `webui/src/components/assistant-ui/elements/*.tsx`):**
  - Removed the `plan` and `todo` popover pills (`WorkspaceToolsPopovers`) from the chat composer toolbar.
  - Refactored `ChatStream.tsx` `groupEvents()` so `execution_plan`, `brainstorm_spec`, and `clarification_decision` system notes attach inline onto the active `AssistantGroup` instead of splitting an assistant turn into detached chat outputs.
  - Replaced bordered card wrappers across `InlinePlanActivity`, `InlineBrainstormActivity`, `Thinking`, `AskUserCard`/`AskUserReceipt`, and all five `@assistant-ui` elements (`todo-list`, `option-list`, `question-flow`, `recommendation-card`, `feedback-dialog`) with clean borderless/left-hairline inline styling inside the collapsible Agent Activity section, and simplified `TodoList` status markers to crisp bare icons.

## [0.0.50] - 2026-11-27

Polished three real-world rough edges uncovered during live end-to-end runs of `ask_user` and ZPowers against `MiniMax-M3.1-Flash`.

### Fixed
- **Resilient `ask_user` Top-Level `question` Fallback & Recommendation Alternatives (`crates/zenko-tools/src/orchestrator_tools.rs`, `webui/src/components/chat/AskUserCard.tsx`):**
  - Derived `question` gracefully from `title`, `steps[0].question`, or `recommendation.title` whenever the model omits a redundant top-level `question` on `question_flow` or `recommendation` calls (eliminating wasted retry round-trips).
  - Defaulted `allow_custom = true` on `recommendation` cards, synthesized a clear alternative choice alongside `accept` when `options[]` is omitted, and ensured `RecommendationCard` always exposes the `Alternatives` toggle whenever `alternatives_label`, `allow_custom`, or multiple options are present.
- **Live ZPowers Execution Phase & `mutated_files` Persistence (`crates/zenko-runtime/src/{zpowers,runtime/turn}.rs`):**
  - Added `record_mutation_if_materialized` called on successful file mutations so `.zenko/sessions/<id>/zpowers/state.json` transitions cleanly (`plan` -> `execute` -> `verify` -> `execute`) and tracks `mutated_files` live during execution instead of waiting solely for verification receipts.
- **Unpiped Verification Command Guidance (`crates/zenko-core/src/constants.rs`, `crates/zenko-runtime/src/orchestrator/guard.rs`):**
  - Clarified in `ZPOWERS_ENVIRONMENT_POLICY` and `zpowers_iron_law` that build/test verification commands should run directly without piping through `| tail` or `| head`, preventing accidental POSIX exit-code masking while keeping anti-spoofing strict.

## [0.0.49] - 2026-11-27

Introduced sovereign interactive **`ask_user`** elicitation (inspired by `rpiv-mono`, `micode`, and `octto`) paired with all five official **`@assistant-ui` Elements** (`option-list`, `question-flow`, `recommendation-card`, `feedback-dialog`, `todo-list`) wired end-to-end across Zenko's Rust runtime, ZPowers continuity ledger, HTTP API, Telegram gateway, and embedded WebUI.

### Added
- **Sovereign Epistemic `ask_user` Tool & Backwards-Compatible Alias (`crates/zenko-core/src/{constants,types,traits,registry}.rs`, `crates/zenko-tools/src/{orchestrator_tools,lib}.rs`, `crates/zenko-memory/src/snapshot.rs`):**
  - Replaced single-purpose `ask_clarification` with first-class eager `ask_user` supporting five interactive surfaces (`option_list` single/multi-select, `question_flow` multi-step guided prompts, `recommendation` opinionated cards with pros/cons + Accept/Alternatives, `data_input` structured/secret/freeform fields, and `feedback` wrap-up check-ins) usable freely at any point in a turn (start, mid-turn, or wrap-up).
  - Centralized `ASK_USER_ENVIRONMENT_POLICY` inside Tier-1 `<environment>` (zero KV-cache drift) instructing the orchestrator to ask instead of guessing whenever missing user data, ambiguity, or low confidence arise.
  - Added centralized `TOOL_NAME_ALIASES` + `resolve_tool_name_alias` in `ToolRegistry` so legacy `ask_clarification` invocations route seamlessly to `ask_user`.
- **Headless-Safe Epistemic Resolver & ZPowers Decisions Ledger (`crates/zenko-runtime/src/{orchestrator/brainstorm,zpowers,runtime/turn,runtime/ipc}.rs`):**
  - Added `resolve_headless_ask_user`: safely auto-selects recommended defaults for choices/flows/recommendations in headless 24/7 mode, while NEVER fabricating fake data for required `data_input` fields lacking defaults (`needs_user_input: true`).
  - Persisted resolved user answers and secret-masked provided data into `.zenko/sessions/<id>/zpowers/decisions.md` so decisions survive Stage-B compactions and subagents never re-ask solved questions.
  - Extended `POST /api/clarifications/{id}`, Unix IPC `clarification.resolve`, `activity_logger`, and the Telegram gateway to handle all five `AskUserKind` surfaces cleanly.
- **Official `@assistant-ui` Elements Integrated with 60/30/10 Theme Discipline (`webui/src/components/assistant-ui/elements/{feedback-dialog,option-list,question-flow,recommendation-card,todo-list}.tsx`, `webui/src/components/chat/{AskUserCard,ChatStream,Phase6Bar}.tsx`, `webui/src/App.tsx`):**
  - Installed all five `@assistant-ui/elements-*` components via the shadcn `@assistant-ui` registry and aligned them with Zenko's global CSS variables (`var(--bg)`, `var(--surface)`, `var(--card)`, `var(--border)`, `var(--fg)`, `var(--muted)`, `var(--accent)`, `var(--destructive)`) and `themed-lucide.tsx` icon family shim.
  - Added declarative `AskUserCard` & `AskUserReceipt` rendering all five interactive `ask_user` prompt kinds plus persistent collapsed receipts in `ChatStream`, and wired `TodoList` into both `ExecutionPlanCard` and the live `WorkspaceToolsPopovers` Task DAG panel synced with `.zenko/sessions/<id>/zpowers/plan.md`.

## [0.0.48] - 2026-11-27

Completed full sovereign **ZPowers** parity with `obra/superpowers` — closing all 5 plan-first / live-todo enforcement gaps using purely state-driven orchestration (zero turn-number hardcoding, zero regex, zero `else if` ladders) plus bidirectional `plan.md <-> session_tasks` syncing, fresh-subagent two-stage `run_review`, and the full 12-skill ZPowers playbook library.

### Added
- **Bidirectional `plan.md <-> session_tasks` Live Todo Sync (`crates/zenko-runtime/src/{zpowers,runtime/mod,runtime/turn}.rs`):**
  - Added deterministic zero-regex `parse_markdown_plan_tasks` parser converting Markdown checkboxes (`- [ ]`, `- [/]`, `- [x]`, `- [!]`, indented `Scope:`/`Verify:`, optional `*(depends on: ...)*`, or numbered task fallback) into normalized SQLite `SessionTask` nodes and broadcasting `AgentEvent::SessionTasksUpdated` whenever `zpowers(action="write_plan")` runs.
  - Whichever planning tool the orchestrator chooses (`plan_update`, `session_task`, or `zpowers.write_plan`), `.zenko/sessions/<id>/zpowers/plan.md`, SQLite `session_tasks`, `ExecutionGuard.active_plan`, and WebUI Tasks stay unified as one single source of truth.
- **Independent Fresh-Subagent Two-Stage Review (`zpowers(action="run_review")`, `crates/zenko-runtime/src/runtime/mod.rs`, `crates/zenko-tools/src/zpowers_tool.rs`):**
  - Spawns fresh, isolated read-only `critic` subagents for Stage 1 (**Spec Compliance** against `spec.md`/`plan.md` + live `git diff HEAD`) and Stage 2 (**Code Quality & Minimalism**), deterministically parses `VERDICT:` + findings via `parse_review_verdict_from_report` / `extract_review_findings`, and persists numbered reports to `.zenko/sessions/<id>/zpowers/reviews/`.
- **Full 12-Skill ZPowers Library & Sovereign Environment Bootstrap (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-memory/src/snapshot.rs`):**
  - Added the 4 remaining pure-ASCII progressive skills (`using-zpowers.md`, `zpowers-parallel.md`, `zpowers-worktree.md`, `zpowers-write-skill.md`) for full `obra/superpowers` workflow coverage.
  - Added centralized `ZPOWERS_ENVIRONMENT_POLICY` inside Tier-1 `<environment>` so the orchestrator understands ZPowers, unified todo tracking, and `fast_track` freedom upfront with zero KV-cache drift.

### Fixed
- **State-Driven Sovereign Plan-First & Todo Continuation Gates (`crates/zenko-runtime/src/orchestrator/guard.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Replaced turn-number / `short_trivial_turn` heuristics on workspace mutations with strictly state-driven readiness (`has_open_tasks` + prior workstream completion detection), eliminating stale `plan_recorded` / `fast_track` leaks into new tasks while keeping read-only Q&A zero-overhead.
  - Centralized gate redirect bounds (`ZPOWERS_GUIDED_MAX_GATE_REDIRECTS`, `ZPOWERS_STRICT_MAX_GATE_REDIRECTS`, `ZPOWERS_STRICT_HANDOFF_MIN_FILES`) in `constants.rs` and enabled full progress-resetting todo continuation (`ORCH_MAX_PLAN_CONTINUATION_NUDGES`) so active todo checklists are systematically worked through to completion.

## [0.0.47] - 2026-11-27

Introduced **ZPowers** — Zenko's native Rust plan-first orchestration workflow and per-session project workspace (`.zenko/sessions/<id>/zpowers/`), synthesizing the strongest patterns from `obra/superpowers`, Antigravity, Codex CLI, Crush, Hermes Agent, and Prime Agent with zero git pollution, zero hardcoding, zero `if/else` ladders, and zero regex.

### Added
- **Per-Session Workspace & ZPowers Artifact Engine (`crates/zenko-runtime/src/zpowers.rs`, `crates/zenko-core/src/{constants,types,config,traits}.rs`):**
  - Dual-zone isolation keeping secrets, global SQLite DB, and git worktrees in `~/.zenko/`, while lazily materializing per-session working memory under `<workspace>/.zenko/sessions/<id>/{session.json, zpowers/{state.json, spec.md, plan.md, debug.md, reviews/, walkthrough.md}, artifacts/, scratch/}`.
  - Automatic zero-pollution Git exclusion: idempotently appends `.zenko/sessions/` to local `.git/info/exclude` (supporting normal repos and linked worktrees via `gitdir:`/`commondir`) without ever modifying the repository's tracked `.gitignore`.
  - Codex-style tamper guard (`check_protected_project_zenko_write` wired into `tool_router.rs`): keeps `.zenko/config.toml` and `.zenko/filters/` read-only to autonomous agent writes and prevents cross-session writes into sibling `.zenko/sessions/<other>/` folders.
  - Bounded retention GC (`max_sessions_per_workspace = 25`, `retention_days = 30`) on startup plus cascade cleanup on session clear/delete.
  - Auto-syncs `record_brainstorm`, `plan_update`, and `session_task` DAG changes live to `spec.md` and `plan.md`, injects compact Tier-3 `<zpowers_state>` recall blocks post-compaction and on subagent spawn (zero Tier-1 KV-cache bust).
- **Plan-First Pre-Tool Gate, 3-Strike Systematic Debugging & Verification Iron Law (`crates/zenko-runtime/src/orchestrator/guard.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Configurable `OrchestratorConfig.zpowers.mode` (`off`, `advisory`, `guided` [default], `strict`): `guided` intercepts premature workspace mutations once until a bite-sized plan (`plan_update` / `session_task` / `zpowers.write_plan`) or auditable `zpowers.fast_track` is recorded, while trivial/read-only turns bypass ceremony with zero overhead.
  - Wired 3-strike systematic debugging circuit breaker auto-logging to `.zenko/sessions/<id>/zpowers/debug.md`, automatic verification receipt tracking on build/test commands, and Iron-Law completion gating requiring fresh post-edit verification evidence.
- **Unified Deferred `zpowers` Tool & 8 Built-In Progressive `zpowers-*` Skills (`crates/zenko-tools/src/zpowers_tool.rs`, `crates/zenko-core/src/registry.rs`):**
  - Added single deferred `zpowers` tool (`status`, `write_spec`, `write_plan`, `log_debug`, `record_review`, `write_walkthrough`, `fast_track`, `promote` to `docs/` or `knowledge/`).
  - Shipped 8 progressive built-in skills (`zpowers-brainstorm`, `zpowers-plan`, `zpowers-execute`, `zpowers-tdd`, `zpowers-debug`, `zpowers-verify`, `zpowers-review`, `zpowers-finish`) tailored to Zenko's native toolset.
- **WebUI ZPowers Artifact Popover & Session API (`crates/zenko-webui/src/api/sessions.rs`, `webui/src/components/chat/Phase6Bar.tsx`, `webui/src/App.tsx`):**
  - Added `GET /api/sessions/{id}/zpowers?include_content=true|false` and a quiet, strictly 60/30/10 theme-native ZPowers artifact inspector popover beside Session Tasks (hidden on trivial/unmaterialized sessions, live-refreshed via SSE).

## [0.0.46] - 2026-11-27

Hardened Zenko's entire context-management pipeline against long-session failure modes — fixing 8 real bugs uncovered via comparative audit against Hermes Agent, Claude Code, Codex CLI, Prime Agent, and Oh My Pi, while adding calibrated token budgeting, reactive overflow auto-recovery, cumulative file ledgers, Turn-1 goal anchors, compaction-surviving `session_vars`, and abandoned-branch summarization.

### Fixed
- **Reactive Context-Overflow Recovery, Output-Token Reservation & EMA Real-Token Calibration (`crates/zenko-runtime/src/{compaction,prefix_cache,runtime/turn}.rs`):**
  - Replaced optimistic `len / 4` budgeting with `usable_input_window(context_window, reserve_output_tokens)` (subtracting capped output-generation headroom) and per-session EMA bytes-per-token calibration fed from live provider `usage.prompt_tokens`.
  - Added automatic reactive overflow recovery (`PROVIDER_CONTEXT_OVERFLOW_SIGNATURES`) in `turn.rs`: catches HTTP 400 context-length errors, tightens token density, forces aggressive microcompaction + emergency trimming + pair sanitization, and retries cleanly instead of aborting the turn.
- **Stage-A Microcompaction Unwrapping & KV-Cache Epoch Quantization (`crates/zenko-runtime/src/compaction.rs`, `crates/zenko-core/src/constants.rs`):**
  - Unwrapped `invoke_tool` and inspected `batch_tools` inside Stage-A microcompaction so deferred bulky calls (`web_fetch`, `web_search`, `git`, `code_refactor`, `knowledge_catalog`, `mcp__*`, and read batches) actually compact while `COMPACTION_PROTECTED_TOOLS` remain strictly protected.
  - Quantized Stage-A compaction boundaries to `MICROCOMPACT_EPOCH_STEP` (`4` exchanges) so active prefixes stay byte-identical across consecutive turns instead of shifting and busting provider KV caches on every tool call.
- **Stage-B Newest-Preserving Packing, Emergency Valve `ZMode` Alignment & Wire Pair Sanitizer (`crates/zenko-runtime/src/compaction.rs`):**
  - Switched Stage-B LLM/deterministic transcript packing from oldest-first to newest-preserving chronological order so recent decisions and errors before the cut are never silently dropped.
  - Fixed `compact_messages_to_budget_calibrated` to honor active `ZMode`/config `compaction_trigger_ratio`, removed the dead shadowed branch, and added in-place head+tail tool shrinking for oversized single/two-unit parallel tool waves.
  - Added `sanitize_message_tool_pairs` before every LLM dispatch to drop orphaned `Tool` messages and synthesize missing `Tool` replies after partial recovery or branch boundaries.
- **Accurate `context_inspect` Reporting (`crates/zenko-runtime/src/runtime/mod.rs`, `crates/zenko-tools/src/context_tools.rs`):**
  - Aligned `inspect_session_context` with `freeze_tool_schemas`, session-frozen `frozen_micro_skills`, calibrated `bytes_per_token`, and surfaced `okf_concepts_count`, `prefix_drift_reason`, `prefix_hit_ratio_pct`, and `session_vars_count`.

### Added
- **Oh My Pi-Style Cumulative File-Operation Ledger & Abandoned-Branch Summary (`crates/zenko-core/src/types.rs`, `crates/zenko-runtime/src/{compaction,runtime/turn}.rs`):**
  - Deterministically extracts and merges `files_read`, `files_modified`, `files_created`, `files_deleted`, and `artifacts` across Stage-B checkpoints (including `invoke_tool`, `batch_tools`, and `apply_patch` diffs).
  - Automatically distills a zero-LLM `<branch_summary>` when forking/regenerating away from a prior trajectory so dead-end errors and touched files carry over onto the new branch.
- **Hermes-Style Verbatim Turn-1 Goal Anchor (`crates/zenko-runtime/src/compaction.rs`):**
  - Preserves `<original_goal>` verbatim across repeated Stage-B compactions so long sessions never drift away from the user's primary objective.
- **Prime-Agent-Style Compaction-Surviving Session Scratchpad (`crates/zenko-memory/src/sqlite/{mod,sessions}.rs`, `crates/zenko-tools/src/memory_cron.rs`, `crates/zenko-runtime/src/runtime/turn.rs`):**
  - Added SQLite-persisted, secret-scrubbed `session_vars` accessible via `memory_tool` (`set_var`, `get_var`, `list_vars`, `delete_var`) and automatically surfaced as a compact `<session_vars>` index post-compaction.

## [0.0.45] - 2026-11-27

Added three interconnected pure-Rust intelligence subsystems inspired by `TurboQuant`/`turbovec`, `LMCache`/`CacheBlend`, and Google Cloud's Open Knowledge Format (`OKF`) — zero external ML/Python dependencies, zero `/commands`, zero hardcoding, zero `if/else` ladders, and zero regex.

### Added
- **Pure-Rust `TurboQuant` Vector Quantization & 3-Way RRF Memory Retrieval (`crates/zenko-memory/src/{turboquant.rs,algorithms.rs,sqlite/memories.rs}`):**
  - Implemented data-oblivious 2-bit and 4-bit vector quantization using deterministic SplitMix64 Rademacher sign flips, in-place orthonormal Fast Walsh-Hadamard Transform (`fwht_inplace`, `O(d log d)`), `const` standard-Gaussian Lloyd-Max threshold/centroid lookup tables, optional 1-bit QJL unbiased residual inner-product sketches, and zero-allocation asymmetric scoring directly on bit-packed bytes (`140 bytes` per 256-dim 4-bit vector).
  - Added offline multi-scale feature hashing (code-aware sub-tokens, bigrams, and char 3/4-grams), persisted compressed vectors in SQLite `memory_vectors` (with lazy backfill and automatic archive/delete cleanup), and wired 4-bit TurboQuant cosine similarity as a 3rd RRF signal alongside FTS5 BM25 and Shingle Jaccard in `search_memory_hybrid` (rescuing morphological/typo/sub-word queries that FTS5 alone misses).
- **Native Open Knowledge Format (`OKF v0.2/v0.3`) Graph, Trust & Freshness Engine (`crates/zenko-memory/src/{okf.rs,brain.rs}`, `crates/zenko-tools/src/okf_tool.rs`):**
  - Built zero-regex indentation-stack YAML frontmatter parsing (enforcing OKF's single required `type:` field plus `verified_by`/`verified_at`/nested `verified:`, `stale_after`, and `sources:` provenance), a code-fence-aware byte state machine for Markdown `[Title](relative.md)` link graphs, live source-file `mtime` drift checks, bounded BFS link/backlink traversal, and trust/freshness-weighted TurboQuant hybrid search.
  - Upgraded `project_brain` (`brain.md`) with backwards-compatible OKF trust/freshness frontmatter (`verified_by`, `verified_at`, `stale_after`, `sources`), Markdown link graph edges, and TurboQuant search scoring.
  - Wired automatic zero-overhead Turn-1 OKF reconnaissance (`recon.rs`, emitting 0 bytes when no OKF bundle exists, or `[VERIFIED]` / `[STALE]` / `[DRIFTED]` trust-badged concepts when present) and registered the deferred `knowledge_catalog` tool with Plan-Mode read-only enforcement.
- **LMCache-Inspired Chained Prefix-Chunk Engine & Cross-Turn Reference Dedup (`crates/zenko-runtime/src/prefix_cache.rs`, `crates/zenko-providers/src/dialect.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`):**
  - Built parent-chained SHA-256 prompt chunk hashing (`[SystemBase, ToolCatalog, HistoryMessage_0..N]`) for `O(n)` exact prefix-reuse vs. cache-bust attribution (`SystemMutated`, `ToolCatalogChanged`, `HistoryCompacted`, `HistoryDiverged`, `FullHit`), sticky `prompt_cache_key` emission for OpenAI / vLLM / SGLang + LMCache endpoints, and session-frozen Tier-1 micro-skills routing mid-session promotions cleanly to Tier-3 `<session_runtime_context>`.
  - Added cross-turn file-stat `(canonical_path, mtime_ns, byte_len, sha256)` chunk-reference deduplication for repeated unchanged large `read_file` / `knowledge_catalog` reads already inside the live prompt prefix, auto-invalidated on writes or compaction and tracked via `EconomyLedgerKind::PrefixChunkRef`.

## [0.0.44] - 2026-11-27

Refined WebUI chat ergonomics: relocated Workspace Checkpoints from the crowded chat composer bar into each assistant message footer, styled hover hint badges and the Checkpoints menu to match Zenko's 60/30/10 theme, and bounded Agent Activity inside a Thinking-style auto-scrolling box.

### Changed
- **Message-Footer Checkpoints & Minimal Theme-Native Menu (`webui/src/components/chat/{Phase6Bar,ChatStream,ChatElements}.tsx`, `webui/src/components/agents/streaming-response.tsx`, `webui/src/App.tsx`):**
  - Removed the Checkpoints pill from `PromptComposer`'s right toolbar (`WorkspaceToolsPopovers`) so the chat input stays cleanly on a single row, and moved Checkpoints into a subtle `CheckpointMenuButton` right alongside Copy, Retry, and token stats at the end of assistant messages (matching each checkpoint to its exact turn `event_id` while keeping all session checkpoints accessible from the latest turn).
  - Replaced raw browser `title` attributes on Checkpoints and Session Tasks with global `<ZenkoTooltip>` hover hint badges honoring the active theme.
  - Redesigned the Checkpoints popover into a compact, minimal surface with a recessed segmented `Code + Chat | Code | Chat` switcher, a custom theme-native `Force` checkbox (replacing the native white browser checkbox), subtle turn highlighting, and compact inline diff previews.
- **Bounded Scrollable Agent Activity Box (`webui/src/components/chat/{ChatElements,ChatStream}.tsx`):**
  - Wrapped `ActivityDisplay` tool execution lists in `<CompactScrollArea>` matching the `Thought for Xs` recessed surface, slim themed scrollbar, edge fade, and `stickToBottom` live tracking (`max-h-48` while working, `max-h-56` when complete), alongside crisp `Thinking · Xs` and `Agent Activity (N)` section headers in `LiveAssistantTurn` so thinking and tool calls stay visible together without endless page scrolling.

## [0.0.43] - 2026-11-27

Hardened `v0.0.42`'s Shunt gate, Service Briefing parser, and Token Economy accounting to eliminate every remaining inline literal and replace sequential `if`/`else if` guards with pure declarative tables and finite-state machines.

### Changed
- **Declarative Core Tables & Typed Shunt Enums (`crates/zenko-core/src/{constants,types,registry}.rs`):**
  - Centralized all Shunt metadata keys, shell slice flags/defaults, glob chars, byte/token estimation constants, `SUBAGENT_ROLE_EXPLORER`, and Backstage YAML/CODEOWNERS schema keys & caps in `constants.rs`.
  - Replaced stringly-typed Shunt actions/sources and inline `"head"`/`"tail"` matching with typed `ShuntActionKind`, `ShuntSourceKind`, `ShuntShellBinBehavior`, and a single `SHUNT_SHELL_BIN_SPECS` declarative lookup table (`find_shunt_shell_bin`).
- **Pure State-Machine Dispatch (`crates/zenko-runtime/src/{shunt,tool_router,economy/mod}.rs`, `crates/zenko-tools/src/{service_brief,batch}.rs`):**
  - Replaced sequential `if ... { continue; }` guards in `shunt::detect_shell_bulk_read` with an explicit `(ShellArgLexState, ShellArgToken)` finite-state machine (`classify_shell_arg_token` + exhaustive `match`).
  - Replaced `if ... else if ...` branches in `service_brief::format_service_brief` and `economy::record_tool_outcome_in_economy_trace` with exhaustive tuple `match` dispatch.

## [0.0.42] - 2026-11-27

Added a native pure-Rust **Tier-Aware Shunt Context-Protection Gate**, fast-tier **`drafter`** boilerplate subagent role, zero-LLM **Repo-Native Service & Ownership Briefing** (`catalog-info.yaml` + `CODEOWNERS`), and built-in **`shunt-delegation.md`** skill inspired by **`spotify/portal-ai-plugins`** (`shunt`, `service`, and `fleetshift`) — with zero `/commands`, zero new external crates, zero hardcoding, zero regex, and zero `if/else` ladders.

### Added
- **Tier-Aware Shunt Context-Protection Gate (`crates/zenko-runtime/src/{shunt,tool_router,policy}.rs`, `crates/zenko-core/src/{constants,config,types}.rs`):**
  - Added declarative `ShuntConfig` (`[economy.shunt]`: `enabled`, `mode: ShuntMode::Off | Advise | Redirect`, `min_lines = 350`), centralized `SHUNT_*` constants, `ORCH_STAGE_SHUNT`, and explicit `read_file(raw=true)` opt-out.
  - Built a zero-regex unpiped shell bulk-read detector (`detect_shell_bulk_read`) reusing `policy.rs`'s single-pass POSIX shell lexer + exact `ShellSliceBound` arithmetic (`FullFile`, `ExplicitLines`, `FromStartLine`) so piped commands (`cat f | grep ...`) and small slices (`head -n 40`, `tail -n +550`) pass untouched while unpiped dumps (`cat`, `less`, `more`, `nl`, `bat`, `head -500`, `tail -n +1`) and unconstrained large `read_file` calls are intercepted on expensive `Lead`/`Plan`/`Advisor` tiers.
  - Enforced automatic tier-awareness (`is_fast_tier_context` via `model_slot_rank` + `SubagentModelTier::Fast`), kernel `openat(O_NOFOLLOW)` bounded line counting, "Never Worse" byte-savings verification, zero-symbol fail-open protection for plain logs/CSV/prose `read_file`, and `artifact:` CCR immunity.
  - Added `EconomyLedgerKind::Shunt` (`shunt_hits`, `shunt_tokens_saved`) across SQLite (`zenko-memory`), `TurnEconomyTrace` & `batch_tools` (`zenko-runtime`), `token_economy` (`zenko-tools`), `zenko economy gain` (`zenko-cli`), and WebUI `TokenEconomyPanel`.
- **Fast-Tier `drafter` Subagent Role & `shunt-delegation.md` Skill (`crates/zenko-core/src/registry.rs`):**
  - Added the `drafter` role (`SubagentModelTier::Fast`, `max_iterations: 6`, scoped strictly to FS/search/edit tools with zero shell/git/network/spawning) for cheap mechanical boilerplate, DTOs, fixtures, and unit-test scaffolds.
  - Added the pure-ASCII built-in `shunt-delegation.md` skill and updated `<token_economy>` prompt directives to guide automatic `explorer`/`drafter` cost-tier delegation and 4-stage Fleetshift-style dry-run migration loops without `/commands`.
- **Zero-LLM Repo-Native Service & Ownership Briefing (`crates/zenko-tools/src/service_brief.rs`, `crates/zenko-runtime/src/orchestrator/recon.rs`):**
  - Built a deterministic indentation-stack YAML subset parser for CNCF Backstage `catalog-info.yaml`/`catalog-info.yml` (kind, name, owner, lifecycle, system, type, `providesApis`, `dependsOn`, and runbook/TechDocs annotations) plus a single-pass `CODEOWNERS` scanner over kernel-confined `openat(O_NOFOLLOW)` handles.
  - Wired into Turn-1 parallel read-only recon as a compact `service_brief:` line (0 bytes emitted when neither file exists).

## [0.0.41] - 2026-11-26

Added a unified pure-Rust **Structural Code Intelligence, Trigram Search, Atomic Refactor, Semantic Diff & Event-Driven Watcher** suite inspired by **`tokei`**, **`tgrep`**, **`ast-grep`**, **`sd`**, **`ripide`**, **`difftastic`**, and **`watchexec`** — with zero new external crates, zero C/tree-sitter bloat, zero `/commands`, zero hardcoding, zero regex, and zero `if/else` ladders.

### Added
- **Shared Declarative Language Syntax Table & Built-in Skill (`crates/zenko-core/src/{constants,types,registry,config}.rs`):**
  - Added 20-language `LANGUAGE_SYNTAX_TABLE` (`LanguageSyntaxSpec` + `find_language_syntax_by_ext`), `TOOL_CODE_REFACTOR`, `CodeRefactorAction`, `is_code_refactor_args_mutating`, `WorkspaceWatcherConfig.exclude_glob`, `ReconSummary.language_summary`, and the built-in `structural-refactor.md` skill.
  - Wired `TOOL_CODE_REFACTOR` into `PLAN_MODE_SCOPED_TOOLS`, `explorer`/`architect`/`critic`/`researcher` read-only subagent roles, and `verifier` deny-list.
- **Tokei-Style Deterministic FSM Code-Stats & Recon (`crates/zenko-tools/src/code_stats.rs`, `crates/zenko-runtime/src/orchestrator/recon.rs`):**
  - Built a zero-regex byte FSM counting `code`, `comments`, and `blanks` across nested block comments and string literals, surfaced automatically as a compact `languages:` line in Sovereign Orchestrator Turn-1 `<situational_awareness>`.
- **Lazy In-Process `tgrep` Trigram Accelerator (`crates/zenko-tools/src/trigram.rs`, `search.rs`):**
  - Added a bounded-RAM 3-byte trigram inverted index with incremental `(mtime, len)` validation, deterministic zero-regex literal-run extraction for both fixed strings and regex queries, oversized-file passthrough (zero false negatives), and sorted posting-list intersection wired transparently into `code_search` and `code_refactor`.
- **Pure-Rust Token-Tree Unifier (`ast-grep`), Code-Only Replace (`sd`/`ripide`), Relative-Import Move (`ripide`) & Dijkstra Semantic Diff (`difftastic`) (`crates/zenko-tools/src/{struct_code,refactor_tool,git}.rs`):**
  - Implemented a balanced delimiter token-tree lexer and structural metavariable matcher/rewriter (`$X`, `$$$ARGS`, `$_`, repeated-variable equality `$X == $X`, comment & formatting insensitivity).
  - Implemented prefix/suffix-pruned weighted Dijkstra shortest-path token diffing (`compute_structural_diff`) wired into both `code_refactor(action="struct_diff")` and `git_tool(action="diff", structural=true)` to collapse formatting/comment-only diffs.
  - Registered the unified deferred `code_refactor` tool (`stats`, `struct_search`, `struct_rewrite`, `replace` with `code_only`/`whole_word`, `move_imports`, `struct_diff`) with Plan Mode `dry_run: true` preview support, two-phase kernel `O_NOFOLLOW` atomic commits, and `FileStateBridge` sync.
- **Watchexec-Inspired Event-Driven Watchers (`crates/zenko-runtime/src/watchers.rs`):**
  - Added pure-Rust Linux `inotify` (`libc::inotify_init1` + `tokio::io::unix::AsyncFd`) for immediate OS-event wakeup with portable polling fallback, layered `WatcherFilter` (`skip_dirs -> .gitignore -> include_glob -> exclude_glob`), and true trailing-edge debounce resetting on event bursts.

## [0.0.40] - 2026-11-26

Hardened `v0.0.38`–`v0.0.39` modules to zero remaining hardcoded protocol/mode literals, pure enum state machines, and 100% kernel `O_NOFOLLOW` confinement across all file and LSP mutation paths.

### Changed
- **Declarative Unified-Diff & `read_file` State Machines (`crates/zenko-core/src/constants.rs`, `crates/zenko-tools/src/{codex_patch,fs_tools}.rs`):**
  - Centralized all Codex patch markers, unified-diff markers, `UNIFIED_DIFF_GIT_META_PREFIXES`, `READ_FILE_MODE_*`, `JAIL_DIR_CREATE_MODE`, `JAIL_TMP_FILE_MODE`, `JAIL_TMP_FILE_PREFIX`, `BRAIN_TRUTH_PREVIEW_CHARS`, and `MEM_DOC_*` constants in `zenko-core/src/constants.rs`.
  - Replaced sequential `if ... continue` guards in `parse_unified_diff_patch` with a pure `(UnifiedDiffState, UnifiedLineToken)` enum state machine (`classify_unified_line` + exhaustive `match`).
  - Replaced stringly-typed `ReadFileTool::execute` branches with a `ReadFileRequestMode` enum (`Outline | Symbols | Lines`) + exhaustive `match`.
- **100% Kernel `O_NOFOLLOW` Confinement (`crates/zenko-tools/src/{jail,fs_tools,lsp}.rs`):**
  - Flattened `open_dir_confined` in `jail.rs` into pure `match` dispatch using centralized POSIX mode/prefix constants.
  - Migrated `apply_patch` `Delete` planning branches and all `lsp_tool` write/create/rename/delete commits onto `read_jailed_string_async`, `atomic_write_in_ctx`, and `remove_jailed_in_ctx`, removing the legacy non-`O_NOFOLLOW` `atomic_write` helper completely.

## [0.0.39] - 2026-11-26

Integrated six native pure-Rust precision file-I/O, context-diet, and prose-adaptation upgrades inspired by **`ckanthony/Chisel`** and **`JayPokale/Chisle`** — with zero `/commands`, zero new eager tool schemas, zero regex, zero hardcoding, and full KV-cache stability.

### Added
- **Kernel-Enforced TOCTOU-Proof File Confinement (`crates/zenko-tools/src/jail.rs`, `fs_tools.rs`):**
  - Added POSIX directory-FD traversal (`openat` + `O_NOFOLLOW | O_CLOEXEC`, `mkdirat`, `fstatat(AT_SYMLINK_NOFOLLOW)`, `renameat`, `unlinkat`) via `open_jailed_read_file`, `read_jailed_string_bounded`, `atomic_write_jailed`, and `remove_jailed_file` (with safe cross-platform non-Unix fallbacks), eliminating concurrent symlink-swap TOCTOU races across `read_file`, `write_file`, `hash_edit`, and `apply_patch`.
- **Standard Unified Diff Support in `apply_patch` (`crates/zenko-tools/src/codex_patch.rs`, `fs_tools.rs`):**
  - Added a zero-regex deterministic POSIX/Git unified-diff state-machine parser (`parse_unified_diff_patch` + `parse_auto_patch`) supporting raw or fenced ` ```diff ` payloads (`diff --git`, `--- /dev/null`, `+++ /dev/null`, `rename from`/`rename to`, `@@ -old +new @@` context headers) directly through `apply_patch`'s two-phase atomic commit and tolerant `seek_sequence_all` matcher.
- **One-Shot Targeted `symbol` Reading & Context-Diet Footer in `read_file` (`crates/zenko-tools/src/outline.rs`, `fs_tools.rs`):**
  - Added deterministic ranked symbol-span lookup (`find_outline_symbol_spans`) and optional `symbol` / `symbols` parameters on `read_file` to return ONLY targeted symbol(s)' hash-anchored `line:hash|` lines in a single call (with inline symbol recovery if missed and `FileStateBridge` freshness tracking).
  - Appends a compact 1-line context-diet hint when an unwindowed `read_file` truncates a large file (`>= 300` lines), steering toward `mode="outline"`, `symbol`, or `ranges`.
- **$O(\Delta)$ Atomic `append` Mode on `write_file` (`crates/zenko-tools/src/fs_tools.rs`):**
  - Added optional `append: true` to `write_file` using `O_NOFOLLOW` atomic writes, stale-read external-modification protection, and unified diff output without requiring full-file rewrites.
- **Anti-Manufactured-Structure Prose & Custom-Style Auto-Yield (`crates/zenko-core/src/{constants,registry}.rs`, `crates/zenko-memory/src/snapshot.rs`, `crates/zenko-runtime/src/runtime/{mod,turn}.rs`):**
  - Refined `CONCISE_MODE_REGISTRY` directives (`Lite`/`Full`/`Ultra`) to suppress manufactured headings, checklists, and recap bloat on simple answers.
  - Added deterministic zero-regex `detect_custom_prose_style` over `USER.md`, `SOUL.md`, and `<repo_rules>`: automatically yields default prose compression when a user or repo specifies an explicit output style (unless overridden live via `orchestrate_control`), while keeping Code Minimalism and Read-Less active.
- **Net-Positive Short-Task Overhead Guard (`crates/zenko-runtime/src/orchestrator/{triage,mod}.rs`, `runtime/turn.rs`):**
  - Added `is_short_trivial_turn` using strictly objective structural signals (`ExecutionTier::Standard`, non-first-turn, non-Plan, `complexity_score == 0`, short single/two-line prompt) to skip redundant volatile turn scaffolding and initial bloat nudges on tiny follow-ups without altering frozen Tier-1/Tier-2 KV prefixes.

## [0.0.38] - 2026-11-26

Added a native pure-Rust, git-versioned **Project Brain** knowledge-base engine (`mindmuxai/brain.md`-interoperable) wired directly into Zenko's Sovereign Orchestrator, Tier-2 KV-cache-safe snapshot index, Plan Mode policy, and deferred toolset — with zero `/commands`, zero hardcoding, zero regex, and zero `if/else` ladders.

### Added
- **Declarative Project Brain Schema, Root Slots & Built-in Skill (`crates/zenko-core/src/{constants,types,registry}.rs`):**
  - Centralized `TOOL_PROJECT_BRAIN`, all `BRAIN_*` file/layout/limit constants, typed enums (`BrainPageCategory`, `BrainPageStatus`, `BrainTimelineKind`, `BrainRootSlot`, `BrainAction`), `is_brain_tool_args_mutating`, 6 declarative `BRAIN_ROOT_SLOTS` (`background`, `architecture`, `flow`, `mindmap`, `stack`, `roadmap`), and the built-in `project-brain.md` skill template.
  - Added `TOOL_PROJECT_BRAIN` to `PLAN_MODE_SCOPED_TOOLS`, `COMPACTION_PROTECTED_TOOLS`, and read-only subagent roles (`explorer`, `architect`, `critic`, `researcher`).
- **Pure-Rust Project Brain Engine (`crates/zenko-memory/src/brain.rs`, `snapshot.rs`):**
  - Implements correct-by-construction `BRAIN.md` + `brain/<slot>.md` + `brain/pages/<id>.md` parsing and atomic temp-file-rename writes with `<!-- compiled_truth -->` compiled-truth sections and append-only `## Timeline` history (preserving architectural reversals).
  - Supports workspace-jailed `.mindmux/preferences.json` (`brainRoot`) with path-traversal protection, deterministic secret redaction, token-overlap search (with optional archived/reversed page recall), and BFS impact-graph traversal (`affects` + backlinks).
  - Emits a compact Tier-2 `<project_brain_index>` inside `SnapshotManager` strictly when the repo has a Project Brain (zero bytes when unused) and tracks `project_brain_pages_count`.
- **Deferred `project_brain` Tool & Autonomous Orchestrator Integration (`crates/zenko-tools/src/brain_tool.rs`, `crates/zenko-runtime/src/{policy,tool_router,orchestrator/{recon,guard},runtime/{mod,turn}}.rs`):**
  - Registered `ProjectBrainTool` (`ToolExposure::Deferred`, `ToolSet::Memory`) with optional `SecretVault` redaction and read-only vs mutating policy gating across Plan Mode, `OrchestratorPhase` (`classify_tool_category`), read-only subagents, and workspace mutation watermarks.
  - Auto-queries `brain/` (including reversed/archived pages) during parallel recon (`run_parallel_recon`), records in-session memory deltas on mutating `project_brain` actions without invalidating KV prefixes, and emits a compact `<orchestrator_hint type="project_brain_capture">` after committed `record_brainstorm` specs in Project Brain repos.
- **Context Observability (`context_tools.rs`, `jobs_hub_queue.rs`, `webui/src/lib/types.ts`, `PromptComposer.tsx`):**
  - Surfaced `project_brain_pages_count` across `ContextBreakdown`, `context_inspect`, CLI `zenko context`, and the WebUI Context Breakdown popover.

## [0.0.37] - 2026-11-26

Hardened `v0.0.34–v0.0.36` modules against Zenko's zero-hardcoding, zero-duplication, and pure `match`/pipeline engineering standards.

### Changed
- **Centralized Constants (`crates/zenko-core/src/constants.rs`):** Extracted all remaining inline literals (`READ_LESS_EXIT_CODE_PREFIX`, `SMART_CRUSHER_TOON_TABULAR_MIN_ITEMS`, `SMART_CRUSHER_TOON_INIT_CAP_BYTES`, `SMART_CRUSHER_ERROR_HTTP_MIN_CODE`, `SMART_CRUSHER_NULL_ERROR_VALUES`, `SMART_CRUSHER_OUTLIER_SKIP_KEYS`, `DOX_SCOPED_RULES_TAG_OPEN`, `DOX_SCOPED_RULES_TAG_PREFIX`, `DOX_SCOPED_RULES_TAG_CLOSE`, `DOX_SCOPED_RULES_META_KEY`) and shared them across `tool_router.rs`, `compaction.rs`, `runtime/mod.rs`, `runtime/turn.rs`, `read_less/mod.rs`, `smart_crusher.rs`, and `toon.rs`.
- **Single-Parse SmartCrusher & Shared Helper (`smart_crusher.rs`, `read_less/mod.rs`):** Deduplicated `split_optional_exit_header` across `read_less` and eliminated redundant double JSON parsing on Tier-1 -> Tier-2 handoff.
- **Pure `match` & Combinator Pipelines (`toon.rs`, `read_less/mod.rs`):** Replaced all remaining `if / else if` chains in TOON encoding, round-trip decoding, and Read-Less dispatch with exhaustive `match` state transitions and `.or_else()` pipelines.

## [0.0.36] - 2026-11-26

Upgraded SmartCrusher's lossless Tier-1 JSON compressor with a native pure-Rust **TOON (Token-Oriented Object Notation)** encoder (`toon-format/toon`-inspired; zero external crates, zero regex, mathematically round-trip verified).

### Added
- **Native Pure-Rust TOON Encoder & Round-Trip Verifier (`crates/zenko-runtime/src/read_less/toon.rs`):**
  - Implements indented objects, safe single-key chain folding (`meta.pagination:`), inline primitive arrays (`tags[5|]: ...`), tabular uniform arrays (`items[N]{...}:`) with automatic `,` vs `|` delimiter selection to avoid quote bloat, 1-level uniform nested field groups (`author{login,role}`), keyed tabular maps (`services[4:]{ms,status}:`), and minimal quoting rules preserving exact JSON types (including leading-zero strings like `"05"` and literal dotted keys).
  - Enforces O(1) early-abort byte caps (`SMART_CRUSHER_TOON_MAX_BYTES = 3.2 KiB`) and a pure-Rust round-trip decoder in unit tests proving `decode_toon(encode_toon(v)) == v` losslessness.
- **SmartCrusher Tier-1 TOON + "Never Worse vs Minified JSON" Gate (`smart_crusher.rs`, `read_less/mod.rs`, `constants.rs`):**
  - Replaced flat-only Tier-1 CSV with full lossless TOON covering wrapped API/MCP objects, nested sub-object columns, keyed maps, and medium minified JSON (`>= 256 B`, even below `read_less_min_bytes`).
  - Strictly gates TOON output against minified JSON (`serde_json::to_string`), emitting TOON only when it beats minified JSON (`>= 20%` vs minified or `>= 30%` vs pretty raw while still beating minified) and handing off oversized (`> 40` rows) or irregular payloads to Tier-2 Scored Keep/Drop.
  - Added `ReadLessShape::Toon` (`[read-less: toon (<family>), ...]`) so `token_economy` and tool-result metadata track TOON savings cleanly.

## [0.0.35] - 2026-11-26

Closed all seven end-to-end wiring seams across JIT scoped DOX rules, Stage-A microcompaction, daemon-restart hydration, medium-JSON SmartCrusher, CLI `zenko context`, WebUI `TokenEconomyPanel`, and provider wire canonicalization.

### Fixed
- **Post-Spill JIT Scoped Rule Injection (`crates/zenko-runtime/src/tool_router.rs`):** Moved `<scoped_repo_rules>` auto-injection strictly after oversized artifact spilling so reading a large file inside a documented subtree never truncates or hides its injected subtree rules inside a spill artifact.
- **Stage-A Microcompaction Rule Preservation (`crates/zenko-runtime/src/compaction.rs`):** Extracted and preserved any `<scoped_repo_rules ...>...</scoped_repo_rules>` blocks alongside `[microcompacted ...]` stubs so long sessions collapse bulky file reads without causing subtree-rule amnesia.
- **Daemon-Restart Scoped-Rule Hydration (`crates/zenko-runtime/src/runtime/{mod,turn}.rs`):** Persisted `scoped_rules_injected` onto SQLite `ToolResult` events and added `hydrate_loaded_scoped_rules` (scanning post-checkpoint metadata + inline `<scoped_repo_rules>` markers) on turn start and `inspect_session_context`, preventing duplicate rule injection after daemon restarts.
- **Medium Minified JSON Tier-1 Lossless Tabular CSV (`crates/zenko-runtime/src/read_less/{mod,smart_crusher}.rs`):** Enabled strictly lossless Tier-1 CSV conversion (`try_crush_json_tabular_only`) for medium uniform JSON arrays (`>= 256 B`, below `read_less_min_bytes`) while keeping lossy Tier-2 gated by `min_bytes`.
- **CLI, WebUI, Schema & Prompt Alignment (`jobs_hub_queue.rs`, `TokenEconomyPanel.tsx`, `dialect.rs`, `search.rs`, `registry.rs`):**
  - Added `KV Prefix` stability status/warnings and `Scoped DOX` loaded/indexed counts to human-readable `zenko context`.
  - Added structured `DOX Subtree Drift` breakdown (`doc_path` + affected files) to the WebUI `TokenEconomyPanel` Code Minimalism Audit card.
  - Canonicalized historical assistant `tool_calls` arguments via `canonicalize_json_value`, updated `code_search`'s `with_hashes` schema description for file-grouped output, and referenced `dox_drift` / `dox-tree` inside `render_minimalism_prompt_block`.

## [0.0.34] - 2026-11-26

Implemented six native Rust Headroom- and DOX-inspired context-efficiency, KV-cache alignment, and hierarchical subtree documentation upgrades (zero ML/ONNX, zero regex, zero `/commands`).

### Added
- **SmartCrusher 2-Tier JSON Compressor (`crates/zenko-runtime/src/read_less/smart_crusher.rs`):**
  - **Tier 1 (Lossless Tabular JSON → CSV):** Automatically converts uniform flat scalar object arrays (`6..=40` rows, `>= 80%` key overlap, `<= 2.4 KiB` saving `>= 30%` bytes) into lossless RFC-4180 CSV with zero dropped rows.
  - **Tier 2 (Scored Keep/Drop):** Replaces blind head-only JSON array truncation with deterministic signal scoring keeping first 2 + last 2 items, 100% of error/failed/`status >= 400`/`ok == false` items (bounded), single-pass Welford `> 2σ` numeric outliers, and tool-argument query keyword matches while preserving `_total_items`, `_omitted_items`, `_item_keys`, `_kept_reasons`, and raw `artifact:` CCR handles.
- **CacheAligner Schema Canonicalization & Tier-1 Prefix Volatility Guard (`zenko-providers/src/dialect.rs`, `zenko-memory/src/snapshot.rs`):**
  - Deterministically sorts `ChatRequest.tools` and recursively `BTreeMap`-canonicalizes every `ToolSpec.parameters` JSON schema before wire serialization so dynamic MCP/tool definitions never churn provider KV caches.
  - Added zero-regex Tier-1 volatility detection flagging ISO-8601 timestamps, RFC-4122 UUIDs, or mutable key headers inside `SOUL.md` / root `<repo_rules>`, surfaced in `ContextBreakdown`, `context_inspect`, and WebUI Context Breakdown.
- **Lossless File-Grouped `code_search` Output (`crates/zenko-tools/src/search.rs`):**
  - Groups matches and context lines under a single `<file>:` header (`  line:hash| text` / `  line- text`) instead of repeating full file paths on every line — 100% lossless with exact line numbers and hash anchors preserved.
- **DOX Hierarchical `<repo_doc_tree>`, JIT Ancestor Auto-Injection, Drift Guard & `dox-tree` Skill (`zenko-memory/src/snapshot.rs`, `zenko-runtime/src/{runtime/mod,runtime/turn,tool_router}.rs`, `zenko-tools/src/minimalism.rs`, `zenko-core/src/registry.rs`):**
  - Indexes nested `AGENTS.md`/`ZENKO.md`/`CLAUDE.md`/`RULES.md` subtree docs (depth `<= 4`, `.gitignore`-aware, purpose-summarized) into Tier-2 `<repo_doc_tree>` without invalidating Tier-1 KV prefixes.
  - Automatically walks ancestor directories on `read_file`, `write_file`, `hash_edit`, and `apply_patch` and injects unseen nested `<scoped_repo_rules path="...">` once per session (cleared on Stage-B compaction and checkpoint rewind).
  - Added deterministic `dox_drift` checks to `code_minimalism(action="audit_diff")` flagging untouched nested DOX docs after structural subtree edits, plus the built-in `dox-tree` skill encoding the 6-section DOX contract.

## [0.0.33] - 2026-11-26

Implemented four native Rust `rtk-ai/rtk`-inspired tool-output optimization and analytics upgrades (zero regex, zero external shell hooks, zero `/commands`) fully integrated with `ZMode`, `token_economy`, WebUI, and CLI.

### Added
- **Command-Aware Ecosystem Shapers (`crates/zenko-runtime/src/read_less/{mod,command_shapers}.rs`):**
  - Replaced monolithic `read_less.rs` with a modular zero-regex pipeline classifying `shell_exec` and `git_tool` invocations (`cargo`/`rustc`/`clippy`, `tsc`, `eslint`/`biome`/`oxlint`/`ruff`/`mypy`/`golangci-lint`, `git diff/log/status`, `npm`/`pnpm`/`yarn`/`bun`/`pip`/`uv`, `docker`/`podman`/`kubectl`, and multi-ecosystem test runners including `cargo test`, `pytest`, `vitest`/`jest`, `go test`, and `playwright`).
  - Added `ZMode`-governed compiler & linter diagnostic grouping (by severity + code/rule with exact `file:line:col` preserved), lockfile/generated `git diff` folding (`Cargo.lock`, `package-lock.json`, `pnpm-lock.yaml`, `dist/`, etc.), compact 1-line `git log`, carriage-return progress normalization, package-install condensing, and Docker BuildKit layer collapsing.
- **Native Failure Tee Recovery & `raw: true` Bypass (`shell.rs`, `tool_router.rs`):**
  - On failed (`is_error`) tool outputs, atomically persists verbatim raw bytes (`0600`) to `artifact:<session>/<call>.txt` before applying error-preserving compression (and archives raw error logs even when uncompressed above 768 B) with explicit `[failure-tee: ...]` handles.
  - Added optional `raw: true` bypass parameter on `shell_exec` tracked honestly under `EconomyLedgerKind::RawBypass`.
- **Zero-Regex SHA-256 Trust-Gated Declarative Filter DSL (`crates/zenko-runtime/src/read_less/custom_filters.rs`, `sqlite/economy.rs`):**
  - Added declarative TOML filter support (`schema_version = 1`) for user-global `~/.zenko/filters.toml` and workspace `<repo>/.zenko/filters.toml` using zero-regex prefix/substring/repeat/truncation rules and inline `[[tests.<name>]]` self-verification.
  - Enforced tamper-evident SHA-256 content-hash trust pinning in SQLite (`trusted_filter_files`) so untrusted or modified project filter files never execute until explicitly approved.
- **Per-Command Gain Analytics, Missed-Savings `discover`, WebUI & CLI (`sqlite/economy.rs`, `economy_tool.rs`, `api/economy.rs`, `TokenEconomyPanel.tsx`, `commands/economy.rs`):**
  - Added `command_family` tracking to `economy_ledger` (`by_command` breakdown) and `discover_missed_savings` scanning recent SQLite `session_events` for large uncompressed commands with ready-to-paste `.zenko/filters.toml` starter rules.
  - Extended `token_economy` with `discover` and `verify_filters`, added WebUI routes (`GET /api/economy/discover`, `GET /api/economy/filters/verify`, `POST/DELETE /api/economy/filters/trust`) and 60/30/10 UI controls in `TokenEconomyPanel`, and added `zenko economy gain | discover | trust | untrust | verify-filters`.

## [0.0.32] - 2026-11-26

Bundled all context-compression, code-minimalism, and token-economy systems under a single declarative **`ZMode`** (`lite`, `balanced` [default], `high`, `ultra`) engine and replaced the Chat UI Caveman button with `ZMode`.

### Added
- **Unified Declarative `ZMode` Registry & Presets (`zenko-core/src/{constants,types,registry,config}.rs`):**
  - Added `ZMode` (`Lite`, `Balanced` [default], `High`, `Ultra`) and `ZMODE_REGISTRY` bundling Concise Prose, 7-rung Code Minimalism + Auto Bloat Guard, 3-tier Dedup/Scrub/Read-Less thresholds, Microcompaction/Stage-B Compaction trigger ratios, Auto Micro-Skills, Soft Tool Pruning cadence, and P90 Loop Guard multiplier while keeping KV-cache freeze, deferred tool loading, error-salvaging artifact spilling, Auto-Clarity, and safety invariants always on.
  - Added `ZenkoConfig::apply_zmode` (atomic preset application) and `ZenkoConfig::is_zmode_customized` (automatic custom override detection when users fine-tune individual knobs).
- **Live Runtime, Orchestrator & API Switching (`zenko-tools`, `zenko-runtime`, `zenko-webui`):**
  - Added `zmode` parameter to `orchestrate_control` (zero `/commands`) with live mid-turn Tier-3 hints and SSE `zmode` stage updates.
  - Added `PATCH /api/context/zmode` (persisting to `zenko.toml` and updating active session overrides atomically), plus `zmodes` and `zmode_customized` in `/api/bootstrap`, `/api/sessions/:id/context`, `/api/context/concise`, and `/api/economy/config`.
- **Chat UI, Context Breakdown, Settings & Studio `ZMode` Control (`webui/`):**
  - Replaced `CavemanModeControl.tsx` completely with `ZModeControl.tsx` (`<Zap />` icon, 1-click cycle + rich 4-tier profile popover with spec chips and custom-knob reset) preserving all 6 Appearance Studio layouts (`split_pill`, `accent_solid`, `soft_tint`, `outline_mono`, `minimal_ghost`, `segmented_bar`), shapes, chromes, and accent overrides under backward-compatible theme config keys.
  - Unified the Context Breakdown popover live switcher and Settings (`SetupView.tsx`) into the **`ZMode Engine`** card with an expandable **Fine-Tune Context Overrides** drawer synchronized with `TokenEconomyPanel`.

## [0.0.31] - 2026-11-25

Closed all four remaining end-to-end wiring seams across `batch_tools`, checkpoint rewinds, background subagent collection (`agent_wait`), and `code_minimalism` text summaries.

### Fixed
- **`batch_tools` Output-Dedup & CCR Recovery Unwrapping (`types.rs`, `batch.rs`, `runtime/bridges.rs`, `economy/mod.rs`):**
  - Added `output_dedup_tokens_saved` and `ccr_recovery` fields to `BatchToolStepOutcome`, extracted them cleanly across both sequential and wave-parallel `batch_tools` paths (without double-counting into `read_less_tokens_saved`), and unwrapped them in `record_tool_outcome_in_economy_trace`.
- **Unified Rewind Cache Invalidation (`runtime/mod.rs`, `tasks_checkpoints.rs`, `ipc.rs`, `goals.rs`, `mcp.rs`, `dag_checkpoints.rs`):**
  - Added `AgentRuntime::rewind_checkpoint` and routed all 5 rewind callers (WebUI, IPC, Goal Loops, MCP, CLI) through it so every rewind atomically clears `SessionOutputDedup` (and `file_state` on code restores), preventing stale `[dedup:]` references to abandoned branches.
- **Background Subagent Output Eligibility (`crates/zenko-core/src/constants.rs`):**
  - Added `TOOL_AGENT_WAIT` to `READ_LESS_ELIGIBLE_TOOLS` so bulky background subagent result summaries receive automatic 3-tier `dedup`/`scrub`/`read-less` compression.
- **`code_minimalism` Text Summary Parity (`crates/zenko-tools/src/minimalism.rs`):**
  - Surfaced added source code-vs-comment line ratios in `audit_diff` text output and `Output-Dedup` hits/savings + `CCR Recoveries` in `gain` text output.

## [0.0.30] - 2026-11-25

Implemented five native Rust Chisle-inspired minicode and context-efficiency upgrades (zero `/commands`, zero Node hooks, zero regex): single-implementation abstraction & comment-bloat auditing, session-level exact tool-output deduplication, lossless `scrub` & `glob_find` directory grouping, error-salvaging middle elision, and CCR backfire telemetry.

### Added
- **Single-Implementation Abstraction & Comment Bloat Analyzers (`crates/zenko-tools/src/minimalism.rs`, `zenko-core/src/{constants,types,registry}.rs`):**
  - Extended `code_minimalism(action="audit_repo")` with a zero-regex behavioral abstraction checker (`single_impl_abstractions`) flagging Rust `trait`s, `abstract class`es, and method-bearing TS/JS/Java/Kotlin/C# `interface`s with `<= 1` concrete implementation (excluding pure DTO/data interfaces).
  - Extended our single-pass 5-state comment byte FSM to compute file comment ratios and longest narrative comment blocks (`comment_bloat`) plus diff-level added comment-vs-code ratios in `audit_diff`.
  - Updated built-in English skills (`minimal-review.md`, `minimal-audit.md`) and Tier-2 `<code_minimalism>` directives with Context Diet rules and strict one-finding-per-line zero-praise reviews.
- **3-Tier Deterministic Tool-Output Compression (`crates/zenko-runtime/src/{read_less,artifacts,tool_router}.rs`):**
  - **Tier 1 (`SessionOutputDedup`):** Bounded per-session LRU deduplicator (`READ_LESS_DEDUP_MAX_ENTRIES_PER_SESSION`, auto-cleared on Stage-B compaction and session reset) replacing exact repeated outputs from allowlisted ephemeral tools with a 1-line marker citing the raw `artifact:` handle.
  - **Tier 2 (`ReadLessShape::Scrub` & `ReadLessShape::GlobList`):** Expanded `READ_LESS_ELIGIBLE_TOOLS` to `web_search`, `glob_find`, and `spawn_agent` (strictly keeping `read_file`, `code_search`, `lsp_tool`, and editors exempt), added always-on lossless `scrub` for medium outputs, and added directory-grouped compression for verbose `glob_find` listings.
  - **Tier 3 (Error-Salvaging Middle Elision):** Upgraded `format_head_tail_preview` in `artifacts.rs` to salvage up to 12 unique compiler/panic/failure lines with line numbers from the omitted middle slice before dropping middle noise.
- **Honest Backfire Telemetry & WebUI Visibility (`sqlite/economy.rs`, `economy/mod.rs`, `economy_tool.rs`, `TokenEconomyPanel.tsx`):**
  - Added `EconomyLedgerKind::OutputDedup` and `EconomyLedgerKind::CcrRecovery` tracking exact dedup hits/savings and how often `read_file` / `code_search` explicitly recovers a compressed `artifact:` handle, surfaced in `token_economy(action="status")`, Copy Summary Markdown, and the 60/30/10 WebUI Token Economy & Bloat Audit panel.

## [0.0.29] - 2026-11-25

Fixed stuck/glitchy Cargo build progress animations during `just dev` (and `just build` / `just check` / `just test`) by replacing the buggy external `cargo-pretty` (`nobubbles-0.1.1`) default with a native, tear-free Obsidian Vermilion Cargo progress renderer.

### Fixed
- **Native Tear-Free Cargo Progress Renderer (`scripts/cargo_pretty.py`, `scripts/build.sh`):**
  - Replaced external `cargo-pretty` (`nobubbles-0.1.1`) as the default TTY wrapper — fixing the false `100%` progress stall (`342/343` cached crates locking the bar at `100%` during `zenko-cli` compile/link), hardcoded 20-row absolute cursor addressing (`CSI row;colH`) overflowing short terminals, terminal DSR (`ESC[6n`) hangs, and double-invocation `--unit-graph` startup overhead.
  - Added a zero-dependency, zero-regex native progress renderer (`scripts/cargo_pretty.py`) consuming `cargo --message-format=json-render-diagnostics` on an independent 12.5 FPS (80ms) tick loop with DEC Synchronized Output (`ESC[?2026h`/`ESC[?2026l`), strictly relative 2–5 row inline cursor positioning, run-length batched 60/30/10 Obsidian Vermilion (`#ea5829`) comet animation, clean `SIGINT`/`SIGTERM` cursor restoration, `NO_COLOR=1` and non-TTY fallback, and live test-stream passthrough for `just test`.
  - Retained `ZENKO_PRETTY=external` (external `cargo-pretty`) and `ZENKO_PRETTY=0` (raw Cargo) overrides in `scripts/build.sh`.

## [0.0.28] - 2026-11-25

Completed full Ponytail-inspired Code Minimalism parity with zero-regex dormant dependency detection, accurate new/untracked file diff tracking, WebUI Bloat Audit & Copyable Summary controls, and a live Chat Context Popover minimalism switcher.

### Added
- **Zero-Regex Dormant Dependency Scanner (`crates/zenko-tools/src/minimalism.rs`, `constants.rs`, `types.rs`):**
  - Added `scan_dormant_dependencies` and `DormantDependencyFinding` to `RepoAuditReport`, cross-checking `[dependencies]` in `Cargo.toml` and runtime `"dependencies"` in `package.json` against actual workspace `.rs` / `.ts` / `.tsx` / `.js` / `.jsx` / `.css` references (skipping `-sys` crates, `@types/*`, and sorted `MINIMALISM_IGNORED_DORMANT_DEPS` via `binary_search`).
- **WebUI Bloat Audit Viewer & 1-Click Copy Markdown Summary (`webui/src/components/views/TokenEconomyPanel.tsx`):**
  - Added **Run Bloat Audit** (`GET /api/economy/minimalism/audit`) rendering diff findings, dormant dependencies, duplicate helpers, and thin wrappers strictly in global 60/30/10 theme tokens.
  - Added **Copy Summary** copying a concise Markdown Token Economy & Code Minimalism scoreboard directly to the clipboard.
- **Live Chat Context Popover Minimalism Switcher (`webui/src/components/chat/PromptComposer.tsx`):**
  - Added a compact 4-pill `Code Minimalism` (`Off | Lite | Full | Ultra`) live switcher right below `Concise English` inside the existing Context Breakdown popover (persisting globally and updating the active session immediately).

### Fixed
- **New-File & Untracked-File Diff Tracking (`crates/zenko-tools/src/minimalism.rs`):**
  - Updated `parse_unified_diff_counts` and `analyze_unified_diff` to detect `@@ -0,0 +` hunks emitted by `fs_tools::unified_diff` (`write_file` / `apply_patch`) without double-counting `--- /dev/null`, fixing `new_files_created` counts and new-file bloat guard triggers.
  - Updated `audit_git_diff_minimalism` (unstaged mode) to include brand-new untracked files from `git ls-files --others --exclude-standard` for LOC, oversized-hunk, manifest, and duplicate-symbol analysis.

## [0.0.27] - 2026-11-25

Implemented Zenko's **Native Rust Code Minimalism Engine** (inspired by `DietrichGebert/ponytail`; 100% pure Rust, zero `/commands`, zero regex, zero hardcoding) — adding the 7-rung Simplicity Ladder, deterministic diff/repo bloat & duplicate-helper analysis, comment-scoped shortcut debt scanning, real SQLite net-LOC telemetry, 1-shot orchestrator diff-bloat guards, deferred `code_minimalism` tool, 3 native English skills, and 60/30/10 WebUI controls.

### Added
- **Declarative Code Minimalism Profiles & 7-Rung Simplicity Ladder (`crates/zenko-core/src/{constants,types,config,registry}.rs`):**
  - Added `CodeMinimalismMode` (`off`, `lite`, `full`, `ultra`), `CODE_MINIMALISM_REGISTRY`, `SIMPLICITY_LADDER_RUNGS`, and `render_minimalism_prompt_block` injected into Tier-2 (KV-cache-safe, zero `/commands`, hard safety boundary invariant).
  - Wired live LLM-sovereign switching into `orchestrate_control(minimalism_mode="off|lite|full|ultra")` and persisted session resolution across turns.
  - Seeded 3 built-in English workflow skills in `DEFAULT_SKILL_TEMPLATES`: `minimal-review.md`, `minimal-audit.md`, and `debt-harvest.md`.
- **Zero-Regex Pure-Rust Diff, Bloat & Comment-Scoped Debt Engine (`crates/zenko-tools/src/minimalism.rs`):**
  - Implemented single-pass unified-diff LOC/new-file/manifest/oversized-hunk parser (`parse_unified_diff_counts` & `analyze_unified_diff`) cross-checked against workspace symbols via `outline::extract_outline` and O(log K) binary-searched `MINIMALISM_IGNORED_DUP_SYMBOLS`.
  - Implemented a 5-state comment-scoped byte FSM (`scan_file_debt_markers` / `scan_workspace_debt`) that scans `DEBT:`, `SHORTCUT:`, `HACK:`, `FIXME(debt):`, `TODO(debt):`, and `PONYTAIL:` markers strictly inside comments (zero false positives in string literals or constant tables).
  - Registered the deferred read-only `code_minimalism` tool (`ToolSet::CodeIntel`, actions `audit_diff`, `audit_repo`, `debt_scan`, `gain`) permitted in Read-Only Plan Mode and `explorer`/`architect`/`critic`/`researcher` subagents.
- **Automatic Orchestrator Diff-Bloat Guard & Real SQLite Net-LOC Ledger (`sqlite/economy.rs`, `economy/mod.rs`, `runtime/turn.rs`):**
  - Added SQLite `repo_code_metrics` table recording exact per-repo `+lines_added`, `-lines_deleted`, `new_files_created`, `bloat_hints_issued`, and `debt_markers_last_seen` from every mutating edit/patch/batch diff.
  - Added deterministic 1-shot `maybe_emit_bloat_hint` driven purely by `CODE_MINIMALISM_REGISTRY` thresholds, nudging the orchestrator to run `code_minimalism(action="audit_diff")` when additive churn or new files spike.
- **API & 60/30/10 WebUI Controls (`api/economy.rs`, `api/auth.rs`, `TokenEconomyPanel.tsx`, `PromptComposer.tsx`):**
  - Added `GET /api/economy/minimalism/debt`, `GET /api/economy/minimalism/audit`, and `minimalism_mode` / `auto_bloat_hint` support on `PATCH /api/economy/config`.
  - Integrated the 4-level Code Minimalism selector, Auto Diff Bloat Guard toggle, Net LOC telemetry card, and on-demand Shortcut Debt scanner cleanly into the existing Token Economy panel and Context Breakdown popover.

## [0.0.26] - 2026-11-25

Completed end-to-end Token Economy wiring across `tool_search`, Read-Only Plan Mode & subagents, live Context Breakdown, proactive Tier-2 prompt guidance, and `batch_tools` step telemetry.

### Fixed
- **Demotion-Aware `tool_search` & ToolSet Discovery (`crates/zenko-tools/src/lib.rs`, `runtime/bridges.rs`, `runtime/mod.rs`):**
  - Added `effective_exposure`, `is_deferred_or_demoted`, `exposure_counts_with_demotions`, `list_toolsets_with_demotions`, `search_deferred_bm25_with_demotions`, and `select_deferred_by_scope_with_demotions` so Token-Economy soft-pruned tools stay 100% discoverable via `tool_search` (by `query`, `names`, or `toolset`) and accurately listed as deferred in `list_toolsets`.
- **Read-Only Plan Mode & Subagent Gating for `token_economy` (`constants.rs`, `types.rs`, `policy.rs`, `guard.rs`, `registry.rs`):**
  - Added `EconomyAction::is_mutating`, `is_economy_args_mutating`, and `TOOL_TOKEN_ECONOMY` in `PLAN_MODE_SCOPED_TOOLS`, `evaluate_plan_mode_policy`, `classify_tool_category`, and read-only `architect`/`critic` subagent roles — permitting read-only inspection (`status`, `micro_skills`, `prune_report`, `ledger`) in Plan Mode while blocking mutating actions (`add_micro_skill`, `retire_micro_skill`, `apply_prune`, `restore_tool`, `reaudit`).
- **Live Per-Session Context Breakdown Accuracy (`crates/zenko-runtime/src/runtime/mod.rs`):**
  - Updated `inspect_session_context` to resolve each session's actual `workspace_dir` and `repo_scope`, include soft-demoted tools in schema/exposure counts, include `<token_economy>` and `<repo_micro_skills>` blocks in `tier2_tokens`, and report accurate per-workspace ledger metrics.
- **Proactive KV-Cache-Safe Orchestrator Guidance (`crates/zenko-core/src/registry.rs`, `runtime/turn.rs`):**
  - Added `render_economy_prompt_block` in Tier-2 (active whenever `economy.enabled` is true and the role permits `token_economy`, even when Caveman Mode is `Off`) so the orchestrator proactively uses `token_economy` and `token-economy-audit` without ever mutating Tier-1 KV prefixes.
- **`batch_tools` & `invoke_tool` Economy Trace Unwrapping (`types.rs`, `batch.rs`, `bridges.rs`, `economy/mod.rs`, `turn.rs`):**
  - Propagated `shell_command`, bounded `raw_output_preview` (`ECONOMY_SHELL_OUTPUT_PREVIEW_CHARS`), and `read_less_tokens_saved` through `BatchToolStepOutcome` metadata into `record_tool_outcome_in_economy_trace`, ensuring soft-demoted tools called inside `batch_tools` self-heal, batched shell fail→fix pairs mine micro-skills, and `invoke_tool` `"arguments"` aliases are traced cleanly.

## [0.0.25] - 2026-11-25

Implemented Zenko's **Native Rust Token Economy Engine** (inspired by `microsoft/TokenEconomizer`, 100% native Rust, zero Python, zero regex, zero hardcoding) — adding cross-session repository Micro-Skills, experience-driven soft Tool Pruning, empirical `1.25× P90` Turn-Envelope Loop Guard, and an honest Net ROI Economy Ledger across Core, SQLite, Runtime, Tools, and WebUI.

### Added
- **Zero-LLM Repository Micro-Skills (`crates/zenko-runtime/src/economy/micro_skills.rs`, `sqlite/economy.rs`, `registry.rs`):**
  - Deterministically extracts recurring fail→fix shell command patterns across turns using a pure byte/token command-head parser and 64-bit FNV-1a signatures (zero regex, zero extra LLM calls).
  - Enforces multi-session corroboration (`>= 2` distinct sessions) before promoting `candidate -> active`, injects verified facts into Tier-2 `<repo_micro_skills>` (keeping Tier-1 KV-cache prefix frozen), tracks exposure need-rate (`>= 0.40`), and immediately retires contradicted facts on 1 strike.
- **Experience-Driven Soft Tool Pruning (`crates/zenko-tools/src/lib.rs`, `sqlite/economy.rs`, `runtime/turn.rs`):**
  - Tracks per-repository tool utilization across prompts and sessions while permanently protecting core tools (`ECONOMY_PROTECTED_CORE_TOOLS`).
  - Automatically soft-demotes persistently unused non-core eager tools (`>= 10` prompts across `>= 2` sessions) to `Deferred` (saving full per-turn schema tokens while preserving 100% reachability via `invoke_tool`), self-heals immediately if invoked, and periodically re-audits every 5 completed tasks.
- **Empirical `1.25× P90` Turn-Envelope Loop Guard + Optional Fast Judge (`crates/zenko-runtime/src/orchestrator/guard.rs`, `runtime/mod.rs`):**
  - Records successful per-repo turn lengths in SQLite (`repo_turn_baselines`) and computes a deterministic nearest-rank `1.25× P90` call envelope.
  - Detects high error density and arg-varying repeated tool oscillations when breaching the repo envelope, issuing a bounded 1-shot `<orchestrator_hint type="p90_loop_guard">` redirect (zero LLM default, optional opt-in `fast_model` semantic judge).
- **Honest Net Economy Ledger (`economy_ledger`, `dream.rs`, `PromptComposer.tsx`):**
  - Accounts for Read-Less + Tool-Prune token savings, Micro-Skill injections, and Loop-Guard interventions **minus** background Dream & Fast-Judge overhead tokens/USD.
- **Deferred `token_economy` Tool, Built-in English Skill & WebUI Control Plane (`economy_tool.rs`, `api/economy.rs`, `TokenEconomyPanel.tsx`):**
  - Added deferred `token_economy` tool (`status`, `micro_skills`, `add_micro_skill`, `retire_micro_skill`, `prune_report`, `apply_prune`, `restore_tool`, `reaudit`, `ledger`) with zero eager KV-cache overhead.
  - Seeded built-in `token-economy-audit.md` skill in `DEFAULT_SKILL_TEMPLATES`.
  - Added `/api/economy*` endpoints, the Settings **Token Economy Engine** panel (live switches, Net ROI telemetry, micro-skill add/retire, tool defer/restore/re-audit), and Context Breakdown net economy metrics.

## [0.0.24] - 2026-11-25

Added 1-click Caveman Mode ON/OFF & compression level controls directly in the Chat Input bar and Settings view, plus full Theme Studio button style customization.

### Added
- **Chat Input Caveman Mode ON/OFF & Mode Button (`webui/src/components/chat/CavemanModeControl.tsx`, `PromptComposer.tsx`):**
  - Added a reusable dual-action Caveman Mode control inside the Chat Input toolbar featuring a 1-click ON/OFF toggle (remembering the last active level) and a Mode selector (`Off`, `Lite`, `Full`, `Ultra` from `CONCISE_MODE_REGISTRY`) with live Read-Less CCR & Auto-Clarity toggles.
- **Settings View Caveman Mode & Output Efficiency Card (`webui/src/components/views/SetupView.tsx`, `crates/zenko-webui/src/api/setup_gateways.rs`):**
  - Added a live-synced Caveman Mode ON/OFF switch, compression level cards showing target token savings, Auto-Clarity and Read-Less toggles, and a direct "Customize Chat Button" shortcut into Appearance Studio.
  - Extended `SetupSaveReq` (`POST /api/setup`) to accept optional `concise_mode`, `auto_clarity`, and `read_less` fields alongside immediate `PATCH /api/context/concise` syncing.
- **Appearance Studio Theme Customization (`crates/zenko-core/src/ui.rs`, `studio_schema.rs`, `StudioPreviews.tsx`, `AppearanceStudio.tsx`):**
  - Extended `ComposerSlotConfig` with `show_concise_toggle`, `concise_button_style` (`split_pill`, `accent_solid`, `soft_tint`, `outline_mono`, `minimal_ghost`, `segmented_bar`), `concise_button_shape` (`pill`, `rounded`, `square`), `concise_button_chrome` (`bordered_filled`, `border_only`, `background_only`, `minimal_bare`), and optional `concise_button_accent` override (defaulting strictly to the active 60/30/10 theme accent).
  - Added a dedicated **Chat Input Box -> Caveman Mode Button** studio page with an interactive live preview stage.

## [0.0.23] - 2026-11-25

Fixed `just dev` / `just setup` workspace invocation under `cargo-pretty` and eliminated cold dependency rebuilds on Linux `relatime` filesystems.

### Fixed
- **Virtual Workspace Launch (`scripts/build.sh`):**
  - Scoped `cargo-pretty` strictly to `build` and `test` subcommands (`cargo pretty run` calls `Metadata::root_package()`, which is `None` in virtual Cargo workspaces and fails with `error: a bin target must be available for cargo run`).
  - Updated `just dev` and `just setup` to build via `cargo_run build -p zenko-cli --bin zenko` (auto-building `webui/dist` if missing for `dev`) and then `exec target/debug/zenko web|setup "$@"` directly so the daemon and setup TUI own the TTY cleanly.
- **`relatime`-Safe `cargo-sweep` Retention (`scripts/build.sh`):**
  - Removed `cargo sweep --stamp/--file` (which evicted warm cached `.rlib`s on Linux `relatime` mounts where reads within 24h do not bump `atime`), retaining time-based (`--time`) + hard size-cap (`--maxsize`) sweeping and post-test binary pruning.

## [0.0.22] - 2026-11-25

Hardened Zenko's native English Concise, Read-Less, Markdown Compression, and Script Block subsystems after a full line-by-line audit — eliminating every scattered magic number and inline table, upgrading heuristic loops to deterministic algorithms, and fixing custom shebang execution in `script_block`.

### Changed
- **Zero-Hardcoding Centralization (`crates/zenko-core/src/constants.rs`, `registry.rs`, `snapshot.rs`):**
  - Centralized all Read-Less thresholds & matcher tables (`READ_LESS_*`), Markdown compression tables & protected prefixes (`DOC_COMPRESS_*`), Script Block limits (`SCRIPT_BLOCK_*`, `FILE_MODE_OWNER_EXEC`), and `DEFAULT_SKILL_TEMPLATES` (`systematic-debug`, `concise-review`, `concise-commit`, `concise-explore`) into `zenko-core`.
- **Drain-Style FNV-1a Log Template Clustering & RFC-4180 Quote-Aware CSV FSM (`crates/zenko-runtime/src/read_less.rs`):**
  - Replaced exact-line log deduplication with deterministic 64-bit FNV-1a digit/hex-normalized template clustering (`structural_log_template_hash`), collapsing repeating timestamped/numbered/hex-tagged log families (`[~xN similar lines]`) while preserving diagnostic errors and bottom tails verbatim.
  - Replaced naive `split(delim)` CSV detection with an RFC-4180 quote-aware finite-state column counter (`count_delimited_columns`) handling embedded commas and escaped `""` quotes cleanly without regex.
- **Single-Pass `O(N)` Longest-Match Prose Engine + Quoted-Literal Verbatim Locking (`crates/zenko-memory/src/compress.rs`):**
  - Replaced `O(P × N)` multi-pass string rescanning with a single-pass `O(N)` longest-match word-boundary scanner (`apply_phrase_tables_single_pass`).
  - Extended `segment_inline_line` and `StructuralDigest` validation to lock double-quoted `"literals"` (honoring `\"` escapes) verbatim alongside inline code spans, Markdown links, headings, tables, frontmatter, and fenced code blocks.

### Fixed
- **Custom `#!` Shebang Execution in `script_block` (`crates/zenko-tools/src/blocks.rs`):**
  - Added deterministic `#!` shebang parsing (`parse_shebang_command`) so saved script blocks with custom interpreters (e.g., `#!/usr/bin/env python3`, `#!/bin/bash -e`) execute under their declared interpreter inside the jailed workspace and Linux Landlock write sandbox instead of forcing `/bin/sh`.

## [0.0.21] - 2026-11-25

Closed the final three autonomous automation gaps in Zenko's native English Concise & Read-Less Engine so background memory compression, durable savings telemetry, and concise tool/skill adoption operate automatically without user prompting.

### Added
- **Dream Stage-0 & Post-Patch Auto-Compression (`crates/zenko-runtime/src/dream.rs`, `constants.rs`):**
  - Added deterministic, zero-token `auto_compress_bloated_memory_docs` inside Dream Stage-0 hygiene (runs even offline) and right after Stage-1 doc patches: automatically compacts `USER.md`, `MEMORY.md`, and `PROJECT_MEMORY.md` once they reach 65% of their token cap, saving a `.history/` rollback snapshot before writing and validating headings/code/paths verbatim.
- **Durable SQLite Read-Less Savings Across Restarts (`crates/zenko-runtime/src/runtime/turn.rs`, `mod.rs`):**
  - Persisted `read_less` compression metadata onto SQLite `EventKind::ToolResult` events and hydrated per-branch totals (`sum_persisted_read_less_stats`) inside `inspect_session_context`, so `context_inspect` and the WebUI Context Breakdown retain exact Read-Less savings across daemon restarts and branch switches without double-counting.
- **Autonomous Efficiency Prompt Guidance (`crates/zenko-core/src/registry.rs`):**
  - Added scope-aware autonomous efficiency guidance inside `<concise_mode>` prompting the orchestrator to proactively load `concise-review` / `concise-commit` / `concise-explore` via `skill_view`, save recurring shell workflows as Landlock-sandboxed `script_block`s, and compact bloated memory docs via `memory_tool(action="compress_doc")` (strictly omitting mutation hints in read-only Plan Mode and read-only subagents).
- **Low-Disk Cargo Profiles, Disk-Guarded Build Script & Root `justfile` (`Cargo.toml`, `.cargo/config.toml`, `scripts/build.sh`, `justfile`, `AGENTS.md`):**
  - Added lean `[profile.dev]` / `[profile.test]` settings (`debug = 0` for all 200+ third-party crates, `debug = "line-tables-only"` for workspace crates, `incremental = false`) slashing `target/` footprint by ~75–85% and eliminating multi-GB incremental cache accumulation across version bumps.
  - Upgraded `scripts/build.sh` with a pre-flight disk-space guard, `cargo-sweep` `--stamp`/`--file`/`--maxsize` automatic old-version eviction, post-test executable pruning, `/tmp/zenko_*` cleanup, and storage breakdown reporting (`disk`), exposed cleanly via root `justfile` (`just check`, `just test`, `just build`, `just release`, `just verify`, `just sweep`, `just clean`, `just disk`).

## [0.0.20] - 2026-11-25

Integrated a **100% pure-Rust, 100% English Native Concise & Read-Less Engine** across Zenko (`zenko-core`, `zenko-memory`, `zenko-tools`, `zenko-runtime`, `zenko-webui`, and the embedded WebUI) — bringing output compression modes, Read-Less + CCR input recovery, pure-Rust Markdown memory compression, English concise skills, reusable sandboxed script blocks, and live savings telemetry with zero Go proxy, zero Python, zero Node/JS hooks, zero `/commands`, zero non-English/Chinese modes, zero regex, and zero `.unwrap()`/`.expect()` in production paths.

### Added
- **Declarative English Concise Modes & Auto-Clarity (`zenko-core`, `zenko-runtime`):**
  - Added `ConciseMode` (`off`, `lite` default, `full`, `ultra`), `CONCISE_MODE_REGISTRY`, and `render_concise_prompt_block` in `crates/zenko-core/src/registry.rs` with strict Verbatim Payload Protection (code, paths, commands, stack traces, errors untouched) and Auto-Clarity safety hatch (auto-relaxes to full sentences on security warnings, irreversible confirmations, and Plan Mode trade-offs).
  - Propagated active `<concise_mode>` cleanly into both the main orchestrator and all spawned subagents while keeping the Tier-1 KV-cache prefix invariant; extended `orchestrate_control` with live `concise_mode` switching persisted on the session branch.
- **Read-Less Structural Tool-Output Compressor + Native CCR Recovery (`crates/zenko-runtime/src/read_less.rs`, `artifacts.rs`, `tool_router.rs`):**
  - Added zero-regex deterministic structural compression for bulky `shell_exec`, `job_read`, `git_tool`, `web_fetch`, `script_block`, and `mcp__*` outputs (JSON array/schema sampling, Cargo/Pytest/Go/JS test pass collapsing while preserving failures verbatim, CSV header+sample+tail, and build/log progress deduplication), strictly exempting `read_file` and code editors so line numbers and hash anchors stay intact.
  - Persisted 100% verbatim raw bytes atomically (`0600`) via `artifacts::persist_raw_ccr_artifact` (`artifact:<session>/<call>.txt`) for exact byte recovery via `read_file` or `code_search`, and tracked live per-session Read-Less savings in `ContextBreakdown` and `context_inspect`.
- **Pure-Rust Markdown Document Compressor (`crates/zenko-memory/src/compress.rs`, `snapshot.rs`, `memory_cron.rs`):**
  - Built a zero-regex finite-state English Markdown compressor replacing Python `compress.py`: preserves YAML frontmatter, headings, fenced code blocks, Markdown tables, inline code spans, URLs, and file paths verbatim with a strict structural integrity validator and automatic `.history/` rollback snapshot.
  - Exposed via `memory_tool(action="compress_doc", doc=..., mode=..., dry_run=...)` with Plan Mode safety gating (`dry_run: true` allowed read-only).
- **Built-In English Concise Workflow Skills (`crates/zenko-memory/src/snapshot.rs`):**
  - Seeded `concise-review.md` (`path:L<line> [bug|risk|nit|q]: <problem>. <fix>.`), `concise-commit.md` (terse Conventional Commits without auto-staging), and `concise-explore.md` (exact `path:Lstart-Lend` reconnaissance) via `ensure_defaults()`.
- **Reusable Landlock-Sandboxed Script Blocks (`crates/zenko-tools/src/blocks.rs`, `lib.rs`, `policy.rs`, `guard.rs`):**
  - Added deferred `script_block` tool (`list`, `save`, `read`, `run`, `delete` under `hub:blocks/<slug>.sh`) executing inside jailed workspace `cwd` + Linux Landlock write sandbox with zero JS/QuickJS engine bloat and Plan Mode read-only enforcement.
- **WebUI Concise Controls & Read-Less Telemetry (`crates/zenko-webui`, `webui/src/components/chat/PromptComposer.tsx`):**
  - Added `PATCH /api/context/concise`, exposed `CONCISE_MODE_REGISTRY` in `/api/bootstrap`, and added theme-compliant (60/30/10) English Concise Mode selector, Read-Less toggle, and live Read-Less CCR token savings inside the Context Breakdown popover.

## [0.0.19] - 2026-11-25

Upgraded Zenko's tool system and execution runtime into **Minicode Tool Architecture v4**, closing the four highest-impact gaps identified against Claude Code, OpenAI Codex CLI, Oh My Pi, and Prime Agent — in 100% pure Rust with zero hardcoding, zero `if/else` ladders, zero ad-hoc regex, zero `.unwrap()`/`.expect()` in production paths, and zero `/commands`.

### Added
- **KV-Cache-Safe Frozen Tool Surface & `invoke_tool` Proxy (`zenko-core`, `zenko-tools`, `zenko-runtime`):**
  - Added `ContextConfig.freeze_tool_schemas` (default `true`) so top-level `body["tools"]` stays byte-identical across turns and activating deferred or MCP tools never invalidates provider KV prompt caches.
  - Added ultra-lean eager `invoke_tool` (`InvokeToolProxy` in `crates/zenko-tools/src/batch.rs`) for direct policy-checked invocation of any discovered deferred or MCP tool while preserving full Plan Mode, read-only subagent, `PreToolUse`/`PostToolUse` hook, parallel `Shared` wave routing, and `OrchestratorGuard` accounting.
  - Upgraded `tool_search` (`crates/zenko-tools/src/context_tools.rs`) to return compact inline parameter schemas alongside `invoke_tool` usage hints so the model can invoke deferred tools immediately without schema-array mutation.
- **OS-Native Linux Landlock Kernel Write Sandbox (`crates/zenko-tools/src/sandbox.rs`, `shell.rs`, `jobs.rs`):**
  - Added a zero-dependency, pure-Rust + `libc` Linux Landlock ABI v1–v3 write sandbox (`ShellSandboxPolicy`, configurable via `PolicyConfig.os_sandbox = true`) using async-signal-safe pre-allocated `CString` paths in `pre_exec`.
  - Confines writes of all `shell_exec`, persistent PTY, and `LocalJobSupervisor` child processes strictly to `workspace_dir`, `hub_dir`, `/tmp`/`$TMPDIR`, `$CARGO_HOME`, and standard device sinks (`/dev/null`, `/dev/tty`, slave PTY), with graceful degradation on kernels without Landlock.
- **Pure-Rust Persistent Unix PTY Sessions (`crates/zenko-tools/src/pty.rs`, `shell.rs`, `runtime/mod.rs`):**
  - Added `PtySessionManager` using POSIX `libc` PTY primitives (`posix_openpt`, `grantpt`, `unlockpt`, `ptsname_r`) and Tokio `AsyncFd::register` epoll-backed I/O — zero extra crates, zero busy-polling, non-echo sentinel framing, zero-regex ANSI escape stripping (`strip_ansi_escapes`), bounded session count, idle reaping, and clean shutdown cleanup.
  - Extended `shell_exec` with `session`, `pty_action` (`exec` | `send` | `close` | `list`), `input`, and `wait_ms` so `cd`, `export`, virtualenvs, and `isatty()` state persist seamlessly across turns.
- **Zero-Python Dataflow Variable-Piped `batch_tools` (`crates/zenko-tools/src/batch.rs`, `runtime/bridges.rs`):**
  - Added per-step `as` variable binding, `quiet: true` output suppression (keeping noisy intermediate results off the LLM context window), zero-regex `extract` projections (`raw`, `lines`, `first_line`, `paths`, `contains:<text>`, `head:<n>`, `tail:<n>`), and `${var}` / `${var.first_line}` / `${var.last_line}` / `${var.line[i]}` / `${var.count}` template interpolation in downstream step arguments.

### Changed
- **Trimmed Orthogonal Eager Tool Set (`fs_tools.rs`, `orchestrator_tools.rs`, `context_tools.rs`, `runtime/mod.rs`):**
  - Moved `list_dir`, `record_brainstorm`, `plan_update`, and `orchestrate_control` to `ToolExposure::Deferred` and gated `skill_view` dynamically on `ToolAvailabilityContext.has_skills`, shrinking the default eager tool surface to `<= 13` orthogonal tools.
- **Tightened Scoped Policy Guard on Direct & Nested Dispatch (`tool_router.rs`):**
  - Hardened `tool_router::dispatch_tool_call` to enter a tightened `ActiveSessionScopeGuard` whenever `effective_permission` is stricter than the active scope so `invoke_tool` and `batch_tools` can never bypass Plan Mode or stricter caller overrides.

## [0.0.18] - 2026-11-24

Upgraded Zenko's minicode tool system and runtime dispatch pipeline into **Minicode Tool Architecture v3**, synthesizing patterns from Claude Code, OpenAI Codex CLI, and Oh My Pi in 100% pure Rust with zero hardcoding, zero `if/else` ladders, zero ad-hoc regex, and zero `/commands`.

### Added
- **Session File-Freshness & Stale-Read Guard (`SessionFileTracker`, `FileStateBridge` across `zenko-core`, `zenko-tools`, `zenko-runtime`):**
  - Added bounded LRU `SessionFileTracker` (`crates/zenko-runtime/src/file_state.rs`) wired into `ToolContext`, recording single-pass streaming SHA-256 content fingerprints on `read_file` and synchronizing post-mutation fingerprints on `write_file`, `hash_edit`, `apply_patch`, and `lsp_tool(action="rename")`.
  - Enforced **Guarded Freedom** on `write_file` (blocks blind overwrites of existing unread files with an inline hash-anchored preview unless `overwrite: true` is passed) and strict external-drift detection across `write_file`, `apply_patch`, and `lsp_tool(action="rename")` so out-of-band disk edits are never silently clobbered.
- **Two-Phase Atomic Multi-File `apply_patch` & Codex Patch Grammar (`crates/zenko-tools/src/codex_patch.rs`, `fs_tools.rs`):**
  - Added a pure-Rust, zero-regex finite-state parser for OpenAI Codex's native `*** Begin Patch` / `*** Add File:` / `*** Update File:` / `*** Move to:` / `*** Delete File:` / `*** End Patch` multi-file patch grammar.
  - Extended `apply_patch` with structured multi-file `files[]` transactions (`create`, `update`, `move`, `delete`) alongside single-file mode, executing two-phase validation completely in memory before touching disk (zero partial writes on failure) and returning a combined multi-file unified diff.
- **Fine-Grained Hashline Operations in `hash_edit` (`HashEditOp` in `zenko-core`, `fs_tools.rs`):**
  - Added Oh My Pi–style declarative `op` support (`replace`, `insert_after`, `insert_before`, `delete`) per hunk with deterministic conflict checking and bottom-up atomic application, allowing hash-anchored insertions without duplicating existing anchor lines.
- **IDE-Grade LSP Semantic Workspace Rename (`LspAction::Rename` in `zenko-core`, `lsp.rs`, `policy.rs`, `guard.rs`):**
  - Added `lsp_tool(action="rename")` with `textDocument/prepareRename` + `textDocument/rename`, workspace-jailed `WorkspaceEdit` (`changes` + `documentChanges` `TextDocumentEdit`/`CreateFile`/`RenameFile`/`DeleteFile`), deterministic UTF-16 → UTF-8 byte-offset mapping, `dry_run: true` unified diff previews, Plan Mode / read-only subagent / Strict risk gating (`is_lsp_tool_args_mutating`), and pre-mutation Shadow-Git checkpoint support.
- **Modular `ToolRouter` Dispatch Pipeline (`crates/zenko-runtime/src/tool_router.rs`):**
  - Extracted Zenko's tool dispatch loop out of `turn.rs` into a dedicated, stage-based `ToolRouter` pipeline (`Resolve & Availability -> Coerce -> Hooks & Policy/HITL -> Execute -> Post-Execution Enrichers`) shared across top-level turns and `batch_tools`, with multi-file edited-path extraction for warm LSP Diagnostics-on-Edit.
- **Structured HTML-to-Markdown `web_fetch` + Bounded 15-Min Cache & Jailed `shell_exec` `cwd` (`crates/zenko-tools/src/html_md.rs`, `web.rs`, `shell.rs`):**
  - Added a pure-Rust zero-regex finite-state HTML-to-Markdown converter (preserving headings, fenced/inline code, resolved links, lists, blockquotes, tables, and decoded named/numeric HTML entities while never mangling plain text/JSON/source code), a bounded 64-entry / 15-minute LRU+TTL cache (`format: "markdown" | "text" | "raw"`, `bypass_cache`), and workspace/hub-jailed `cwd` support on `shell_exec`.

### Changed
- **Centralized Tool v3 Constants & Plan Mode Scoping (`constants.rs`, `types.rs`, `policy.rs`, `guard.rs`, `runtime/mod.rs`):**
  - Centralized all v3 limits, caches, and enum registries in `crates/zenko-core/src/constants.rs`, moved `TOOL_LSP` into `PLAN_MODE_SCOPED_TOOLS` with per-argument mutation gating, and strengthened `SessionToolScope` so read-only subagent roles block mutating scoped tools automatically.

## [0.0.17] - 2026-11-24

Hardened Zenko's Minicode Tool System & Runtime Dispatch after a full forensic audit: fixed 8 subtle tool/runtime bugs, centralized every remaining tool literal and magic number into `zenko-core/src/constants.rs`, and refactored all remaining `if/else if` and disguised `match ()` ladders into declarative tables and pure `match` dispatch.

### Fixed
- **UTF-8 & Raw Byte String Fidelity in Structural Outline (`outline.rs`):** Fixed UTF-8 mojibake in `scan_brace_line` by buffering raw UTF-8 bytes cleanly instead of casting bytes to Latin-1 chars, and added full `r#*"` / `br#*"` / `cr#*"` Rust raw-string detection so quotes/braces inside raw byte strings never desync brace depth.
- **Byte-Budget vs. Past-EOF Attribution in Multi-Range `read_file` (`fs_tools.rs`):** Tracked `hit_byte_budget` separately so omitted slices after hitting the read byte cap report budget exhaustion instead of falsely claiming `past EOF`.
- **Safe Integer Coercion Bounds (`coerce.rs`):** Guarded float-to-`i64` coercion to the exact lossless IEEE-754 integer range (`±COERCE_SAFE_INT_MAX_F64`) so oversized numeric strings like `"1e30"` never silently saturate to `i64::MAX`.
- **Policy-First Deferred Tool Activation (`turn.rs`):** Moved auto-activation of deferred tools behind `PreToolUse` hooks and `evaluate_policy` so denied calls in Plan Mode never leak into `activated_deferred`.
- **Mixed Edit + Verify Tracking & Inner Batch Coercion (`guard.rs`, `runtime/mod.rs`):** Added per-step mutation/verification accounting for `batch_tools` in `OrchestratorGuard::record_tool_outcome`, and recursively coerced inner `batch_tools` arguments upfront so lazy pre-mutation Shadow-Git checkpoints inspect normalized inner payloads.
- **Scoped `context_inspect` Counts & MCP Shadow Protection (`lib.rs`, `mcp_client.rs`, `runtime/mod.rs`):** Scoped `inspect_session_context` tool counts and deferred catalogs via `effective_session_scope`, and added Hermes-style `ToolRegistry::register_if_absent` shadow protection for external MCP proxy tools.

### Changed
- **Zero Hardcoding & Declarative Tables (`constants.rs`, `outline.rs`, `policy.rs`, `jail.rs`, `glob.rs`, `search.rs`, `lib.rs`, `coerce.rs`, `shell.rs`, `web.rs`, `jobs.rs`, `memory_cron.rs`, `lsp.rs`, `web_search.rs`, `agents.rs`):**
  - Centralized all remaining tool name literals (`TOOL_*`, `SUBAGENT_ROLE_CUSTOM`) and magic constants (`FS_MAX_*`, `JAIL_MAX_SYMLINK_HOPS`, `LSP_LOCATION_SNIPPET_MAX_BYTES`, `TOOL_BM25_*`, `TOOL_FUZZY_*`, `OUTLINE_MAX_*`, `CODE_SEARCH_*`, `BATCH_TOOLS_MIN_STEP_CHARS`) in `zenko-core/src/constants.rs`.
  - Replaced all `match () { _ if ... }` prefix ladders in `outline.rs`, all 4 repetitive shell wrapper loops in `policy.rs` (`SHELL_WRAPPER_SPECS`), duplicated path display logic (`jail::format_display_rel_path`), and all remaining `if/else if` chains across `zenko-tools` and `zenko-runtime/src/policy.rs` with declarative tables and `match` dispatch.

## [0.0.16] - 2026-11-24

Upgraded Zenko's minicode tool system and runtime execution architecture into **Minicode Tool Architecture v2**, synthesizing patterns from Hermes Agent, Oh My OpenCode, and Prime Agent in 100% pure Rust with zero hardcoding, zero `if/else` ladders, zero ad-hoc regex, and zero `/commands`.

### Added
- **Declarative ToolSets & Dynamic Availability (`ToolSet`, `TOOLSET_REGISTRY`, `ToolAvailabilityContext` across `zenko-core`, `zenko-tools`, `zenko-runtime`):**
  - Added 10 declarative `ToolSet` domains (`core_fs`, `code_intel`, `execution`, `git`, `web`, `memory`, `orchestration`, `subagents`, `automation`, `mcp`) and per-tool `toolset()` / `is_available(&ToolAvailabilityContext)` trait predicates across all built-in and MCP tools.
  - Upgraded `tool_search` (`context_tools.rs`, `ContextBridge`) to support BM25 `query`, whole-domain `toolset` activation (including `all`), exact `names` batch activation, and `action="list_toolsets"`, strictly filtered by active role, Plan Mode, `tool_subset`, and environment availability.
- **Pure-Rust Self-Healing Dispatch Membrane (`crates/zenko-tools/src/coerce.rs`, `turn.rs`):**
  - Added deterministic finite-state JSON repair for malformed/fenced/truncated `{"_raw": ...}` SSE payloads, recursive schema-guided argument coercion (stringified ints/floats/booleans/JSON arrays, `camelCase` → schema `snake_case` key normalization, case-insensitive `enum` snapping), Damerau-Levenshtein + token fuzzy suggestions on unknown tools, and compact schema-hint error enrichment on parameter validation failures.
- **Zero-Dependency Structural Code Outline Engine (`crates/zenko-tools/src/outline.rs`, `read_file`):**
  - Added deterministic byte/token/brace/indentation structural outline extraction across Rust, TypeScript/JavaScript, Python, Go, C/C++/Java/C#/Kotlin/Swift, Markdown, and TOML — ignoring comments, strings, raw strings, and code fences, returning hash-anchored symbol spans via `read_file(mode="outline")`.
- **Wave-Aware Composable Batch Tool (`crates/zenko-tools/src/batch.rs`, `ToolBatchBridge`, `RuntimeBatchBridge`):**
  - Added eager `batch_tools` allowing up to 12 heterogeneous tool invocations per turn in wave-parallel mode (`stop_on_error: false`) or sequential short-circuit pipeline mode (`stop_on_error: true`), routing every inner call through full role scope, Plan Mode, `ExecPolicy`, argument coercion, hooks, LSP diagnostics-on-edit, and Zenko's 3-state parallel wave scheduler (with strict anti-recursion protection).

### Changed
- **Next-Gen Minicode File & Search Tools (`fs_tools.rs`, `search.rs`):**
  - Upgraded `hash_edit` to support atomic multi-hunk bottom-up `edits[]` with overlap rejection and **inline fresh hash-anchored recovery windows** on hash mismatch (eliminating wasted `read_file` retry turns).
  - Upgraded `apply_patch` with strict multi-occurrence ambiguity protection (reporting exact line numbers + hash previews instead of silently editing match #1), `replace_all`, `expected_occurrences`, and transactional multi-edit `edits[]`.
  - Upgraded `read_file` with multi-slice `ranges[]` streaming and `mode="outline"`.
  - Upgraded `code_search` with zero-regex `file_glob` (powered by `CompiledGlob`), `fixed_strings`, `output_mode` (`matches` / `files_only` / `count`), `context_lines`, optional `with_hashes`, and `hub:` path display parity.
- **Role-Scoped `<deferred_tools>` Catalog, Worker Hygiene & LSP Diagnostics Fix (`lib.rs`, `registry.rs`, `runtime/mod.rs`, `turn.rs`, `policy.rs`, `snapshot.rs`):**
  - Filtered Tier-2 `<deferred_tools>` catalogs strictly by active `SessionToolScope` (grouping by `ToolSet` and hiding denied or unavailable tools such as unconfigured MCP servers or root-only automation tools from subagents and Plan Mode).
  - Tightened `coder`, `verifier`, and `custom` worker `denied_tools` to exclude root-only `orchestrate_control`, `goal_loop`, and `skill_manage`, and enabled `batch_tools` across read-only specialist roles (`explorer`, `architect`, `critic`, `researcher`).
  - Fixed `extract_edited_rel_paths` for `apply_patch` so warm LSP Diagnostics-on-Edit fires on `apply_patch` edits as well as `hash_edit` and `write_file`.

## [0.0.15] - 2026-11-24

Rebuilt Zenko's core Orchestrator & Brainstorming engine into **Orchestrator v2 ("LLM-Sovereign Membrane")**, synthesizing ideas from Hermes Agent, Oh My OpenCode, and Prime Agent to hand full control and freedom to the LLM with zero hardcoded keyword dictionaries, zero `if/else` ladders, zero regex, and zero `/commands`.

### Added
- **Sovereign Live Control Tool (`orchestrate_control` across `zenko-core`, `zenko-tools`, `zenko-runtime`):**
  - Added eager tool `orchestrate_control` allowing Zenko to self-declare/transition turn posture (`direct`, `research`, `brainstorm`, `plan`, `implement`, `verify`, `review`), dynamically shift its own cognitive gear (`fast`, `lead`, `plan`, `advisor` configured model slots + `low`/`medium`/`high` reasoning effort) mid-turn while respecting explicit user model overrides, and trigger fresh 5-way parallel workspace/git/memory/DAG recon on demand.
- **Iterative Metis/Momus Brainstorming (`record_brainstorm` v2, `BrainstormSpec`, `ChatStream.tsx`):**
  - Upgraded `BrainstormSpec` with multi-round lifecycle `stage` (`exploring` → `refined` → `committed`), `parent_spec_id`, `assumptions`, `blind_spots`, `decision_criteria`, and adversarial `critique`, rendered cleanly inside the WebUI `BrainstormCard` under the active 60/30/10 theme.
  - Preserved 100% LLM selection authority (never overrides `selected_option_id` or forces choices on `exploring` drafts; returns only non-blocking structural reflections).
- **Category-Aware & Dynamic Specialist Subagents (`SUBAGENT_ROLE_REGISTRY`, `spawn_agent` v2, `agents.rs`):**
  - Added declarative read-only `critic` (adversarial Metis + Momus plan/diff reviewer on `Advisor` tier) and `researcher` (web/docs/memory/session investigator on `Fast` tier) specialist roles.
  - Added dynamic `custom` specialist composition (`custom_directive`, `cognitive_tier`, `read_only`, `tool_subset`) strictly bounded by the parent's monotonic `PermissionMode` ceiling and resource/cost limits.

### Changed
- **Language-Agnostic Structural Profiler & Neutral Situational Membrane (`triage.rs`, `orchestrator/mod.rs`, `snapshot.rs`):**
  - Replaced ~180 hardcoded English keyword/phrase rules in `triage.rs` with objective, language-neutral structural profiling (`PermissionMode::Plan`, `is_first_turn`, mentioned paths, prior errors) so prompts in any phrasing or language are never misclassified or locked out.
  - Replaced 7 hardcoded step-by-step protocol templates in `orchestrator/mod.rs` with a neutral Tier-3 `<situational_awareness>` snapshot and concise Tier-1 capability posture in `snapshot.rs`.
- **Zero Keyword-Guessed Handcuffs (`guard.rs`):**
  - Removed keyword-guessed pre-tool `IntentGate`/`PhaseGate` mutation blocks and hardcoded exploration-streak soft-limit nags; kept explicit `PermissionMode::Plan`, `ExecPolicy`, spend/iteration caps, and objective infinite-loop / doom-loop circuit breaking intact.
  - Broadened post-edit verification evidence to recognize any passing shell check, `lsp_tool` diagnostics, or `verifier`/`critic` subagent completion, and softened completion checks into a single non-blocking advisory note.

## [0.0.14] - 2026-11-24

Aligned chat message edges and the Chat Input Box to the exact same column width by hanging the Agent avatar outside the left edge and the User avatar outside the right edge on desktop viewports.

### Changed
- **Hanging Avatars & Unified Chat/Composer Column Width (`ChatStream.tsx`, `PromptComposer.tsx`, `App.tsx`, `StudioPreviews.tsx`):**
  - Positioned the Zenko Agent avatar cleanly outside the left edge (`sm:right-full sm:mr-3`) and the User avatar cleanly outside the right edge (`sm:left-full sm:ml-3`) on desktop screens while preserving inline layout on narrow mobile screens and expanding `.zenko-turn-item` horizontal paint gutters (`sm:-mx-12 sm:px-12`) so `content-visibility: auto` never clips hanging avatars.
  - Shared `CHAT_WIDTH_CLASS` and matching horizontal gutters (`px-5 sm:px-14 md:px-16`) between `ChatStream` and `PromptComposer` so assistant prose, tables, user bubbles, and the Chat Input Box stay pixel-aligned across every `content_width` preset (`narrow`, `balanced`, `wide`, `full`).

## [0.0.13] - 2026-11-24

Added colored markdown headings in chat output, made Skiper106 Smooth Caret the default across chat & search inputs, integrated Skiper UI (`skiper106`, `skiper101`, `skiper98`, `skiper96`, `skiper89`, `skiper94`, `skiper87`, `skiper43`, `skiper40`, `skiper26`, `skiper4`) and VengeanceUI (`line-hover-link`, `liquid-button`, `animated-button`) theme options, and installed Libraries.dev `border-beam` with active agent-task animations for the Chat Input Box.

### Added
- **Colored Markdown Headings in Chat Output (`components.chat_page.heading_style`, `index.css`, `StudioPreviews.tsx`):**
  - Colored all assistant markdown headings (`H1–H5`) with your active global theme accent by default, with 5 customizable styles under **Chat Page → Responses & Elements → Streaming Response**: `accent` (Default), `accent_bar`, `accent_underline`, `soft_tint`, and `neutral`.
- **Skiper106 Smooth Caret Default (`skiperui/smooth-caret.tsx`, `surface.input_caret_style`):**
  - Added `SmoothCaretInput` (Canvas 2D spring caret) and `SmoothCaretTextarea` (multiline wrapped mirror spring caret) as the **default** (`skiper106_smooth`) across the Chat Input Box and all Search inputs (Appearance Studio, Model Picker, Memory Search, Flight Recorder Logs, and Command Palette), with theme toggle options (`skiper106_smooth`, `native_accent`, `native_default`).
- **Libraries.dev `border-beam` & Active Agent Task Animations (`border-beam@1.4.1`, `ui/ComposerBeam.tsx`, `PromptComposer.tsx`):**
  - Added dedicated **Chat Input Box → Active Task Animation** page in Appearance Studio featuring `BorderBeam` (`md`, `sm`, `line`, `pulse-outside`, `pulse-inner`) plus 60/30/10 Accent Task Animations (`accent_orbit`, `accent_shimmer_edge`, `accent_breathe_halo`), trigger modes (`while_working` default, `always`, `on_focus`, `off`), color palettes (`theme_accent`, `colorful`, `mono`, `ocean`, `sunset`, `forest`, `candy`, `ice`, `gold`), and glow intensity slider (`0.2–1.0`).
- **Skiper UI Theme Options (`skiper101`, `skiper98`, `skiper96`, `skiper89`, `skiper94`, `skiper87`, `skiper43`, `skiper40`, `skiper26`, `skiper4`):**
  - **Tooltips (`Tooltip.tsx`):** Added `skiper101_arrow` (outlined directional arrow tooltip) and `skiper43_vercel` (precision clip-path inverted Vercel tooltip).
  - **Right Dock (`skiperui/vertical-tooltip-menu.tsx`, `FloatingDock.tsx`):** Added `skiper98_vtooltip` vertical tooltip menu with clip-path sliding labels.
  - **Scroll Fade & Progress (`skiperui/scroll-effects.tsx`, `CompactScrollArea.tsx`, `message-scroller.tsx`):** Added `surface.scroll_indicator` supporting `skiper87_fade` (boundary edge fades), `skiper89_bar` (top progress bar 001 + percentage pill), `skiper94_ring` (floating circular SVG ring 002), and `skiper87_and_89`.
  - **Animated Links (`index.css`, `ChatStream.tsx`, `rareui/streaming-response.tsx`):** Added pure-CSS Skiper40 links (`skiper40_bracket`, `skiper40_arrow_shift`, `skiper40_highlight_fill`) and exposed all 11 VengeanceUI `LineHoverLink` variants (including `strike`, `pulse`, `bounce`).
  - **Theme Toggle Transitions & Icons (`motion/theme-toggle.tsx`, `skiperui/theme-toggle-icons.tsx`):** Added Skiper26 View Transition variants (`skiper26_bottom_up`, `skiper26_top_down`, `skiper26_diagonal`) and 5 Skiper4 animated SVG toggle icons (`skiper4_eclipse`, `skiper4_rays`, `skiper4_horizon`, `skiper4_classic_fill`, `skiper4_minimal_dot`).
- **VengeanceUI Liquid & Animated Buttons (`vengeanceui/liquid-button.tsx`, `vengeanceui/animated-button.tsx`, `index.css`):**
  - Added `vengeance_liquid` and `vengeance_animated` to global `buttons.style` so primary buttons across the entire WebUI inherit glossy liquid wave or moving diagonal shine physics.

## [0.0.12] - 2026-11-24

Split Theme Studio's bundled `Borders, Errors & States` section into 5 separate independently customizable components and restored active theme accent-color highlighting on important bold words across all chat output renderers.

### Added
- **Separate Theme Studio Components (`studio_schema.rs`, `ui.rs`, `ChatElements.tsx`, `ChatStream.tsx`, `StudioPreviews.tsx`):**
  - Split `Chat Page → Responses & Elements → Borders, Errors & States` into 5 dedicated sub-component pages, each with its own focused live preview and independent controls:
    1. **Element Borders** (`surface.element_chrome`: `borderless`, `minimal`, `bordered`)
    2. **Error State** (`components.chat_page.error_state_style`: `aui_error_card`, `easeui_alert`, `beui_alert`, `compact_bar`, `minimal_text`)
    3. **Stopped Run** (`components.chat_page.stopped_run_style`: `aui_stopped_run`, `compact_banner`, `accent_rail`, `minimal_notice`)
    4. **File Tree** (`components.chat_page.file_tree_style`: `aui_file_tree`, `compact_list`, `minimal_flat`, `bordered_panel`)
    5. **Web Search** (`components.chat_page.web_search_style`: `aui_web_search`, `rareui_web_search`, `compact_cards`, `minimal_links`)
- **Customizable Important-Word Highlight (`components.chat_page.emphasis_style`, `index.css`, `StudioPreviews.tsx`):**
  - Added `Important Words Highlight` control under `Chat Page → Responses & Elements → Streaming Response` with 4 theme-aware styles: **Theme Accent** (`accent`, default), **Soft Accent Pill** (`accent_glow`), **Marker Pen Stroke** (`marker_stroke`), and **Neutral Bold** (`neutral_bold`).

### Fixed
- **Missing Accent Color on Important Words in Chat Output (`index.css`, `agents/streaming-response.tsx`, `rareui/web-search.tsx`, `assistant-ui/elements/streaming-text.tsx`, `lib/elements.ts`):**
  - Restored active theme `var(--accent)` coloring on `<strong>` / `<b>` markdown emphasis across `.zenko-prose`, `BeUI StreamingResponse`, `EaseUI StreamingResponse`, `RareUI StreamingResponse`, `RareUI WebSearch`, and `Word-Stream Accent` (`StreamingText` now deterministically parses `**bold**` segments alongside inline `` `code` ``).
  - Removed conflicting `[&_code]:bg-muted` and `[&_a]:underline` overrides from `BeUI StreamingResponse` so `.zenko-prose` accent inline code pills and animated underline links render cleanly without override clashes.

## [0.0.11] - 2026-11-24

Cleaned up the Theme page cards by removing redundant per-card dark/light switches and fixed end-to-end theme & live WebUI integration gaps across SkecherUI, KokonutUI, Skiper96, AIMRAN, EaseUI, RareUI, Motion-Brew, and Assistant-UI Elements.

### Fixed
- **Color Themes Page (`ui/ThemeSelector.tsx`):**
  - Removed the redundant per-card Dark/Light moon/sun toggle pills under every theme preset card so only the single global mode toggle governs Dark/Light mode.
- **SkecherUI Gooey Tooltip Portal Rendering (`skecherui/gooey-tooltip.tsx`, `ui/Tooltip.tsx`):**
  - Portal-rendered `SkecherGooeyTooltip` onto `document.body` at fixed viewport coordinates (`z-[9999]`) so liquid metaball tooltips never clip inside `overflow-hidden` sidebars, floating docks, scroll containers, or Studio preview panels, and added a distinct droplet stem preview in `ZenkoTooltipBadge`.
- **Live Chat Tool Calls, Citations & AIMRAN Copy Command (`chat/ChatElements.tsx`, `chat/ChatStream.tsx`, `assistant-ui/elements/tool-call.tsx`, `aimran/copy-command.tsx`, `StudioPreviews.tsx`):**
  - Wired `diff_style` (`kokonut_diff`, `aui_code_diff`, `aui_reviewable_diff`), `shell_style` (`aimran_copy_cmd`, `aui_terminal_block`, `aui_code_runner`), `web_search_style` (`rareui_web_search`, `aui_web_search`), `FileTree`, and `ToolError` directly into expanded `Collapsible+` / `Collapsible` tool rows so user selections apply live in default chat.
  - Added full multi-line `copyValue` support to `CopyCommand` and a clean CLI command preview in Studio `code_blocks`, and respected `citations_style` (`kokonut_citations`, `minimal_pills`) under `beui_inline` message actions.
- **Authentic Skiper96 Expandable Tabs Everywhere (`motion/tabs.tsx`, `SetupView.tsx`, `GatewaysView.tsx`, `FloatingActivityMonitor.tsx`, `MemoryView.tsx`):**
  - Upgraded `<Tabs variant="skiper96">` with spring-expanding icon + label transitions (`AnimatePresence` collapse/expand) and added semantic icons across Setup, Gateways, Memory, and Floating Activity Monitor tabs.
- **KokonutUI Context Meter & Dashboard Live Integration (`kokonutui/ai-context-meter.tsx`, `PromptComposer.tsx`, `DashboardView.tsx`, `AppearanceStudio.tsx`):**
  - Wired live `/api/sessions/:id/context` breakdown fetching on `KokonutContextMeter` open and ensured all context meters remain visible across compact viewports.
  - Wired `tableStyle={ui.surface.table_style}` (including `easeui_table`) into all 3 Dashboard tables, rendered `RecapCard`, `UsageRing`, `MixChart`, and `RareFaq` live inside `DashboardMiniPreview`, and auto-enabled Recap/Quota visibility when picking Motion-Brew or AIMRAN styles in Appearance Studio.
- **Strict 60/30/10 Theme Parity (`motion-brew/{prompt-input,sidebar-nav}.tsx`, `rareui/web-search.tsx`, `assistant-ui/elements/{file-tree,reviewable-diff}.tsx`, `App.tsx`):**
  - Replaced all remaining hardcoded `zinc-*`, `#242423`, `bg-white`, `text-black`, and `emerald`/`red` classes with Zenko CSS variables and aligned top/bottom-centered toast stacks cleanly.

## [0.0.10] - 2026-11-24

Expanded Theme Studio customization with configurable Toast styles & 6-position placement (defaulting to Top Center), assistant model badge, composer model trigger pill, and user message bubble chrome controls, plus AIMRAN Library microinteractions, KokonutUI AI components, SkecherUI Gooey Tooltips, VengeanceUI Line Hover Links, EaseUI Message Bubbles, Responsive Glass Sidebar, and Skiper96 tabs across every tabbed panel.

### Added
- **Toast Customization & Placement (`surface.toast_style`, `surface.toast_position`, `App.tsx`, `easeui/toast.tsx`, `StudioPreviews.tsx`):**
  - Added dedicated **Toasts & Notifications** page in Appearance Studio with 5 toast styles (`default`, `easeui_toast`, `minimal_pill`, `accent_bar`, `glass_toast`), 6 viewport placements (`top_center` default, `top_right`, `top_left`, `bottom_center`, `bottom_right`, `bottom_left`), visual anchor preview, and interactive Test Info / Success / Error triggers.
- **Chat Header Model Badge, Composer Model Trigger & User Bubble Customization (`ChatStream.tsx`, `ModelPicker.tsx`, `easeui/message-bubble.tsx`):**
  - Added `components.chat_page.model_badge_style` (`bordered_chip`, `border_only`, `soft_fill`, `accent_tint`, `minimal_text`, `hidden`) for customizing the model pill beside the Zenko assistant header.
  - Added `components.composer.model_trigger_chrome` (`bordered_filled`, `border_only`, `background_only`, `accent_tint`, `minimal_bare`) for customizing the composer provider/model trigger pill.
  - Expanded `components.chat_page.user_bubble` with **EaseUI Message Bubble** (`easeui_bubble`), **Solid Accent**, **Background Only**, and **Minimal Borderless** options.
- **AIMRAN Library Microinteractions (`webui/src/components/aimran/{copy-command,stretchtext,marker-highlight}.tsx`):**
  - Added `CopyCommand` (selection highlight sweep + self-drawing check icon, wired into `shell_style` and `code_block_style` as `aimran_copy_cmd`), `Stretchtext` (inline expanding text with no popups, wired into `thinking_style` and `dashboard.recap_style`), and `MarkerHighlight` (organic hand-drawn highlighter strokes, wired into `dashboard.recap_style`).
- **KokonutUI AI Component Suite (`webui/src/components/kokonutui/ai-{diff-review,citations,context-meter,tool-calls,tool-approval,loading}.tsx`):**
  - Added `kokonut_diff` (split/unified diff review with line numbers), `kokonut_citations` (`components.chat_page.citations_style`), `kokonut_meter` (live token breakdown context meter), `kokonut_tool_calls` (animated collapsible tool steps), `kokonut_approval` (permission card with Hold-to-Allow safeguard for dangerous tools), and `kokonut_loading` (wave spinner status indicator).
- **SkecherUI Gooey Tooltip, VengeanceUI Line Hover Link & Responsive Glass Sidebar (`skecherui/gooey-tooltip.tsx`, `vengeanceui/line-hover-link.tsx`, `ui/responsive-sidebar.tsx`):**
  - Added `surface.tooltip_style = "skecher_gooey"` spring-animated tooltip with subtle trailing arrow.
  - Added `surface.link_hover_style` across 9 animated link hover variants (`zenko_underline`, `slide`, `double`, `grow`, `fade`, `swap`, `sweep`, `arc`, `scribble`) in markdown prose and RareUI streaming responses.
  - Added `left_menubar.frame_style = "responsive_sidebar"` frosted glass collapsible sidebar with full keyboard navigation (`Enter`, `Space`, `Tab`, `Escape`) and slim theme scrollbar.
- **Skiper96 Tabs Everywhere (`SetupView.tsx`, `GatewaysView.tsx`, `FloatingActivityMonitor.tsx`):**
  - Extended `<Tabs variant={tabsVariant}>` (including `skiper96`) to Setup, Gateways, and the Floating Activity Monitor so tabbed views inherit the active global tab style everywhere.

## [0.0.9] - 2026-11-23

Fixed Motion-Brew, VengeanceUI, SmoothUI, RareUI, EaseUI, and Skiper96 Theme Studio customization gaps so every component obeys Zenko's global 60/30/10 theme, slim theme scrollbar, corner radius, surface styles, and slot controls.

### Fixed
- **Motion-Brew Left Menubar (`motion-brew/sidebar-nav.tsx`, `chat/Sidebar.tsx`):**
  - Removed the `ZA / Zenko Agent / Local Autonomous` account profile block from the sidebar footer.
  - Replaced the raw browser vertical scrollbar with Zenko's slim theme-colored `CompactScrollArea`.
  - Wired `left_menubar.new_session_style`, `left_menubar.session_item_style` (`soft_fill`, `left_accent_bar`, `bordered_card`, `minimal_text`), hover session deletion, and clean collapsible Settings / Clear Session actions.
- **Motion-Brew Prompt Input & SmoothUI Context Meter (`motion-brew/prompt-input.tsx`, `chat/PromptComposer.tsx`):**
  - Wired `composer.send_button_shape` and `composer.send_button_icon` directly into `motion_brew_prompt`, replaced dark-invisible border glows with theme-accent color-mix shimmer, and enforced `var(--radius-lg)`.
  - Fixed SmoothUI `AIContextMeter` hover breakdown so it works immediately with fallback breakdown stats, and applied `context_meter_chrome` uniformly across all context meter styles including `compact_text`.
- **VengeanceUI Glass Dock (`vengeanceui/glass-dock.tsx`, `beui/FloatingDock.tsx`):**
  - Wired all 4 `right_menubar.active_indicator` modes (`vermilion_pill`, `solid_accent`, `side_bar`, `dot_indicator`) and Zenko `Tooltip` customization (`tooltip_style`, `tooltip_shape`, `tooltip_motion`, `show_hover_hints`) across dock items and trailing controls.
- **RareUI Model Picker & Theme-Adapted RareUI / EaseUI / Skiper96 Components (`rareui/`, `easeui/`, `skiperui/`, `chat/ModelPicker.tsx`, `StudioPreviews.tsx`):**
  - Wired `composer.action_pills` (`pillClass`) and multi-provider switching into `rareui_picker`, replaced hardcoded light/dark zinc/black/white classes and raw scrollbars across RareUI (`model-picker`, `faq`, `streaming-response`, `web-search`, `code-block`, `ai-status`), EaseUI (`command-palette`, `table`, `alert`, `toast`, `code-block`, `tool-approval`, `tool-chip`, `pixel-loader`), and Skiper96 tabs with Zenko CSS variables, `.zenko-thin-scroll`, `.zenko-prose-link`, and `var(--radius)`.
  - Fixed Appearance Studio live previews (`OverlaysPreview`, `tabs_accordions`, `agent_activity`, `model_picker`) so every option visually updates its preview.
- **Motion-Brew Dashboard Widgets (`index.css`, `motion-brew/{activity-grid,mix-chart,quota-gauge,usage-ring}.tsx`, `DashboardView.tsx`):**
  - Wired `.zenko-mb-card` into all 9 `[data-surface="..."]` card styles and global `var(--radius)`.
  - Wired `dashboard.heatmap_shape` and full `heatmap_range` (`year`/`half_year`/`quarter`) into `ActivityGrid`, replaced invisible dark-mode strokes and rainbow hues in `QuotaGauge` and `UsageRing` with theme-aware `var(--border)` / `var(--accent)`, and replaced SaaS quota labels with Zenko runtime telemetry copy.

## [0.0.8] - 2026-11-23

Fixed stale embedded WebUI builds by tracking `webui/dist` in Cargo build scripts and rebuilding fresh dev & release binaries.

### Fixed
- **Automatic `rust-embed` WebUI Rebuild Tracking (`crates/zenko-webui/build.rs`):** Added a stack-based Cargo `build.rs` emitting `cargo:rerun-if-changed` across `webui/dist` so `cargo build` and `cargo build --release` always re-embed updated frontend assets even when no Rust files change.

## [0.0.7] - 2026-11-23

Expanded WebUI Theme Studio component library across SmoothUI, Skiper96, VengeanceUI, EaseUI, Motion-Brew, and RareUI, plus Left Menubar and Context Meter refinements.

### Added
- **SmoothUI Context Meter & Context Meter Chrome Customization (`webui/src/components/smoothui/ai-context-meter.tsx`, `PromptComposer.tsx`):**
  - Added SmoothUI `AIContextMeter` (`smoothui_meter`) with hover/click token breakdown popover and Motion-Brew compact `UsageRing` (`motion_brew_ring`) as selectable Context Meter styles.
  - Added `components.composer.context_meter_chrome` customization supporting Border + Fill (`bordered_filled`), Border Only (`border_only`), Background Only (`background_only`), and Both Hidden (`minimal_bare`) across all context meter styles.
- **Skiper96 Expandable Tabs & VengeanceUI Glass Dock (`skiperui/expandable-tabs.tsx`, `vengeanceui/glass-dock.tsx`, `tabs.tsx`, `FloatingDock.tsx`):**
  - Added `surface.tabs_variant = "skiper96"` expandable spring-pill tabs navigation across tabbed views and Appearance Studio.
  - Added `components.right_menubar.dock_style = "vengeance_glass_dock"` frosted glass dock with directional spring-gliding tooltips inheriting Zenko's 60/30/10 theme tokens.
- **9 EaseUI Theme Studio Options (`webui/src/components/easeui/`):**
  - Integrated selectable EaseUI `Alert` (`easeui_alert`), `CommandPalette` (`easeui_palette`), sortable & drag-resizable `Table` (`easeui_table`), swipe-to-dismiss `Toast` (`easeui_toast`), `ToolApproval` (`easeui_approval`), `ToolChip` (`easeui_tool_chip`), `StreamingResponse` (`easeui_stream`), `PixelLoader` (`easeui_pixel_loader`), and `CodeBlock` (`easeui_code`) across Chat, Dashboard, App overlays, and Studio live previews.
- **Motion-Brew Dashboard, Sidebar & Chat Input Kit (`motion-brew/recap-card`, `webui/src/components/motion-brew/`):**
  - Integrated `RecapCard` (`@source "../node_modules/motion-brew/dist"`), `ActivityGrid`, `MixChart`, `QuotaGauge`, and `UsageRing` into `DashboardView.tsx` via `dashboard.widget_kit` (`echarts` | `motion_brew` | `hybrid`) and module toggles (`show_recap_card`, `show_quota_gauges`).
  - Integrated Motion-Brew `SidebarNav` (`left_menubar.frame_style = "motion_brew_nav"`) into `Sidebar.tsx` and GSAP-animated `PromptInput` (`composer.shell_variant = "motion_brew_prompt"`) into `PromptComposer.tsx`.
- **6 RareUI Component Options (`webui/src/components/rareui/`):**
  - Integrated RareUI `Faq` (`surface.accordion_style = "rareui_faq"` + `dashboard.show_faq`), Prism-highlighted `CodeBlock` (`rareui_code`), `WebSearch` (`rareui_web_search`), `AiStatus` (`rareui_ai_status`), `StreamingResponse` (`rareui_stream`), and `ModelPicker` (`rareui_picker`).
- **Declarative Schema & Bundling (`crates/zenko-core/src/{ui.rs, studio_schema.rs}`, `webui/vite.config.ts`):**
  - Extended Rust `UiCustomization` persistence defaults and Appearance Studio control descriptors for all new options, added Vite `manualChunks` (`vendor-gsap`, `vendor-prism`, `vendor-motion-brew`), and extended global icon family shims in `themed-lucide.tsx`.

### Changed & Fixed
- **Left Menubar Icon Cleanup (`Sidebar.tsx`, `icon-packs.ts`):**
  - Replaced the New Session CTA icon with a clean compose (`edit`) icon and fixed the broken `itshover.plus` SVG path (previously rendering an alarm-clock icon) to a crisp `+` glyph.
  - Removed speech-bubble message icons from session rows in the left sidebar for a cleaner session list.

## [0.0.6] - 2026-11-23

Low-RAM daemon optimization, SQLite WAL compaction, zero-copy static WebUI serving, and 60/120fps streaming UI smoothness improvements.

### Changed
- **Streaming Compact `models.dev` Metadata Index (~46× Smaller on Disk, ~200× Less RAM):**
  - Replaced raw 6.78 MB `serde_json::Value` caching and deep `.clone()` calls in `crates/zenko-providers/src/{discovery,client}.rs` with `Arc<CompactModelRegistry>`, streamed via a custom `serde::de::Visitor` (`IgnoredAny`) that skips ~316 non-Zenko provider blocks without materializing the full JSON tree.
  - Stopped eagerly deserializing `models.dev` at daemon boot (`crates/zenko-runtime/src/runtime/mod.rs`); lazily hydrates compact `models_dev_compact_v2` (~145 KB) only on demand, automatically migrates & deletes legacy 6.78 MB `models_dev_registry_v1` rows in the background, and evicts expired model caches during idle reaper ticks.
- **SQLite WAL Size Cap & Automatic Idle Compaction (`crates/zenko-memory/src/sqlite/`):**
  - Enforced `PRAGMA journal_size_limit = 4 MiB` (`SQLITE_JOURNAL_SIZE_LIMIT_BYTES`), added `compact_wal()` (`PRAGMA wal_checkpoint(TRUNCATE); PRAGMA optimize; PRAGMA shrink_memory;`) and `vacuum_if_bloated()`, and wired periodic idle WAL compaction into `run_external_tool_reaper`.
- **Zero-Copy Static WebUI Assets & ETag `304 Not Modified` (`crates/zenko-webui/src/lib.rs`):**
  - Served embedded release assets zero-copy directly from binary `.rodata` (`Cow::Borrowed`) with SHA-256 `ETag` / `If-None-Match` (`304 Not Modified`) handling and switched `CompressionLayer` to `CompressionLevel::Fastest`.
- **Bounded Event Ring Buffers & Low-RAM `mimalloc` (`no_thp`) Tuning:**
  - Enabled `mimalloc`'s `no_thp` compile-time feature in `Cargo.toml` (disabling 2 MiB Transparent Huge Page pinning on Linux with zero `unsafe` code), centralized `DEFAULT_EVENT_BROADCAST_CAPACITY` (`128`) and `DEFAULT_LOG_BUFFER_CAPACITY` (`200`) in `crates/zenko-core/src/constants.rs`, and added `MIMALLOC_PURGE_DELAY=10` / `MIMALLOC_ALLOW_LARGE_OS_PAGES=0` / `MIMALLOC_ARENA_EAGER_COMMIT=0` defaults to generated systemd units (`crates/zenko-cli/src/service.rs`).
- **60/120fps WebUI Streaming & Scrolling Smoothness (`webui/src/`):**
  - Coalesced high-frequency SSE `text_delta`, `thinking_delta`, `job_output_delta`, and `log` streams into `requestAnimationFrame` batches in `App.tsx` (max 1 React commit per display frame).
  - Wrapped `MarkdownProse`, `AssistantTurnView`, `CompactionCheckpointPill`, `Sidebar`, `FloatingDock`, and `PromptComposer` in `React.memo` with stable callbacks so streaming tokens never re-render historical turns or surrounding chrome.
  - Added CSS `content-visibility: auto` (`.zenko-turn-item`) on historical chat turns and toned down heavy `backdrop-blur-xl`/`backdrop-blur-2xl` GPU compositing layers on matte overlays (`FloatingDock`, `FloatingActivityMonitor`, `PromptComposer`, `index.css`).

## [0.0.5] - 2026-11-23

Phase 3 (P2) modular architecture refactoring, centralized Axum auth middleware, DRY & zero-hardcoding cleanup, frontend code splitting, dead code & dependency pruning, and strict zero-warning Clippy sweep across the entire workspace.

### Changed
- **Modularized 6 Large Monolithic Files into Cohesive Sub-Modules:**
  - `crates/zenko-webui/src/api/` (`mod`, `auth`, `sessions`, `agents`, `tasks_checkpoints`, `ui_models`, `setup_gateways`, `memory_skills_automation`, `openai_webhooks`, `mcp_lsp`): split 3,774-line `api.rs` and centralized admin auth into an Axum `require_api_auth_middleware` layer + `ApiError` wrapper in `lib.rs`, removing 105+ repetitive per-handler auth checks.
  - `crates/zenko-memory/src/sqlite/` (`mod`, `sessions`, `approvals_gateways`, `memories`, `cron_ui_logs`, `jobs_agents`, `tasks_checkpoints_goals`, `tests`): split 3,423-line `sqlite.rs` and removed the duplicate `get_all_session_events` helper (unified on `list_all_session_events`).
  - `crates/zenko-runtime/src/runtime/` (`mod`, `bridges`, `turn`, `loops`, `ipc`, `tests`): split 4,798-line `runtime.rs`.
  - `crates/zenko-cli/src/commands/` (`mod`, `ask_chat`, `sessions_memory`, `jobs_hub_queue`, `agents`, `dag_checkpoints`, `mcp_lsp`, `skills_goals_export`) + `crates/zenko-cli/src/{cli.rs, daemon.rs, main.rs}`: split 3,663-line `commands.rs` and 1,105-line `main.rs`, boxing `McpClientCmd::Add` (`McpClientAddArgs`) and extracting `get_or_build_runtime` in `mcp.rs`.
  - `webui/src/components/views/` (`shared`, `SetupView`, `GatewaysView`, `MemoryView`, `AutomationView`, `TelemetryView`, `LoginGate`): split 3,262-line `SecondaryViews.tsx` with clean minimal imports and a barrel re-export.
- **Frontend Code Splitting, Lazy Views & Zero-Regex Declarative Dispatch:**
  - Lazy-loaded `AppearanceStudio`, `DashboardView`, `SetupView`, `GatewaysView`, `MemoryView`, and `AutomationView` via `React.lazy` + `<Suspense>` (`webui/src/App.tsx`) and added Vite `manualChunks` (`vendor-echarts`, `vendor-motion`, `vendor-markdown`, `zenko-icon-packs`), shrinking the main entry chunk to `651 kB` (`186 kB` gzip) with ECharts (`613 kB`) loaded on demand.
  - Replaced remaining frontend regexes and imperative `if/else` ladders with deterministic parsers and declarative dispatch tables across `citations.ts`, `terminal-block.tsx`, `data-table.tsx`, `loader.tsx`, `ZenkoSelect.tsx`, `ChatElements.tsx`, and `AppearanceStudio.tsx`; aligned `data-table.tsx` badge tones and `ZenkoChart.tsx` default palette to strict 60/30/10 theme tokens.
- **DRY & Zero-Hardcoding Cleanup:**
  - Centralized `ProviderConfig::switch_provider(...)` in `crates/zenko-core/src/config.rs` (shared by `api/sessions.rs`, `api/setup_gateways.rs`, and `cli/setup/state.rs`).
  - Replaced boolean chains and magic literals with declarative tables/constants (`SECRET_JSON_KEY_SUBSTRINGS` / `NON_SECRET_TOKEN_FIELDS` in `redact.rs`, `DEFAULT_HOOK_TIMEOUT_SECS`, `HUB_PATH_PREFIX`, `ARTIFACT_PATH_PREFIX`, `LOG_SESSION_INDEX_FILE`, `WEB_SEARCH_MAX_LIMIT`, `CHECKPOINT_LIST_DEFAULT_LIMIT`, `LSP_IDLE_TIMEOUT_SECS`, and `enum DraftMode` in `telegram.rs`).
- **Strict Zero-Warning Clippy Sweep:** Resolved all Rust Clippy lints across all 8 crates and all test targets (`cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings).

### Fixed
- **Runtime, Scheduler & IPC Edge Cases:** Re-enqueue popped prompt in `promote_queued_to_steer` if a session goes idle concurrently; check cron job existence before upserting next run so deleted cron jobs are never resurrected; bound incoming Unix IPC lines at `1 MiB` (`MAX_IPC_LINE_BYTES`); trim whitespace on task `id`/`depends_on` in `kahn_topological_order`; only advance `DREAM_KV_LAST_RUN_KEY` cooldown when `status == "completed"`; load up to 200 goal loops so active goals aren't starved behind finished ones.
- **API, CLI & Systemd Edge Cases:** Verified session existence (`404`) before mutating global config in `PATCH /api/sessions/{id}`; propagated config/storage errors in `api_update_session`, `api_switch_branch`, and `api_update_telegram`; sanitized session IDs in `Content-Disposition` headers (`api_export_session`); escaped `%`, `\`, `"`, and newlines in generated systemd `ExecStart` lines (`service.rs`); ignored `Ctrl`/`Alt` modifiers on printable characters in `zenko setup`; updated stale Telegram `/model` help text.

### Removed
- **Dead Legacy Files & 15 Unused Dependencies:** Removed obsolete `crates/zenko-webui/assets/*`, `scripts/build-css.sh`, duplicate `logo.svg` copies, unused `TextShimmer.tsx` and `smooth-scroll.tsx`; pruned unused Rust crate dependencies (`maud`, `tokio-stream`, `anyhow`, `futures-core`, `serde`, `tracing`, `zeroize`, moved `tower` to `dev-dependencies`) and 9 unused npm packages (`@radix-ui/react-*`, `class-variance-authority`, `next-themes`, `shiki`).

## [0.0.4] - 2026-11-23

Phase 2 (P1) concurrency, security, performance, provider/SSE, runtime reliability, and WebUI CSS/render polish across all 8 crates and the embedded React frontend.

### Security
- **SSRF DNS Rebinding & Redirect Hardening:** Added a custom `SsrfSafeResolver` (`reqwest::dns::Resolve`) in `crates/zenko-tools/src/web.rs` validating resolved IPs immediately prior to connect, removed the redirect-enabled fallback client in `WebFetchTool`, disabled redirects in `WebSearchTool`, validated IPv6 host authority parsing, and preserved RFC 3986 relative directory resolution and scheme validation on redirects.
- **MCP Vault Key Binding & SSRF Protection:** Bound `POST /api/mcp/servers` (`crates/zenko-webui/src/api.rs`) so `secret_values` can only write keys explicitly referenced by the server's `env_secrets` or `auth_header_secret` and strictly forbids overwriting reserved system/provider keys (`WEBUI_ADMIN_TOKEN`, Telegram, provider API keys); routed external HTTP MCP servers through `build_ssrf_safe_http_client()` when `allow_private_url` is false.
- **Git Staging, Memory Scrubbing & Subtree Ownership:** Expanded directory/glob pathspecs via `git status --porcelain -uall -z` before `is_sensitive_git_path` validation in `git_tool`; applied vault secret scrubbing in `update_memory_with_secrets`, `memory_tool(action="update_entry")`, and CLI/MCP standalone `memory add`/`update`; enforced `ensure_subtree_owner` in `SubagentSupervisor::wait_agents`.

### Fixed
- **Pipe Deadlocks, Bounded I/O & Graceful Shutdown:** Eliminated stdin/stdout pipe deadlocks in `run_hooks_with_context` (`policy.rs`) and `run_git_env` (`checkpoint.rs`) using `tokio::join!` inside bounded timeouts; capped stdio MCP lines (`MCP_MAX_RESPONSE_BYTES`), SSE lines (`1 MiB`), provider error bodies (`16 KiB`), and `read_file` / `hash_edit` / `apply_patch` line & file sizes with CRLF preservation; fixed `zenko web` shutdown (`main.rs`) to always cancel background tasks, kill subagents, stop jobs, and flush logs even on bind error.
- **SQLite Atomicity, Multi-Project Recall & Memory Leaks:** Made `redeem_pairing_code` single-use atomic inside an RAII `IMMEDIATE` transaction; wrapped FTS5 memory updates/archives and UI profile writes/activations in RAII transactions (and stopped clearing `is_active` on nonexistent profile IDs); pushed `m.scope` filtering into SQL before `LIMIT` in `search_memory_hybrid`; bounded `TriggerRateLimiter.buckets`, `workspace_locks`, `session_controls`, and `frozen_snapshot_for_session` maps; fixed stale `"Obsidian Zinc (Default)"` UI profile fallback name.
- **Provider / SSE Protocol Accuracy:** Terminated keep-alive SSE loops immediately on `data: [DONE]`; separated parallel tool calls omitting `index` by ID; skipped empty tool names; extracted DeepSeek `prompt_cache_hit_tokens` and Anthropic `cache_read_input_tokens`; preserved `name` on `EventRole::Tool` messages; restricted OpenRouter penultimate `cache_control` array conversion strictly to `role: "user"`; required valid JSON in `verify_key` / MiniMax probe.
- **Runtime, Subagents, LSP, CLI IPC & WebUI API Reliability:**
  - Fixed post-compaction Task DAG/memory recall firing only on iterations where compaction actually ran, wrote synthetic `ToolResult` errors on cancelled tool waves so SQLite never holds orphaned `tool_calls`, fixed wrap-up synthesis to use `effective_system_prompt` and skip persisting partial errored streams, and cleared `activity_logger` flags on `TurnError`.
  - Added monotonic generation guards (`run_gen`) on `ActiveSubagentHandle` so slow exit cleanup never clobbers killed/resumed runs, failed closed when `git worktree` creation errors for mutating subagents inside a git repo, and fixed MCP/LSP cold-start child process leaks and `sync_server` tool-cache preservation.
  - Made `lsp_tool` `format_locations_output` async with workspace jail & `256 KiB` size caps, filtered `WorkspaceSymbols` by `is_alive()`, and inferred `language_id` for custom `[[lsp.servers]]`.
  - Distinguished `DaemonOfflineError` from in-flight IPC timeouts/errors in `crates/zenko-cli/src/ipc.rs` so non-idempotent CLI/MCP commands never double-execute after a timeout; switched `run_chat`/`run_daemon_chat` to async `tokio::io::stdin()`; added timeouts to `run_doctor`; offloaded `api_dashboard` directory scans to `spawn_blocking`; bound `api_run_goal_now` to `state.shutdown.child_token()`; returned JSON `404` for missing `/api/*` and `/v1/*` routes instead of `200 index.html`.
- **WebUI Theme, Zero Idle CPU & React 19 Polish:**
  - Added Tailwind v4 `@custom-variant dark (&:where(.dark, .dark *));` and lightweight `animate-in`/`fade-in`/`zoom-in-*`/`slide-in-*` CSS utilities in `webui/src/index.css`; aligned Radix collapsible `data-[state=open|closed]` attributes across `surfaces.tsx`, `tool-call.tsx`, `tool-timeline.tsx`, and `run-activity.tsx`.
  - Switched `CompactScrollArea` Lenis scrolling to **on-demand rAF** (0% idle CPU) with rAF-coalesced `ResizeObserver`/`MutationObserver` updates and `hasPointerCapture` guards; batched `ZenkoChart` resizes in rAF with `isDisposed()` guard.
  - Made `App.tsx` `patchUi`/`selectPreset` state updaters pure with `saveUiTimer` unmount cleanup and `try/catch` error toasts on all API mutations; prevented `AppearanceStudio` live previews from unmounting on every slider/color tick; memoized `ChatStream` `ReactMarkdown` components and keyed `MessageScroller` by session; added `useLayoutEffect` deps and clipboard error guard in `tool-result.tsx`; memoized `ZenkoTooltipProvider`; wired `heroicons` in `icon-packs.ts` and forwarded SVG props through `ZenkoIcon`; added `inert={!open}` in `AgentDisclosure`, IME `isComposing` guard in `PromptComposer`, and `Escape` close in `ModelPicker`.

## [0.0.3] - 2026-11-23

Phase 1 (P0) security, crash, data-corruption, and WebUI reliability hardening across all 8 Rust crates and the embedded React frontend.

### Security
- **Admin Token Redaction:** Stopped logging the first-boot plaintext `WEBUI_ADMIN_TOKEN` into SQLite logs, JSONL files, in-memory ring buffers, and SSE (`crates/zenko-cli/src/main.rs`); token is printed once to operator stderr only.
- **Fail-Closed WebUI Login & Safe Cookies:** Hardened `POST /api/login` (`crates/zenko-webui/src/api.rs`) to fail closed on vault read/decryption errors and reject invalid/header-injecting characters before emitting `Set-Cookie`.
- **Dangling-Symlink Workspace Jail Guard:** Replaced `Path::exists()` checks in `resolve_jailed_path` (`crates/zenko-tools/src/jail.rs`) with a component-by-component `symlink_metadata` + bounded `read_link` walk so dangling symlinks pointing outside the workspace root are blocked even on non-existent writes, and fixed `~` expansion in `resolve_workspace_or_hub_path`.
- **ExecPolicy, Plan Mode & Read-Only Intent Gate Hardening:**
  - Split single `&` background separators (while preserving `2>&1` fd redirections) and `\r` in `orchestrator/guard.rs`, removed bare `env` from `READ_ONLY_SHELL_CMD_PREFIXES`, and blocked mutating scoped tools (`git_tool`, `skill_manage`, `goal_loop`, `cron_tool`, `memory_tool`, `spawn_agent`, `agent_worktree`, `agent_kill`) during read-only Intent Gate turns.
  - Added deterministic wrapper/flag stripping (`env -i/-u`, `command -p`, `nice -n`, `nohup`, `timeout`, `VAR=val`), `git` global flag parsing (`-C`, `-c`, `--git-dir`), and recursive `-c` / `$(...)` / backtick scanning across structural deny, dangerous approval, and pipe-to-shell checks in `policy.rs`; prevented `Balanced` + `always_allowed(shell_exec)` from bypassing dangerous shell confirmation.
- **Skill Draft Gate & CSS / Vault Hardening:**
  - Sanitized YAML frontmatter fields in `format_skill_document` (`crates/zenko-memory/src/snapshot.rs`) and `SecondaryViews.tsx` and emitted governance flags last to prevent newline injection bypasses of the draft approval gate.
  - Hardened `sanitize_css_value` (`crates/zenko-core/src/ui.rs`) and dynamic fox favicon color injection (`webui/src/lib/api.ts`) against `url(//...)` / `expression(...)`.
  - Fixed read-only `SecretVault` operations (`crates/zenko-core/src/vault.rs`) to fail closed via `load_key()` instead of writing a bogus `vault.key` to disk, verified envelope version `1`, and zeroized key material in memory.
  - Guarded `setByPath` against prototype pollution (`__proto__`, `constructor`, `prototype`), HTML-escaped ECharts tooltip formatters (`DashboardView.tsx`), and enforced `safeHref` on external links (`citations.tsx`, `activity-row.tsx`, `preview-rail.tsx`, `ChatStream.tsx`).

### Fixed
- **DuckDuckGo Parser Infinite Loop & Dropped Snippet:** Fixed `extract_html_attr` (`crates/zenko-tools/src/web_search.rs`) hanging at 100% CPU on `/` or self-closing HTML tags and fixed `parse_duckduckgo_html` dropping the `limit`-th result's snippet.
- **ULID Prefix Collisions & Atomic Writes:** Introduced `new_random_suffix` drawing from ULID's 80-bit random tail (`crates/zenko-core/src/types.rs`) for `new_session_task_id`, `new_goal_loop_id`, and `snapshot.rs` history IDs, and unified `snapshot.rs` onto `zenko_core::write_owner_only_atomic` (`0600` on creation).
- **UTF-8 Boundary, `Duration` Overflow & Small-Terminal Panics:** Fixed `parse_since_window` (`crates/zenko-memory/src/algorithms.rs`) against multi-byte UTF-8 and overflow panics; replaced raw `&s[..min]` byte slices with `zenko_core::truncate_utf8_prefix` across CLI, runtime, tools, and Telegram chunking; clamped `centered_box` and added cursor-relative scrolling in `zenko setup` (`crates/zenko-cli/src/setup/render.rs`).
- **SQLite Dream Lease RAII Safety:** Switched `try_claim_dream_lease` (`crates/zenko-memory/src/sqlite.rs`) to an RAII `IMMEDIATE` transaction so errors auto-rollback instead of wedging the shared SQLite mutex.
- **Trajectory Export Schema Alignment:** Aligned `export.rs` with canonical `EventKind::ToolCall` (`tool_calls` array + `text`/`thinking`) and `EventKind::ToolResult` (`tool_name`), prevented double-JSON-encoding of string arguments, and applied `verified_only`/`min_turns` filters before capping at `limit`.
- **Shadow-Git Checkpoint Durability:** Pinned shadow-git checkpoint trees under `refs/zenko/checkpoints/<id>/{pre,post}`, configured `gc.pruneExpire=never` & `gc.auto=0`, and unpinned refs only upon checkpoint expiry/pruning (`crates/zenko-runtime/src/checkpoint.rs`).
- **Provider State Atomicity & Custom Endpoint Routing:** Combined `provider_id`, `base_url`, and `api_key` into one atomic `RwLock<ProviderState>`, fixed `UnifiedLlmProvider::new` routing `"custom"` OpenAI-compatible endpoints to `"custom"` instead of `"openrouter"`, and added explicit `is_local_free` on `ProviderDescriptor` so paid custom proxies are not forced to `$0.0`.
- **Telegram Gateway Reliability:** Fixed `RateLimiter::wait_slot` concurrent scheduling math, fixed `send_message`/`edit_message_text` error checking and fallback delivery so chunk 0 is never silently dropped on `Ok(0)`, fixed `run_approval_forwarder` spinning on `RecvError::Closed`, and eliminated `Instant::now() - 2s` underflow risk.
- **WebUI Fetch, Session Races & Draft Protection:** Fixed `api()` header merge ordering (`lib/api.ts`), added `AbortController`/sequence guards + synchronous `activeSidRef` updates + SSE reconnect resync + approval/clarification deduplication in `App.tsx`, prevented `mergeLastIntoLive` from stealing the previous assistant turn (`ChatStream.tsx`), and added debounced/abortable search + `docDirty` protection in `MemoryView` (`SecondaryViews.tsx`).

## [0.0.2] - 2026-11-23

### Fixed
- **Composer Model Selection Sync:** Synchronized both `provider.lead_model` and `provider.fast_model` on `PATCH /api/sessions/{id}`, cleared stale cross-provider model slots on provider switches, persisted `model_override` on `POST /api/sessions`, and forwarded the Composer's active model on `POST /api/sessions/{id}/messages` so agent replies always execute and display the exact model chosen in the Composer (e.g., `MiniMax-M3.1-Flash` instead of a stale `fast_model`).

### Changed
- **Accent-Colored Animated Markdown Links:** Styled links inside agent output prose (`.zenko-prose-link`) using the active global `--accent` token with a left-to-right animated underline sweep, subtle 12% accent hover highlight, animated external `↗` icon glide, safe `noopener noreferrer` external tab opening, and `prefers-reduced-motion` support.

## [0.0.1] - 2026-11-23

Initial public release of **Zenko** — a 100% native Rust 24/7 autonomous AI agent and multi-agent orchestrator with an embedded React/Tailwind WebUI (`rust-embed`, zero Node.js at runtime).

### Added

#### Native Rust Core & Low-RAM Runtime
- Modular 8-crate Rust workspace (`zenko-core`, `zenko-memory`, `zenko-providers`, `zenko-tools`, `zenko-runtime`, `zenko-gateways`, `zenko-webui`, `zenko-cli`) compiled with `mimalloc`, `rustls` (zero OpenSSL), bounded Tokio workers, and single-file SQLite WAL storage.
- Multi-provider LLM streaming gateway (`OpenRouter`, `MiniMax`, `Anthropic`, `OpenAI`, `Gemini`, `Ollama`, `Custom`) with chunk-safe UTF-8 SSE decoding, prompt caching, sticky routing, fallback chains, and live cost/token accounting.
- Interactive Ratatui TUI onboarding wizard (`zenko setup`) and single-command 24/7 daemon (`zenko web`) with Hono-style HTTP/runtime structured logging.

#### Autonomous Orchestration, Planning & Checkpoints
- Deterministic complexity triage (`Instant` / `Standard` / `Orchestrated`), parallel recon probes, read/plan-before-write phase gating, evidence-weighted brainstorming, interactive & headless clarifications, adaptive fast/lead routing, and doom-loop circuit breaking.
- Durable SQLite `session_tasks` DAG with Kahn's cycle guard and atomic claiming, Read-Only `Plan` permission mode with approval gate, non-invasive Shadow-Git & SHA-256 `ContentBlobs` workspace checkpoints, manual hand-edit preservation, and 3-mode Rewind (`code_and_conversation` | `code_only` | `conversation_only`) with undo-of-undo.

#### Async Execution, Subagents & 24/7 Automation
- 3-state parallel tool scheduler (`Shared` / `Keyed` / `Global`), mid-flight steering (`Steer` / `Queue` / `Interrupt`), durable SQLite follow-up queue, and multi-client `zenko attach`.
- **`zenko_task`** background process supervisor with live ANSI log streaming, stdin forwarding, foreground-to-background demotion, reactive idle-session wakeup, and persistent log clearing (`POST /api/jobs/{id}/clear` and `POST /api/jobs/prune`).
- Async subagents (`explorer`, `architect`, `coder`, `verifier`) with monotonic permission ceilings, pure-async `git worktree` isolation (`diff` / `merge` / `discard` / `prune`), fork context, budgets, and mailbox messaging.
- 0-token Script Cron (`CronKind::Script`), bounded 24/7 autonomous Goal Loops with `verify_cmd` and stall auto-rewind, RFC 6901 HMAC-verified webhook routing rules, filesystem watchers, and scrubbed trajectory exports (`jsonl` / `sharegpt` / `markdown`).

#### Memory, Context Engineering & Deep Engineering Tools
- 3-tier KV-cache-optimal prompt builder, lossless microcompaction, persisted iterative-merge compaction checkpoints, 35/65 head+tail artifact spilling, BM25 deferred `tool_search`, and `context_inspect`.
- Surgical `patch_doc` memory with `.history/` 1-click rollback, project-scoped `PROJECT_MEMORY.md`, hybrid FTS5 + RRF + SimHash/Jaccard recall, stale-path verification, `session_search` context windows, and autonomous Dream consolidation.
- Procedural `SKILL.md` authoring (`skill_manage`) with atomic version history and draft approval gate.
- Native `glob_find`, argv-only `git_tool`, pluggable `web_search` cascade (`searxng` → `tavily` → `brave` → `duckduckgo`), pooled JSON-RPC 2.0 `lsp_tool` with diagnostics-on-edit, Universal External MCP Client (`stdio` + Streamable HTTP), outbound MCP stdio server (`zenko mcp`), and OpenAI-compatible `/v1/*` API.

#### Embedded WebUI, Visual Dashboard & Theme Studio
- Embedded SPA (`rust-embed`, zero Node.js at runtime) featuring strict **60/30/10** Obsidian Vermilion visual discipline across dark and light modes.
- **Visual Analytics Dashboard** (`GET /api/dashboard`) powered by tree-shaken Apache ECharts: GitHub-style Zenko Activity Contribution Heatmap, Token & KV-Cache Savings trends, Storage Breakdown Donut & tables, `zenko_vault` ChaCha20-Poly1305 security & key inventory inspector, Top Tool Executions & Model Spend tables, and embedded Subagents, ZenkoTasks & Categorized Flight Recorder logs.
- **Hierarchical Theme & Component Studio** with live sidebar search (`/` shortcut + auto-scroll highlight) and animated live previews:
  - 9 global Card Surface modes (`Top Hairline` default, `Bottom Hairline`, `Borderless Fill`, `Ghost Outline`, `Flat Matte`, `Framed Card`, `Elevated Soft`, `Frosted Glass`, `Accent Edge`).
  - Unified **`Agent Activity`** display (`Collapsible+` default + 12 additional styles), Assistant-UI elements (`LoadingState`, `ThinkingIndicator`, `StreamingText`, `MessageActions`, `ErrorState`, `StoppedRun`, `DaySeparator`, `TerminalBlock`, `CodeDiff`, `ReviewableDiff`, `FileTree`, `PermissionGrant`, `CodeRunner`, `WebSearch`, `MemoryChips`, borderless `DataTable`).
  - 10 open-source/free Icon Families (including animated hover packs), custom font studio with **Obel Mono** & **Fontzz** typefaces, customizable **Hover Hints (Tooltips)**, and full **Dashboard** layout & module customization.
  - **Avatars & Profiles**: 10 handcrafted Fox emblems for Zenko, 9 human/user/profile avatars + Monogram for users, custom color pickers with theme-default reset, and hideable avatar frames (`Hidden (No Frame)` + 5 badge frames).

#### Telegram Gateway
- Long-polling / webhook Telegram bot with Forum Topic session isolation, zero-trust `/pair` onboarding, draft streaming, and 1-tap inline approval buttons for tools, clarifications, and draft skills.

### Security
- Encrypted `ChaCha20-Poly1305` Secret Vault (`~/.zenko/vault.enc`, `0600` permissions) with constant-time token verification, zero secret exposure in Dashboard/logs/exports, workspace jail & symlink escape guards, SSRF blocking, and deterministic ExecPolicy enforcement.
