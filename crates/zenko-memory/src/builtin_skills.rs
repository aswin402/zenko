//! Compiled-in native Zenko Skills (0ms startup, zero external Node/Python, zero disk clutter).
//! User/workspace skills placed under `~/.zenko/skills/` or `.zenko/skills/` cleanly override
//! built-in skills by slug.

use crate::snapshot::SkillDoc;
use zenko_core::{SkillAuthor, SkillSource, SkillStatus};

struct BuiltinSkillSpec {
    slug: &'static str,
    name: &'static str,
    description: &'static str,
    triggers: &'static [&'static str],
    allowed_tools: &'static [&'static str],
    content: &'static str,
}

const BUILTIN_SKILL_SPECS: &[BuiltinSkillSpec] = &[
    BuiltinSkillSpec {
        slug: "frontend-taste",
        name: "Frontend Taste & Visual Finish Gate",
        description: "Anti-AI-slop frontend craft & real-browser visual finish gate: plain authentic copy, strict 60/30/10 palette, equal left/right content edges, one section per screen, real visuals never empty grounds, quiet purposeful motion, and mandatory multi-viewport `zbrowser` taste audit (1440/1024/768/390).",
        triggers: &[
            "landing page",
            "frontend",
            "ui",
            "redesign",
            "polish",
            "design",
            "taste",
            "generic",
            "ai slop",
            "website",
        ],
        allowed_tools: &["zbrowser", "read_file", "write_file", "edit_file", "shell_exec"],
        content: r#"# Frontend Taste & Visual Finish Gate

Build pages that look crafted by a strong product design studio — never generic AI templates.

## Core Craft Rules
1. **Design Read & 3 Taste Dials first:** Before writing markup or CSS, state a 1-line design read (page type, audience, visual family) and calibrate `DESIGN_VARIANCE` (1–10), `MOTION_INTENSITY` (1–10), and `VISUAL_DENSITY` (1–10) to match the brief.
2. **Plain, concrete product copy:** Say what the product does and show the real interface or real data. Ban hype filler ("unleash", "revolutionize", "next-gen AI-powered synergy").
3. **One coherent design system & strict 60/30/10 color discipline:** 60% dominant background, 30% secondary surfaces/neutral text, 10% single crisp accent inherited from theme tokens. Reject generic AI templates (purple gradient heroes, monotonous 3-card grids, decorative rainbow status dots).
4. **One section per screen & clean hero pacing:** The hero occupies the first viewport cleanly with one unmistakable focal point and primary CTA — never let a second section heading awkwardly peek into the bottom edge of 1440x900.
5. **Equal left and right content edges:** Maintain consistent max-width container gutters and symmetric alignment across desktop, laptop, tablet, and mobile.
6. **Every visual renders — never an empty ground:** Never ship broken `<img>` tags (`naturalWidth === 0`), hollow placeholder boxes, unstyled empty `<canvas>`/`<svg>`, or captions dangling beneath decorative media.
7. **Quiet, purposeful micro-interactions:** Subtle hover lift (`1–2px`), crisp button press feedback, smooth focus rings, and zero distracting gimmicks (no gratuitous 3D card tilt, auto-advancing carousels, or infinite bouncing icons).

## Mandatory Real-Browser Visual Finish Gate (`zbrowser`)
Before marking any frontend build done, verify it live in Zenko's native browser:
1. Ensure faithful rendering (`full_render`) so real images and fonts load:
   `zbrowser(action="emulate", resource_policy="full_render")`
2. Navigate to the dev/preview URL (`zbrowser(action="navigate", url=...)`).
3. Run Zenko's native 4-breakpoint responsive taste gate (`1440x900`, `1024x768`, `768x1024`, `390x844`):
   `zbrowser(action="inspect", audit=true, audit_mode="taste_responsive")`
4. Fix **every** high/medium finding: horizontal overflow, broken/empty visual grounds, edge asymmetry, missing hero above the fold, WCAG contrast violations, clipped text, and dead `#` links.
5. Inspect `zbrowser(action="console", level="error")` and take a visual `zbrowser(action="screenshot")` check before shipping.
"#,
    },
    BuiltinSkillSpec {
        slug: "web-skill-forge",
        name: "Web Skill Forge (API-First Automation Builder)",
        description: "Turn any website extraction or recurring web workflow into a fast, reusable Zenko Skill + parameterized API flow (`zbrowser(action=\"flow\")` + `skill_manage`). Explore once, discover first-party JSON APIs first (DOM fallback only when needed), self-test, and reuse forever without re-browsing.",
        triggers: &[
            "scrape",
            "extract",
            "forge skill",
            "api behind",
            "automate site",
            "bulk",
            "monitor site",
            "reusable scraper",
            "derive client",
        ],
        allowed_tools: &[
            "zbrowser",
            "zsearch",
            "zcrawl",
            "web_fetch",
            "skill_manage",
            "script_block",
        ],
        content: r#"# Web Skill Forge — Explore Once, Reuse Forever

Separate **exploring a website** from **running a workflow at scale**. Never repeat brittle multi-step browser clicking for recurring tasks when a clean first-party API flow exists.

## Four-Phase Native Zenko Pipeline

### Phase 1: Clarify Scope & Schema
Identify the exact target site, input parameters (e.g. `query`, `page`, `category`), and output fields before exploring.

### Phase 2: Explore (API-First, DOM Fallback)
1. Open the target page with `zbrowser(action="open", url=...)` (use `resource_policy="text_only"` or `agent_default` while exploring to stay fast and low-RAM).
2. Perform the exact user action once (search, filter, paginate) using `@eN` refs or semantic locators (`role`/`name`/`placeholder`).
3. Inspect captured first-party API endpoints immediately via Zenko's native Flow Discoverer:
   `zbrowser(action="flow", flow_op="discover")`
4. **Priority 1 (10x faster & more stable):** If a clean first-party JSON/GraphQL endpoint returned the structured data, save it as a parameterized, credential-free flow:
   `zbrowser(action="flow", flow_op="save", name="<site-slug>", pattern="<endpoint-substring>")`
5. **Priority 2 (DOM Fallback):** If the site renders SSR/RSC without a JSON API, use `zcrawl` adaptive schema extraction or `zbrowser(action="extract", format="structured")`.

### Phase 3: Self-Test Parameterized Replay
Verify replay with at least two distinct parameter values at 0 MB browser RAM:
`zbrowser(action="flow", flow_op="replay", name="<site-slug>", params={"q": "test"})`
Pass `use_cookies=true` only when the endpoint requires the active logged-in browser session (cookies stay in memory and are never persisted inside the flow template).

### Phase 4: Package as a Reusable Skill
Persist the verified recipe (flow name, parameters, output schema, and edge-case notes) via `skill_manage(action="create", slug="<site-slug>", ...)` so future sessions execute in 1 call with zero re-exploration.
"#,
    },
    BuiltinSkillSpec {
        slug: "browser-automation-core",
        name: "Browser Automation Core (`zbrowser` Playbook)",
        description: "High-reliability, token-efficient native browser control playbook for `zbrowser`: AXTree/`@eN` snapshots, semantic locators (`role`/`name`/`placeholder`), strict occlusion recovery, live `resource_policy` switching (`text_only`/`agent_default`/`full_render`), `state` reuse, and human handoff.",
        triggers: &[
            "browser",
            "zbrowser",
            "open website",
            "click button",
            "fill form",
            "login",
            "web app",
            "automate browser",
        ],
        allowed_tools: &["zbrowser", "web_fetch", "ask_user"],
        content: r#"# Browser Automation Core (`zbrowser`)

## The Efficient Browser Loop
1. **Static pages first:** Prefer `zsearch`, `web_fetch`, or `zcrawl` when JS rendering or interaction is unnecessary.
2. **Default to Zenko Browser (`auto` → `webkit`) and pick the right mode/policy:**
   - ALWAYS omit `backend` (default `auto` launches Zenko Browser `webkit` first, then `firefox` BiDi, then `chrome`/`cdp`) unless the user explicitly requests Firefox or Chrome or the default backend fails.
   - Pass `resource_policy="text_only"` or `full_render` directly on `zbrowser(action="open", ...)` or switch live via `zbrowser(action="emulate", resource_policy=...)` (also supports `device="mobile"|"tablet"|"desktop"`, `timezone`, `color_scheme`).
   - Use `mode="gui"` (with `backend` omitted!) for video/media studios, YouTube/MSE playback, visual verification, or interactive login — Zenko Browser enables full GPU compositing, WebGL, and GStreamer media in GUI mode with zero need to override `backend="cdp"`.
   - Use `full_render` before visual `screenshot` or `taste_responsive` audits.
3. **Compact Perception:** Call `zbrowser(action="page_agent", page_agent_op="observe")` for a unified semantic tree (with `*[N]` new-element deltas, scrollable containers, `<select>` options, and `Media[video]: ... [AD_SHOWING] [SKIP_AVAILABLE: @eN]` status lines — click Skip first instead of polling with `eval_js`), or `zbrowser(action="tree", axtree=true, wait_stable=true)` for `@eN`/`axN` refs.
4. **Act Precisely & Batch Safely:**
   - Target elements by `@eN` / `axN` ref OR semantic locators (`role="button", name="Sign in"`, `placeholder="Search..."`, `label="Email"`).
   - Batch inputs with `fill_form` or multi-step flows with `page_agent(page_agent_op="act", steps=[...])`; use `frame(frame_op="list"|"select"|"main")` for iframes and `scroll(virtual_scroll=true, steps=6)` for infinite feeds.
   - For timed delays, ALWAYS use `zbrowser(action="wait_for", wait_ms=3000)` — NEVER `shell_exec("sleep ...")`.
5. **Handle Strict Click Interception Cleanly:**
   - `zbrowser(action="click")` verifies visibility, enabled state, and hit-test occlusion before clicking.
   - If a click returns `Click intercepted by <cookie-banner|modal>`, dismiss the covering element first, refresh `tree`, and retry — only pass `force: true` when intentionally overriding custom pointer layers.
6. **State, Mocks, Traces & Safe Handoff:**
   - Save reusable authenticated browser states via `zbrowser(action="state", state_op="save", name=...)`; isolate sessions with `isolated=true`; mock/block APIs via `route(route_op="mock"|"block")`; export HAR traces via `network(export_name=...)`; verify regressions with `diff(visual=true, diff_op="baseline"|"compare")`.
   - Never bypass CAPTCHAs or 2FA: switch to visible GUI (`zbrowser(action="show")`) and call `ask_user` so the human completes verification directly. If a strict OAuth provider (e.g. Google) blocks automated sign-in, offer to open the page in the user's regular desktop browser via `host_env(action="find_app", category="browser")` + `desktop_open` (or `zbrowser(mode="attach")` if remote debugging is enabled).
"#,
    },
    BuiltinSkillSpec {
        slug: "browser-qa-dogfood",
        name: "Browser QA & Exploratory Dogfooding",
        description: "Systematic exploratory web app QA, bug hunting, and visual regression verification using `zbrowser`: responsive taste audits, console/network error capture, baseline pixel & DOM diffs, and reproducible defect reports.",
        triggers: &[
            "qa",
            "dogfood",
            "bug hunt",
            "test web app",
            "visual regression",
            "check layout",
            "ui audit",
        ],
        allowed_tools: &["zbrowser", "read_file"],
        content: r#"# Browser QA & Exploratory Dogfooding

Systematically test a running web application like a meticulous QA engineer using native `zbrowser` diagnostics.

## Verification Checklist
1. **Baseline & Full Paint:** Switch to `zbrowser(action="emulate", resource_policy="full_render")`, navigate to each critical route, and record a visual baseline (`zbrowser(action="diff", diff_op="baseline", visual=true, name="home")`).
2. **Zero-Error Runtime Gate:**
   - `zbrowser(action="console", level="error")` — flag any uncaught JS exceptions or React/hydration errors.
   - `zbrowser(action="network")` — flag any `4xx`/`5xx` API requests or broken static assets.
3. **Multi-Viewport Layout & Taste Gate:**
   - Run `zbrowser(action="inspect", audit=true, audit_mode="taste_responsive")` across `1440 / 1024 / 768 / 390` viewports to catch overflow, broken images, low WCAG contrast, clipped text, overlapping controls, and dead links.
4. **Interactive Flow & Occlusion Probing:**
   - Exercise primary happy paths (forms, modals, tabs, keyboard `Escape`/`Tab`, error validation states) using strict click actionability — any intercepted click reveals a real z-index/overlay bug.
5. **Regression Comparison:**
   - After fixes, run `zbrowser(action="diff", diff_op="compare", visual=true, name="home")` and verify zero unexpected visual regressions.
"#,
    },
    BuiltinSkillSpec {
        slug: "primary-source-research",
        name: "Primary-Source Technical Research",
        description: "Investigate external APIs, specs, library behavior, and version claims using strictly primary sources (official docs, source code, RFCs, changelogs — skipping secondary blog slop), delegating heavy reading to a fresh subagent when needed and writing an inline-cited brief.",
        triggers: &[
            "primary source",
            "official docs",
            "verify spec",
            "how does api work",
            "research library",
            "check docs",
            "rfc",
            "changelog",
            "fact check",
        ],
        allowed_tools: &[
            "research_vault",
            "zsearch",
            "zcrawl",
            "web_fetch",
            "spawn_agent",
        ],
        content: r#"# Primary-Source Technical Research

Answer external technical questions from **primary sources only** — never rely on stale memory or secondary tutorials/SEO blogs when official docs, source code, or specs exist.

## Non-Negotiable Rules
1. **Recall First:** Check `research_vault(action="recall", query=...)`. If a fresh dossier already cites primary URLs for this version, verify deltas (`action="refresh"`) rather than re-reading from scratch.
2. **Primary Sources Only:** Run `zsearch(query=..., source_tier="primary", read_top=2)` (which boosts official docs, `docs.*`, `github.com`, `crates.io`, `mdn`, `ietf.org`, `w3.org`, `arxiv.org`, `.gov`/`.edu`, and demotes blog farms).
3. **Map Before Reading Large Docs:** On unfamiliar documentation sites, call `zcrawl(mode="map", url=..., query=...)` first to discover exact canonical URLs in ~1s, then `web_fetch` only the 2–4 authoritative pages you need.
4. **Delegate Heavy Legwork:** When an investigation requires reading >5 pages or cross-checking multiple repositories, spawn a focused background `explorer` subagent (`spawn_agent`) so the main engineering context stays clean.
5. **Inline Citations & Persistence:** Every factual claim in your output must carry its exact primary URL + verified date. Store durable findings via `research_vault(action="upsert", ...)` so future sessions inherit verified truth.
"#,
    },
    BuiltinSkillSpec {
        slug: "last30days-pulse",
        name: "Last-30-Days Community & Trend Pulse",
        description: "Real-time 30-day community pulse across Reddit, Hacker News, Bluesky, YouTube transcripts, Polymarket odds, and live news — scored by engagement & cross-platform convergence with strict thin-evidence honesty.",
        triggers: &[
            "last 30 days",
            "last30days",
            "trending",
            "what are people saying",
            "community sentiment",
            "reddit",
            "bluesky",
            "polymarket",
            "pulse",
            "buzz",
            "recent consensus",
        ],
        allowed_tools: &["research_vault", "zsearch", "web_fetch"],
        content: r#"# Last-30-Days Community & Trend Pulse

Synthesize what practitioners and markets are **actually saying right now** (last 7–30 days), grounded in real community engagement rather than generic SEO listicles.

## Execution Protocol
1. **Parallel Multi-Platform Fan-Out:**
   - Community pulse: `zsearch(query=..., source_tier="community", recency="month", read_top=2)` — queries `reddit`, `hackernews`, `bluesky`, `youtube` (auto-reading captions!), and `polymarket` odds in parallel.
   - Live news cross-check: `zsearch(query=..., category="news", recency="month", read_top=2)`.
2. **Weight by Real Signal:** Prioritize findings that recur across **2+ independent platforms** (e.g. Reddit discussion + HN thread + YouTube walkthrough + Polymarket odds) with meaningful upvotes/comments/volume.
3. **Honest Thin-Evidence Gate:**
   - Inspect `zsearch`'s `domains=N`, `thin_evidence`, and `failed_engines` telemetry.
   - If fewer than 2 independent sources corroborate a claim, explicitly label it **"Thin evidence this window"** — never inflate a single post into a trend.
4. **Structured Brief Contract:**
   - **Pulse Summary:** 3-bullet consensus + biggest open disagreement.
   - **Ranked Signals:** Group by theme with platform badges (`Reddit ▲`, `HN`, `Bluesky ♥`, `YouTube`, `Polymarket %`) and exact URLs.
   - **Persist:** Save durable shifts via `research_vault(action="upsert", volatility="fast_moving", ...)`.
"#,
    },
    BuiltinSkillSpec {
        slug: "deep-research-dossier",
        name: "Deep Research & Literature Review Dossier",
        description: "Autonomous multi-stage deep research & academic literature review: Vault recall -> sub-question decomposition -> site topology mapping (`zcrawl(mode=\"map\")`) + parallel `zsearch(depth=\"deep\")` + academic paper triangulation + `similar_to_url` peer discovery -> structured claim/contradiction dossier.",
        triggers: &[
            "deep research",
            "literature review",
            "comprehensive report",
            "research papers",
            "arxiv",
            "market analysis",
            "compare landscape",
            "dossier",
            "state of the art",
            "survey",
        ],
        allowed_tools: &[
            "research_vault",
            "zsearch",
            "zsearch_recall",
            "zcrawl",
            "web_fetch",
            "batch_tools",
            "spawn_agent",
        ],
        content: r#"# Deep Research & Literature Review Dossier

Execute rigorous, multi-source research with full provenance, contradiction tracking, and durable Research Vault storage.

## Five-Stage Pipeline
1. **Local-First Recall:** Query `research_vault(action="recall", query=...)`. Refresh any aging/stale matching dossiers (`action="refresh"`) to check for upstream deltas first.
2. **Decompose Into 3–5 Focused Sub-Questions:** Split broad topics into crisp factual axes (architecture/mechanism, benchmarks/numbers, adoption/tradeoffs, primary competitors/alternatives, recent updates).
3. **Parallel Multi-Angle Gathering (`batch_tools`):**
   - Primary web & docs: `zsearch(query=..., source_tier="primary", depth="deep", read_top=3)`
   - Academic papers (when technical/scientific): `zsearch(query=..., source_tier="academic", read_top=2)` (`arxiv`, `openalex`, `semantic_scholar`, `huggingface_papers`, `pubmed`, `crossref`)
   - Peer/competitor discovery: `zsearch(similar_to_url="https://...", limit=8)`
   - Deep docs topology: `zcrawl(mode="map", url=..., query=...)` → fetch only the highest-value sections.
4. **Triangulate & Flag Contradictions:**
   - Verify key numbers/dates across at least 2 independent domains.
   - Surface unresolved disagreements explicitly as `status: "disputed"` claims — never silently average conflicting numbers.
   - Honor `zsearch` `thin_evidence` and `failed_engines` telemetry honestly.
5. **Compile & Persist Dossier:**
   - Write a crisp structured report (Executive Verdict, Evidence Matrix with inline URLs, Open Unknowns/Contradictions, Watchlist).
   - Persist via `research_vault(action="upsert", ...)` with explicit `claims`, `sources`, and `volatility`.
   - For evolving specs/pricing/changelogs, optionally register `research_vault(action="watch", watch_op="add", url=...)`.
"#,
    },
    BuiltinSkillSpec {
        slug: "research-repro-rigor",
        name: "Research Reproduction & Experiment Rigor",
        description: "README-first paper & ML/systems repository reproduction workflow: locate the smallest verifiable inference/eval target first, isolate experiments in a git worktree, record every assumption/deviation/blocker, and require real command output before claiming reproduction.",
        triggers: &[
            "reproduce paper",
            "repro",
            "replicate experiment",
            "run benchmark",
            "ml repo",
            "ablation",
            "evaluate model",
            "research code",
        ],
        allowed_tools: &[
            "read_file",
            "glob_find",
            "code_search",
            "shell_exec",
            "worktree_tool",
            "research_vault",
            "web_fetch",
        ],
        content: r#"# Research Reproduction & Experiment Rigor

Reproduce research repositories and benchmarks methodically without sprawling trial-and-error or unverified claims.

## Strict Reproduction Discipline
1. **README & Entrypoint First:** Read `README.md`, `pyproject.toml`/`Cargo.toml`/`Makefile`, and the primary eval/inference script BEFORE running installs or scanning the whole tree.
2. **Smallest Verifiable Target First:** Identify the smallest deterministic smoke/inference/eval command (e.g., 1 sample, 1 epoch, CPU/small checkpoint) that validates the full pipeline end-to-end before scaling up.
3. **Isolated Experiments (`worktree_tool`):** Keep exploratory code edits, adapter insertions, or benchmark patches on an isolated git worktree/branch so the baseline stays clean and diffable.
4. **Auditable Ledger:** Explicitly record:
   - Exact repo commit/tag, hardware/OS, runtime versions, and command line run.
   - **Assumptions & Deviations:** Every hyper-parameter, dataset subset, precision, or dependency difference from the paper/README.
   - **Blockers & Failures:** Exact exit codes and stderr — never silently work around a missing checkpoint or claim "reproduced" from synthetic mock outputs.
5. **Preserve Ground Truth:** Report measured numbers side-by-side with published paper baselines and clearly mark `REPRODUCED`, `PARTIAL`, or `BLOCKED`.
"#,
    },
    BuiltinSkillSpec {
        slug: "site-design-extract",
        name: "Website Design System Extractor (`DESIGN.md`)",
        description: "Analyze any live website URL and synthesize a structured, agent-ready `DESIGN.md` design system (60/30/10 palette, typography scale, spacing/container rhythm, layout architecture, and component patterns) via `zbrowser` + `zcrawl`.",
        triggers: &[
            "design.md",
            "extract design system",
            "analyze site design",
            "design tokens from url",
            "clone design language",
            "inspect website style",
        ],
        allowed_tools: &["zbrowser", "zcrawl", "web_fetch", "write_file"],
        content: r#"# Website Design System Extractor (`DESIGN.md`)

Convert any reference website into a concrete, reusable `DESIGN.md` token & component specification grounded in measured live DOM/CSS values — never guessed hex codes.

## Four-Step Extraction Loop
1. **Full Paint & Inspect (`zbrowser`):**
   - Switch to `zbrowser(action="emulate", resource_policy="full_render")` and navigate to the target URL.
   - Run `zbrowser(action="inspect", audit=true, audit_mode="taste_responsive")` to capture container widths, edge symmetry, typography sizes, and contrast pairs across `1440 / 1024 / 768 / 390`.
2. **Measure Computed Tokens (`eval_js`):**
   - Extract exact computed `background-color`, `color`, `border-color`, `font-family`, `font-size`, `line-height`, `letter-spacing`, `border-radius`, and section padding from `body`, `header`, `h1`–`h3`, primary CTA buttons, and cards.
3. **Map Key Routes (Optional):**
   - Use `zcrawl(mode="map", url=..., map_limit=30)` if analyzing a multi-page product site to sample 1–2 secondary templates (pricing/docs/dashboard).
4. **Emit Clean `DESIGN.md`:**
   - Document: Visual Thesis, 60/30/10 Color Palette (exact hex + semantic roles), Typography Scale, Layout Grid & Breakpoints, Core Components (buttons, cards, inputs, nav), Motion Guidelines, and Do/Don't guardrails.
"#,
    },
    BuiltinSkillSpec {
        slug: "skill-doctor",
        name: "Skill & Transcript Doctor (Continuous Self-Improvement)",
        description: "Audit recent Zenko session transcripts via `session_search` to identify tool friction, repeated retries, ignored parameters, and stale memory/skill guidance, then draft surgical skill or memory upgrades.",
        triggers: &[
            "skill doctor",
            "audit transcripts",
            "improve skills",
            "why did agent fail",
            "retrospective",
            "continuous learning",
            "session audit",
            "agent friction",
        ],
        allowed_tools: &[
            "session_search",
            "skill_view",
            "skill_manage",
            "memory_tool",
            "read_file",
        ],
        content: r#"# Skill & Transcript Doctor

Turn real agent friction into durable, lightweight improvements across skills and persistent memory.

## Diagnostic Workflow
1. **Sample Recent Friction (`session_search`):**
   - Search recent sessions for tool errors, retries, timeouts, or user corrections (`session_search(query="error OR failed OR timed out OR wrong", limit=12)`).
2. **Classify Root Causes:**
   - **Missing/Unclear Playbook:** Agent didn't know the right tool action, parameter, or workflow order → update/create a concise skill via `skill_manage`.
   - **Stale Memory Entry:** Agent followed an outdated project/global memory note → surgically fix or delete it via `memory_tool(action="update_entry"|"delete_entry")`.
   - **Genuine Tool/Code Bug:** Tool silently ignored an argument or returned noisy output → report exact session ID, tool call, and root cause in source code.
3. **Keep Skills Lean & High-Signal:**
   - Prefer crisp, trigger-focused playbooks (<150 lines) over bloated catch-all prompts.
   - Never duplicate built-in tool schemas or encode one-off session state as permanent global rules.
4. **Report Card:** Summarize Friction Found → Evidence (session IDs + exact failure pattern) → Concrete Fix Applied or Proposed.
"#,
    },
    BuiltinSkillSpec {
        slug: "skill-architect",
        name: "Skill Architect (Multi-Source Compiler)",
        description: "Compile documentation sites, GitHub repos, local codebases, OpenAPI specs, notebooks, and PDF/DOCX manuals into lean hub-and-spoke skills with code-vs-docs conflict grounding and freshness tracking.",
        triggers: &[
            "compile skill",
            "docs to skill",
            "repo to skill",
            "build skill from",
            "api drift",
            "llms.txt",
            "split bloated skill",
            "package skill",
        ],
        allowed_tools: &[
            "skill_compile",
            "skill_view",
            "skill_manage",
            "skill_eval",
            "zcrawl",
            "zsearch",
            "read_file",
            "code_search",
        ],
        content: r#"# Skill Architect (Multi-Source Compiler)

Turn unfamiliar external libraries, documentation sites, GitHub repositories, OpenAPI specifications, and local PDF/DOCX/notebook manuals into durable, low-token **Hub-and-Spoke Agent Skills** instead of re-scraping every session.

## Three-Stream Grounding Workflow
1. **Compile Once via `skill_compile(action="compile")`:**
   - **Docs URL:** Automatically probes `/llms-full.txt` and `/llms.txt` fast-paths first, falling back to bounded `zcrawl` extraction.
   - **Codebase / GitHub Repo:** Extracts real public APIs, signatures, config schemas, and ground-truth usage examples directly from `tests/` and `examples/`, plus community gotchas.
   - **Local Documents:** Natively extracts `.pdf`, `.ipynb`, `.docx`, `.pptx`, `.xlsx`, `.epub`, and OpenAPI specs without external Python scripts.
2. **Ground Code Truth (`skill_compile(action="check_conflicts")`):**
   - Whenever documentation and implementation disagree, code wins. Flag `[DOCS DRIFT]` / `GhostApi` / `SignatureDrift` findings and verify exact signatures in source code.
3. **Enforce Hub-and-Spoke Modularity (`skill_compile(action="split")`):**
   - Keep `SKILL.md` under ~420 tokens as a concise router with a Reference Routing Map pointing to `references/<topic>.md` spokes loaded on demand via `skill_view(slug, file_path)`.
4. **Ship with Provenance & Evals:**
   - Maintain `sources.json` (ETag / SHA-256 / git HEAD) for incremental `skill_compile(action="sync")` updates and include `evals.json` trigger + verifier contracts checked via `skill_eval(action="run")`.
"#,
    },
    BuiltinSkillSpec {
        slug: "skill-optimizer",
        name: "Skill Optimizer (Validated Text-Space Evolution)",
        description: "Evolve skills and learned memory blocks with SkillOpt discipline: bounded atomic edits, contrastive trace analysis, rejected-edit memory, protected learned blocks, and held-out McNemar/bootstrap validation gates.",
        triggers: &[
            "optimize skill",
            "sleep cycle",
            "evolve skill",
            "skill regression",
            "ab test skill",
            "evalkit",
            "learn from past sessions",
            "consolidate learned rules",
        ],
        allowed_tools: &[
            "skill_eval",
            "skill_view",
            "skill_manage",
            "skill_compile",
            "session_search",
            "memory_tool",
        ],
        content: r#"# Skill Optimizer (Validated Text-Space Evolution)

Treat `SKILL.md` and `<!-- zenko:learned:start -->` memory blocks as trainable text parameters governed by optimization discipline rather than unconstrained prompt rewrites.

## Optimization Discipline
1. **Diagnose Before Editing (`skill_eval(action="health")`):**
   - Inspect 5D observational lift, trigger precision/recall, semantic overlap, code-vs-docs drift, and the **Rejected-Edit Buffer** (`skill_opt_rejected_edits`) so previously failed edits are never repeated.
2. **Contrastive Root-Cause Analysis:**
   - Compare passing vs. failing episodes on recurring tasks to isolate the exact causal decision boundary instead of generalizing from a single failure.
3. **Bounded Atomic Edits (Textual Learning Rate):**
   - Limit each optimization step to at most `3–4` atomic mutations (`add_rule`, `replace_rule`, `delete_rule`, `tune_triggers`, `split_to_reference`).
   - Inside memory docs and user-authored skills, confine automated updates to protected `<!-- zenko:learned:start --> ... <!-- zenko:learned:end -->` blocks.
4. **Evidence Before Adoption (`skill_eval(action="compare")` / `sleep_cycle`):**
   - Run paired A/B evaluation (exact two-sided McNemar test + deterministic paired bootstrap CI + no-regression check) on held-out `valid_select` / `valid_unseen` tasks.
   - Present exact `baseline -> candidate` score deltas and diffs before recommending adoption; roll back regressed skills immediately via `skill_eval(action="rollback_regressed")`.
"#,
    },
    BuiltinSkillSpec {
        slug: "context-navigator",
        name: "Context Filesystem Navigator (`zenko://` L0/L1/L2)",
        description: "Navigate Zenko's unified `zenko://` Context OS cleanly with progressive L0->L1->L2 disclosure, mounted `zenko://resources/` trees, recursive trajectory-backed retrieval, typed 6-category memory lifecycle, and `session_commit` archival.",
        triggers: &[
            "zenko://",
            "mount docs",
            "mount resource",
            "context navigator",
            "context filesystem",
            "session commit",
            "archive session",
            "recursive retrieval",
            "retrieval trajectory",
        ],
        allowed_tools: &["memory_tool", "session_search", "read_file", "glob_find"],
        content: r#"# Context Filesystem Navigator (`zenko://` L0 / L1 / L2)

Manage long-horizon context like a structured filesystem instead of dumping raw files or flat memory blobs into the prompt window.

## Progressive L0 -> L1 -> L2 Discipline
1. **Orient Cheaply First (`manifest` / `browse(tier="l0")`):**
   - Call `memory_tool(action="manifest", scope="zenko://", query="...")` for a token-budgeted overview across all 10 roots (`memories`, `resources`, `skills`, `workflows`, `brain`, `wiki`, `research`, `knowledge`, `sessions`, `host`).
   - Mount external documentation trees or local reference folders once via `memory_tool(action="mount_resource", path="...", slug="...")` to pre-index bottom-up L0 abstracts and L1 overviews into `zenko://resources/<slug>/`.
2. **Recursive Retrieval with Observable Trajectory (`retrieve`):**
   - Use `memory_tool(action="retrieve", query="...", retrieve_mode="deep")` for multi-depth priority-queue descent with `typed_queries`, directory score propagation, and 1-hop/2-hop cross-store relation expansion.
   - Inspect the returned `Trajectory:` and `Pruned:` lines to verify which subtrees were explored before fetching full files.
3. **Escalate to L2 Only on Final Targets:**
   - Open `memory_tool(action="browse", uri="zenko://...", tier="l1")` for structure, and only request `tier="l2"` for the 1–3 exact items you need verbatim.
4. **Typed Memory Lifecycle & Session Commits:**
   - Save durable facts with accurate categories (`profile`, `preference`, `entity`, `event`, `case`, `pattern`): immutable `event` records preserve chronological history, whereas updated `preference`/`profile` rules automatically supersede stale values with `Supersedes` provenance edges.
   - After major milestones or before long context switches, run `memory_tool(action="session_commit", notes=[...])` to archive the turn window under `zenko://sessions/<id>/archives/<n>` and extract durable typed memories automatically.
"#,
    },
    BuiltinSkillSpec {
        slug: "arch-visualizer",
        name: "Architecture Analyzer & Interactive Diagram Studio (`arch_map`)",
        description: "Audit multi-language codebase dependency topology, Tarjan circular dependencies, coupling hotspots, and git blast radius via `arch_map`, and compile 4-gate verified interactive 60/30/10 HTML/SVG diagrams across all 10 Archify diagram families.",
        triggers: &[
            "architecture diagram",
            "draw diagram",
            "visualize codebase",
            "dependency graph",
            "circular dependency",
            "blast radius",
            "sequence diagram",
            "erd",
            "data flow diagram",
            "archify",
        ],
        allowed_tools: &["arch_map", "read_file", "glob_find", "code_search", "project_brain"],
        content: r#"# Architecture Analyzer & Interactive Diagram Studio (`arch_map`)

Never draw architecture diagrams from memory or ship unverified visual artifacts. Ground every component, edge, and metric in real workspace files and pass all 4 Archify pre-delivery gates.

## Four-Stage Grounded Architecture Loop
1. **Diagnose Live Topology (`arch_map(action="analyze")`):**
   - Scan the workspace (or a focused `scope`) to obtain exact subsystem counts, Tarjan SCC circular dependencies, Robert C. Martin coupling/instability hotspots (`fan_in`, `fan_out`, `I`), and Project Brain drift.
   - For PR or refactor risk checks, run `arch_map(action="diff_impact", base_ref="HEAD")` to inspect direct dependents and transitive blast radius before editing.
2. **Choose the Right Diagram Family (`kind`):**
   - Pick from all 10 native families: `architecture`, `workflow`, `sequence`, `data_flow`, `lifecycle`, `erd`, `class`, `tree`, `timeline`, or `waterfall`.
   - For live codebase architecture, omit `diagram_ir` so `arch_map` auto-compiles directly from verified graph edges (`granularity="subsystem"` or `"module"`).
   - For custom explanations (e.g., request sequence, state lifecycle, ERD), pass a concise `diagram_ir` with verified `evidence: [{file, line, symbol}]` and 2–4 `story` walkthrough steps.
3. **Pass All 4 Pre-Delivery Gates (`arch_map(action="validate")`):**
   - Gate 1 (Schema Integrity), Gate 2 (Zero-Overlap Geometric Layout & Crossings), Gate 3 (On-Disk `file:line` Evidence Grounding — blocks ghost files), Gate 4 (Visual Quality).
   - Fix every returned `repair_hint` before rendering.
4. **Deliver Standalone 60/30/10 Interactive HTML+SVG (`arch_map(action="render")`):**
   - Writes an offline interactive artifact (zoom/pan, click-to-inspect source citations, Dark/Light 60/30/10 toggle, guided story playback, SVG/PNG export) to `hub:artifacts/diagrams/<slug>.html` plus a compact Mermaid summary.
   - Keep Project Brain aligned via `arch_map(action="sync_brain")`.
"#,
    },
];

fn spec_to_doc(spec: &BuiltinSkillSpec) -> SkillDoc {
    SkillDoc {
        slug: spec.slug.to_string(),
        name: spec.name.to_string(),
        description: spec.description.to_string(),
        content: spec.content.to_string(),
        enabled: true,
        status: SkillStatus::Active,
        author: SkillAuthor::Builtin,
        source: SkillSource::Builtin,
        triggers: spec.triggers.iter().map(|s| (*s).to_string()).collect(),
        allowed_tools: spec.allowed_tools.iter().map(|s| (*s).to_string()).collect(),
        paths: Vec::new(),
        context_mode: zenko_core::SkillContextMode::Inline,
        token_estimate: (spec.content.len() / 4).max(1),
        subfiles: Vec::new(),
        source_dir: None,
        file_path: None,
    }
}

/// Returns Zenko's compiled-in native skills (0ms, zero filesystem I/O).
pub fn builtin_skills() -> Vec<SkillDoc> {
    BUILTIN_SKILL_SPECS.iter().map(spec_to_doc).collect()
}

/// Looks up a compiled-in built-in skill by slug (case-insensitive).
pub fn find_builtin_skill(slug: &str) -> Option<SkillDoc> {
    let needle = slug.trim();
    BUILTIN_SKILL_SPECS
        .iter()
        .find(|spec| spec.slug.eq_ignore_ascii_case(needle))
        .map(spec_to_doc)
}

fn default_template_slug(filename: &str) -> String {
    filename
        .strip_suffix(".md")
        .unwrap_or(filename)
        .to_ascii_lowercase()
}

fn derive_fallback_triggers(slug: &str, name: &str) -> Vec<String> {
    let mut triggers: Vec<String> = Vec::new();
    let slug_phrase = slug.replace(['-', '_'], " ").trim().to_ascii_lowercase();
    if !slug_phrase.is_empty() {
        triggers.push(slug_phrase.clone());
    }
    let name_phrase = name.trim().to_ascii_lowercase();
    if !name_phrase.is_empty() && name_phrase != slug_phrase {
        triggers.push(name_phrase);
    }
    triggers
}

fn template_to_virtual_doc(tmpl: &zenko_core::DefaultSkillTemplate) -> SkillDoc {
    let slug = default_template_slug(tmpl.filename);
    let mut doc = crate::snapshot::parse_virtual_skill_doc(&slug, tmpl.content, SkillSource::Builtin);
    doc.author = SkillAuthor::Builtin;
    doc.source = SkillSource::Builtin;
    if doc.triggers.is_empty() {
        doc.triggers = derive_fallback_triggers(&doc.slug, &doc.name);
    }
    doc
}

/// Returns Zenko's 25 starter default skill templates as virtual `SkillSource::Builtin` entries
/// (zero disk materialization, zero zombie deletes, auto-upgradable across releases).
pub fn default_template_skills() -> Vec<SkillDoc> {
    let curated_slugs: std::collections::BTreeSet<&str> =
        BUILTIN_SKILL_SPECS.iter().map(|s| s.slug).collect();
    zenko_core::DEFAULT_SKILL_TEMPLATES
        .iter()
        .filter(|tmpl| {
            let slug = default_template_slug(tmpl.filename);
            !zenko_core::SUPERSEDED_SKILL_TEMPLATES
                .iter()
                .any(|(legacy, canonical, _)| {
                    slug == *legacy && curated_slugs.contains(*canonical)
                })
        })
        .map(template_to_virtual_doc)
        .collect()
}

/// Looks up one of the 25 virtual default templates by slug (case-insensitive).
pub fn find_default_template_skill(slug: &str) -> Option<SkillDoc> {
    let needle = slug.trim().to_ascii_lowercase();
    zenko_core::DEFAULT_SKILL_TEMPLATES
        .iter()
        .find(|tmpl| default_template_slug(tmpl.filename) == needle)
        .map(template_to_virtual_doc)
}

/// Returns `true` when a disk file under `~/.zenko/skills/` is an unmodified stock copy of one of
/// the legacy `DEFAULT_SKILL_TEMPLATES` written by an older Zenko version (so it does not starve
/// curated built-ins or starter packs out of Tier-2 `<available_skills>`).
pub fn is_unmodified_default_template(slug: &str, disk_content: &str) -> bool {
    let needle = slug.trim().to_ascii_lowercase();
    zenko_core::DEFAULT_SKILL_TEMPLATES.iter().any(|tmpl| {
        default_template_slug(tmpl.filename) == needle
            && tmpl.content.trim() == disk_content.trim()
    })
}

/// Returns `true` when `slug` belongs to the curated `BUILTIN_SKILL_SPECS` or auto-active starter packs
/// (ranked above legacy `DEFAULT_SKILL_TEMPLATES` in Tier-2 `<available_skills>`).
pub fn is_curated_builtin_or_starter(slug: &str, workspace_dir: &std::path::Path) -> bool {
    find_builtin_skill(slug).is_some()
        || crate::starter_packs::auto_active_starter_skills(workspace_dir)
            .iter()
            .any(|s| s.slug.eq_ignore_ascii_case(slug))
}

/// Looks up ANY virtual built-in skill (curated `BUILTIN_SKILL_SPECS`, starter packs, or
/// virtual `DEFAULT_SKILL_TEMPLATES`).
pub fn find_any_virtual_skill(slug: &str) -> Option<SkillDoc> {
    find_builtin_skill(slug)
        .or_else(|| crate::starter_packs::find_starter_pack_skill(slug))
        .or_else(|| find_default_template_skill(slug))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_skills_have_unique_slugs_and_non_empty_specs() {
        let skills = builtin_skills();
        assert_eq!(skills.len(), 14);
        let mut slugs = std::collections::HashSet::new();
        for s in &skills {
            assert!(slugs.insert(s.slug.as_str()), "duplicate builtin slug {}", s.slug);
            assert!(!s.name.is_empty());
            assert!(!s.description.is_empty());
            assert!(s.content.len() > 200);
            assert!(s.enabled);
            assert_eq!(s.status, SkillStatus::Active);
        }
        for required in [
            "frontend-taste",
            "web-skill-forge",
            "browser-automation-core",
            "browser-qa-dogfood",
            "primary-source-research",
            "last30days-pulse",
            "deep-research-dossier",
            "research-repro-rigor",
            "site-design-extract",
            "skill-doctor",
            "skill-architect",
            "skill-optimizer",
            "context-navigator",
            "arch-visualizer",
        ] {
            assert!(slugs.contains(required), "missing builtin skill {required}");
        }
    }
}
