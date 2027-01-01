<a id="readme-top"></a>

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/hero-dark.jpg">
  <source media="(prefers-color-scheme: light)" srcset="./assets/hero-light.jpg">
  <img alt="Zenko — Autonomous Local-First Rust AI Agent & Orchestrator" src="./assets/hero-dark.jpg" width="100%">
</picture>

<br /><br />

[![Release][release-shield]][release-url]
[![Runtime][runtime-shield]][quickstart-url]
[![Stars][stars-shield]][stars-url]
[![Storage][storage-shield]][architecture-url]
[![License][license-shield]][license-url]

</div>

---

### One native Rust binary. Total local autonomy—zero Node.js, zero Python, zero cloud lock-in.

> *Most AI agent stacks glue together fragile Python environments, Node runtimes, bloated 12,000-token tool catalogs, and opaque cloud proxies just to edit a file or schedule a job. Zenko compiles its multi-agent orchestrator, GBNF-constrained local SLM router, SQLite memory vault, creative/document/data/browser engines, and React WebUI into a single stripped Rust binary built to run 24/7 on your own hardware.*

**Zenko** runs continuously at minimal RAM with `mimalloc`, `rustls` (zero OpenSSL), bounded Tokio workers, and single-file SQLite WAL storage. Its React 19 / Tailwind CSS v4 WebUI embeds directly inside the binary via `rust-embed`, while its native Tauri v2 desktop app, Ratatui TUI, Telegram gateway, Unix IPC, OpenAI-compatible `/v1/*` API, and outbound MCP stdio server serve humans and coding agents alike.

---

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>LLM-Sovereign Orchestration &amp; Local SLMs</h3>
      <p>Orchestrator v2 pairs live cognitive gears, a SQLite Task DAG, and shadow-Git rewind with CRANE-Unified O(1)-stack GBNF tool grammars and <code>tool-lattice</code> hybrid BM25+/TDWA routing—cutting Turn-1 tool schemas 14.6x (12,766 to 874 tokens) and lifting 1.7B local models to 100% (6/6) live task pass rate.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Native Creative, Document, Data &amp; Desktop Engines</h3>
      <p>Pure-Rust domain engines run in-process without external runtimes: <code>ZStudio</code> (exact 3D CSG, fillets, skeletal skinning, glTF 2.0, SVG/raster, darkroom scopes, video &amp; DSP audio), <code>ZCraft</code> (PDF/DOCX/PPTX/XLSX), <code>ZData</code> (SQL analytics &amp; forecasting), <code>ZBrowser</code>, and AT-SPI2 + Set-of-Mark <code>desktop_gui</code>.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Persistent Memory, Skills &amp; 24/7 Autonomy</h3>
      <p>Single-file SQLite WAL + FTS5/RRF/SimHash recall, surgical <code>patch_doc</code> edits with 1-click <code>.history/</code> rollback, Dream consolidation, automatic <code>SKILL.md</code> &amp; workflow distillation, 0-token script cron, bounded Goal Loops with <code>verify_cmd</code>, HMAC webhooks, and Telegram Forum Topic sync.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Single Binary, Zero-Trust Vault &amp; 60/30/10 Studio</h3>
      <p>Ships an embedded WebUI, native Tauri v2 desktop shell with Kitsune tray, and Ratatui setup TUI governed by a strict 60/30/10 theme system. Every API key and token stays encrypted at rest in <code>~/.zenko/vault.enc</code> (<code>ChaCha20-Poly1305</code>, <code>0600</code>) and scrubbed from all logs and exports.</p>
    </td>
  </tr>
</table>

<div align="center">
  <img src="./assets/logo.png" alt="Zenko — Japanese Neo-Traditional Ink and Watercolor Kitsune Emblem" width="240">
  <br />
  <sub>Zenko Kitsune Emblem &middot; Custom Japanese Neo-Traditional Ink &amp; Watercolor Identity</sub>
</div>

---

## Quick Start

### Human Quick Start (30 Seconds)

```sh
# 1. Clone and install build-time WebUI dependencies (zero Node.js at runtime)
git clone https://github.com/aswin402/zenko.git && cd zenko
cd webui && bun install && cd ..

# 2. Build the optimized stripped release binary (embeds webui/dist automatically)
just release

# 3. Run interactive setup and launch the 24/7 daemon + embedded WebUI (http://127.0.0.1:7878)
./target/release/zenko setup
./target/release/zenko web
```

Zenko automatically builds with **[Forge](https://github.com/0xtlt/forge)** (`0xtlt/forge`, shared build store) when available and transparently falls back to `cargo` (`ZENKO_CARGO_DRIVER=auto|forge|cargo`).

> [!TIP]
> Launch the native Tauri v2 desktop app (in-process runtime + Kitsune system tray) with `just desktop` or install its OS launcher with `just desktop-install`. For headless automation, run `./target/release/zenko ask --json "Inspect workspace architecture"`.

### For AI Coding Agents &amp; LLMs

> [!NOTE]
> **Agent Entrypoint:** Before modifying this repository, read [`onpkg.json`](./onpkg.json) (stack &amp; scripts), [`AGENTS.md`](./AGENTS.md) (mandatory engineering &amp; release rules), [`onpkg_docs/rust.md`](./onpkg_docs/rust.md), and [`docs/IMPLEMENTATION_PLAN.md`](./docs/IMPLEMENTATION_PLAN.md).

**One-Line Setup Prompt** *(paste into Claude Code, Antigravity, or Cursor)*:

```text
Inspect onpkg.json and AGENTS.md in this repo, run `just verify` to confirm the WebUI and Rust workspace build and pass tests, then summarize any failing crates or missing local dependencies.
```

**Connect as an MCP Server** *(stdio)*:

```json
{
  "mcpServers": {
    "zenko": {
      "command": "zenko",
      "args": ["mcp"]
    }
  }
}
```

---

## Visual Benchmark Breakdown

Measured on Zenko's 58-tool native catalog (`zenko debug eval-tools --suite local_slm`) on a Ryzen 7 7730U CPU (Q4 GGUF via `llama.cpp`). Across the 40-domain catalog discovery audit, hybrid BM25+ / TDWA routing achieves **38/40 Top-1 (95.0%)**, **100.0% Recall@3**, **0.975 MRR**, **4.56 BitsOverRandom**, and **0 false positives**.

### Turn-1 Tool Wire Token Footprint (58 Registered Tools — Lower is Better)

```text
local_tscg_gbnf          ███                                       874 tok  (14.6x smaller)
local_compact            █████                                   1,657 tok  (7.7x smaller)
main_agent (baseline)    ████████████████████████████████████████ 12,766 tok (1.0x)
```

### Live Local SLM Prompt Budget &amp; Latency (`LFM3-1.7B` Q4 CPU, 6-Case Suite)

```text
compact_tscg_gbnf        ███████████████████████                   20.1k tok · 170.3s · 6/6 pass (63.8% KV cached)
compact_native           ████████████████████████████████████████  34.2k tok · 217.6s · 6/6 pass (66.4% KV cached)
MiniCPM5-1B (compact)    ██████████████                            66.4s · 4/6 pass · 100% first-try valid (70.9% cached)
```

---

## Architecture &amp; Execution Pipeline

```mermaid
flowchart LR
    A["Clients (WebUI · Desktop · TUI · Telegram · MCP · Cron)"] --> B["tool-lattice Frontier &amp; Policy Guard"]
    B --> C["Orchestrator v2 + CRANE GBNF / Cloud Providers"]
    C --> D["Native Engines (ZStudio · ZCraft · ZData · ZBrowser · desktop_gui · LSP)"]
    D --> E[("SQLite WAL Memory &amp; ChaCha20-Poly1305 Vault")]
```

| Stage | Complexity | Strategy |
| :--- | :---: | :--- |
| Pre-Turn Ready-Frontier (`tool-lattice`) | `O(T)` | Hybrid BM25+ (`delta+ = 0.5`), ScaleMCP TDWA vectors, distinguishing-negation anti-patterns, and budget-capped deferred promotion (`< 1 ms`) |
| Constrained Grammar Compilation (`gbnf.rs`) | `O(S)` | Zero-regex JSON Schema to CRANE-Unified `O(1)`-stack GBNF (`LazyXmlToolCall` / `StrictJsonToolCall`) + 1-shot repair micro-retries |
| Tool Scheduling &amp; Policy Guard | `O(1)` | Resource-keyed 3-state parallel scheduler (`Shared` / `Keyed` / `Exclusive`), argv-only execution, and deterministic lifecycle hooks |
| Hybrid Recall &amp; Persistence | `O(log N)` | Single-file SQLite WAL + FTS5/RRF/SimHash memory recall, `.history/` rollback snapshots, and Dream consolidation |

---

## Configuration &amp; Secrets Contract

> [!CAUTION]
> Never commit real API keys, tokens, or credentials to version control. Store provider and gateway secrets in `~/.zenko/vault.enc` (`ChaCha20-Poly1305`, `0600`) via `zenko setup` or inject them via environment variables.

| Environment Variable | Type | Default | Sensitive | Validation / Notes |
| :--- | :---: | :--- | :---: | :--- |
| `ZENKO_CARGO_DRIVER` | `enum` | `auto` | No | Build driver selector: `auto` (prefer Forge, fallback Cargo), `forge`, or `cargo` |
| `ZENKO_BUILD_LLVM` | `bool` (`0`/`1`) | `1` | No | `1` uses Forge `--llvm` on runnable builds for SIMD local ML speed; `0` uses Forge zero-LLVM backend |
| `ZENKO_PRETTY` | `enum` | `auto` | No | Interactive build renderer: `auto` (`scripts/cargo_pretty.py`), `external`, or `0` (raw) |
| `ZENKO_TARGET_MAX_MB` | `integer` | `1500` | No | Maximum `target/` size in MB before `scripts/build.sh` runs `cargo-sweep` |
| `ZENKO_DEBUG_WIRE` | `bool` (`0`/`1`) | `0` | No | Enables raw provider wire trace logging for local/cloud protocol diagnostics |
| `ZENKO_HOOK_PROFILE` | `string` | *(none)* | No | Overrides active deterministic lifecycle hook profile (`PreToolUse` / `PostToolUse`) |
| `ZENKO_DISABLED_HOOKS` | `csv` | *(none)* | No | Comma-separated hook IDs to disable without editing `zenko.toml` |
| `ZENKO_MCP_PROFILE` | `string` | *(none)* | No | Selects an outbound/inbound MCP server profile at CLI startup |
| `ZENKO_MODEL2VEC_PATH` | `path` | *(auto)* | No | Optional local directory for Model2Vec static semantic embedding weights |
| `HF_TOKEN` | `string` | *(none)* | **Yes** | Optional Hugging Face bearer token for downloading gated local voice/STT/GGUF weights |

---

## Deep-Dive Accordion

<details>
<summary><strong>CLI Commands &amp; Workflows</strong></summary>
<br />

| Command | Purpose |
| :--- | :--- |
| `zenko setup` / `zenko doctor` | Interactive Ratatui setup wizard and full runtime/environment diagnostics |
| `zenko web` | Launch the 24/7 daemon, Axum REST/SSE API, and embedded WebUI (`127.0.0.1:7878`) |
| `zenko ask` / `zenko chat` / `zenko attach` | One-shot headless (`--json`/`--stream-json`), terminal REPL, or live session attach |
| `zenko steer` / `zenko queue` / `zenko context` | Mid-flight steering, prompt queueing, and live token/budget inspection |
| `zenko plan approve` / `zenko dag ...` | Approve read-only plans and inspect/mutate the SQLite Task DAG |
| `zenko checkpoints ...` / `zenko undo` | List, diff, rewind, and prune shadow-Git workspace checkpoints |
| `zenko tasks ...` / `zenko agents ...` | Manage background `zenko_task` jobs and isolated `git worktree` subagents |
| `zenko memory ...` / `zenko skills ...` | Search, edit, rollback, and Dream-consolidate memory and `SKILL.md` playbooks |
| `zenko goals ...` / `zenko cron` / `zenko triggers` | 24/7 bounded Goal Loops, 0-token script cron, file watchers, and HMAC webhooks |
| `zenko mcp` / `zenko mcp-client` / `zenko lsp` | Outbound MCP stdio server, universal MCP client, and pooled LSP diagnostics |
| `zenko debug eval-tools --suite local_slm` | Run deterministic tool retrieval audits and live local SLM A/B benchmarks |
| `just verify` / `just build` / `just release` | Full WebUI + workspace check + test verification, debug build, or stripped release |

</details>

<details>
<summary><strong>Workspace Crate Architecture (12 Crates)</strong></summary>
<br />

```text
crates/
├── zenko-core       # Types, config, ChaCha20-Poly1305 vault, registries, themes & constants
├── zenko-memory     # SQLite WAL + FTS5/RRF/SimHash search, prompt snapshots, Dream consolidation
├── zenko-providers  # Streaming OpenRouter, Anthropic, OpenAI, Gemini, MiniMax, Ollama, llama.cpp + GBNF
├── zenko-zcraft     # Pure-Rust native document engine (PDF, DOCX, PPTX, XLSX, Markdown)
├── zenko-zstudio    # Pure-Rust 3D CAD/CSG/glTF, 2D SVG/raster, darkroom scopes, video & DSP audio engine
├── zenko-zdata      # Pure-Rust local data science, SQL analytics, forecasting & BI bridge
├── zenko-tools      # FS/hash-edit, shell, glob, git, web search, AT-SPI2 desktop_gui, LSP, MCP client
├── zenko-runtime    # ReAct loop, Orchestrator v2, tool-lattice router, scheduler, subagents, goals
├── zenko-gateways   # Telegram bot gateway (Forum Topics + draft streaming) & HMAC webhook router
├── zenko-webui      # Axum REST/SSE API, ZStudio project bus & embedded React 19 SPA (rust-embed)
├── zenko-cli        # Single native binary, Ratatui setup TUI, REPL, IPC, eval harness & outbound MCP
└── zenko-desktop    # Native Tauri v2 desktop shell (embedded runtime + Kitsune system tray)
```

*Companion workspace `../zenko-browser` (`zenko-browser-core`, `zenko-browser`, `zenko-webkit`) wires `ZBrowser` via Cargo path dependencies and is synced automatically by `scripts/build.sh`.*

</details>

<details>
<summary><strong>Configuration File Reference (zenko.toml)</strong></summary>
<br />

Copy [`config/zenko.example.toml`](./config/zenko.example.toml) to `~/.zenko/zenko.toml` or generate it interactively with `zenko setup`:

```toml
[general]
data_dir = "~/.zenko"
workspace_dir = "."
log_level = "info"
max_tool_iterations = 24
daily_spend_limit_usd = 5.0

[webui]
enabled = true
bind = "127.0.0.1"
port = 7878
require_auth = true

[provider]
kind = "openrouter"
base_url = "https://openrouter.ai/api/v1"
lead_model = "anthropic/claude-sonnet-4"
fast_model = "google/gemini-2.5-flash"
compaction_model = "google/gemini-2.5-flash"
dream_model = "google/gemini-2.5-flash"
enable_prompt_caching = true
sticky_session_routing = true
temperature = 0.2
max_tokens = 4096

[policy]
mode = "autonomous" # "plan" | "strict" | "balanced" | "autonomous"
shell_timeout_secs = 60
max_output_bytes = 16384
```

</details>

<details>
<summary><strong>Design System (60/30/10 Obsidian Vermilion)</strong></summary>
<br />

Zenko's WebUI, Desktop App, and TUI strictly obey a **60 / 30 / 10** color discipline, with every surface, chart, icon family, font, and Kitsune emblem adapting live inside Theme Studio:

| Role | Share | Token | Default Value | Usage |
| :--- | :---: | :--- | :--- | :--- |
| **Dominant Canvas** | 60% | `--bg` | `#0a0a0b` | Matte obsidian primary workspace backdrop |
| **Secondary Surface** | 30% | `--surface` / `--fg` | `#141417` / `#f5f5f6` | Sidebars, docks, hairline cards, and high-contrast editorial prose |
| **Single Accent** | 10% | `--accent` | `#ea5829` | Active indicators, Kitsune identity highlights, and heatmap ramp |

</details>

<details>
<summary><strong>Documentation, Roadmap &amp; Contributing</strong></summary>
<br />

- [`CHANGELOG.md`](./CHANGELOG.md) — Complete release history through `v0.1.373`
- [`docs/DESIGN.md`](./docs/DESIGN.md) — WebUI Design System &amp; Customization Specification
- [`docs/IMPLEMENTATION_PLAN.md`](./docs/IMPLEMENTATION_PLAN.md) — Rust Systems Architecture
- [`docs/PRD.md`](./docs/PRD.md) — Product Requirements Document
- [`config/zenko.example.toml`](./config/zenko.example.toml) — Example daemon configuration

**Milestones:**
- [x] Single-binary Rust runtime + embedded React 19 WebUI + native Tauri v2 desktop app
- [x] Native `ZStudio` (exact 3D CSG, fillets, glTF 2.0 GPU skinning, 2D/photo/video/audio), `ZCraft`, `ZData`, `ZBrowser`, and `desktop_gui`
- [x] CRANE-Unified GBNF constrained tool calling, ultra-compact local SLM profiles, and `tool-lattice` hybrid routing (`v0.1.366`)
- [ ] Expanded multi-node distributed worker pools and pluggable WASM skill sandboxes

**Contributing:** Fork the repository, create a feature branch (`feat/your-change`), run `just verify` to confirm WebUI compilation, Rust checks, and workspace tests pass with zero warnings, and open a pull request.

</details>

---

<div align="center">

![Rust 2024](https://img.shields.io/badge/Rust_2024-0d090a?style=for-the-badge&logo=rust&logoColor=ff8c42)
![Tokio + Axum](https://img.shields.io/badge/Tokio_%2B_Axum-0d090a?style=for-the-badge&logo=rust&logoColor=ffd07b)
![SQLite WAL](https://img.shields.io/badge/SQLite_WAL-0d090a?style=for-the-badge&logo=sqlite&logoColor=5ee6b0)
![React 19](https://img.shields.io/badge/React_19-0d090a?style=for-the-badge&logo=react&logoColor=78dcff)
![Tailwind CSS v4](https://img.shields.io/badge/Tailwind_v4-0d090a?style=for-the-badge&logo=tailwindcss&logoColor=c482ff)
![Tauri v2](https://img.shields.io/badge/Tauri_v2-0d090a?style=for-the-badge&logo=tauri&logoColor=ff2414)

<br />

<sub>Built with Kurohi craftsmanship &middot; Distributed under the <strong>MIT License</strong> &middot; <a href="#readme-top">Back to top ↑</a></sub>

<br /><br />
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/footer-kurohi-sumie-waves-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="./assets/footer-kurohi-sumie-waves-light.png">
  <img alt="Kurohi Sumi-e Ink & Watercolor Waves Footer" src="./assets/footer-kurohi-sumie-waves-dark.png" width="100%">
</picture>

</div>

<!-- MARKDOWN LINKS & IMAGES -->
[release-shield]: https://img.shields.io/badge/RELEASE-v0.1.373-ff2414?style=for-the-badge&labelColor=0d090a
[release-url]: ./CHANGELOG.md
[runtime-shield]: https://img.shields.io/badge/STACK-RUST_2024_%C2%B7_ZERO_NODE-ff8c42?style=for-the-badge&labelColor=0d090a
[quickstart-url]: #quick-start
[stars-shield]: https://img.shields.io/github/stars/aswin402/zenko?style=for-the-badge&labelColor=0d090a&color=ffd07b
[stars-url]: https://github.com/aswin402/zenko/stargazers
[storage-shield]: https://img.shields.io/badge/STORAGE-SQLITE_WAL_%C2%B7_RUSTLS-5ee6b0?style=for-the-badge&labelColor=0d090a
[architecture-url]: #architecture--execution-pipeline
[license-shield]: https://img.shields.io/badge/LICENSE-MIT-78dcff?style=for-the-badge&labelColor=0d090a
[license-url]: ./LICENSE
