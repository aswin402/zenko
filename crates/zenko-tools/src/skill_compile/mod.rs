//! `skill_compile` — Native Rust Multi-Source Skill Compiler, Hub-and-Spoke Auto-Splitter,
//! Zero-Regex Code-vs-Docs Conflict Detector, and Incremental Freshness Sync Tool.
//!
//! Trait-dispatched (`SkillSourceIngestor`) ingestion across:
//! - Documentation URLs (`/llms-full.txt` & `/llms.txt` fast-path -> bounded Fit Markdown fallback)
//! - GitHub repositories (`README` + releases/issues gotchas)
//! - Local codebases (Three-Stream: public API symbols via `extract_workspace_code_symbols`,
//!   docs/manifests, and ground-truth runnable test/example extraction)
//! - Local structured documents (`.pdf`, `.ipynb`, `.docx`, `.pptx`, `.xlsx`, `.epub`, OpenAPI)
//!
//! Every compiled skill passes `scan_skill_security`, `lint_skill`, and `score_skill_quality`,
//! auto-splits into a `<420`-token Hub `SKILL.md` + `references/*.md` spokes when large, writes
//! `evals.json` + `sources.json`, and honors `[skills].require_approval` (`Draft` by default).

use crate::doc_extract::try_extract_local_document;
use crate::html_md::{html_to_readable_markdown, prune_to_fit_markdown, should_parse_as_html};
use crate::jail::resolve_readable_path_for_session;
use crate::web::{parse_http_url, verify_url_safe};
use crate::zcrawl::llms_txt::probe_llms_txt;
use crate::zsearch::extract::read_capped_bytes;
use async_trait::async_trait;
use chrono::Utc;
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    DEFAULT_WEB_FETCH_USER_AGENT, DOC_EXTRACT_MAX_FILE_BYTES, DOC_EXTRACT_MAX_OUTPUT_CHARS,
    ResourceLockKey, Result, RiskLevel, SKILL_COMPILE_DEFAULT_MAX_PAGES,
    SKILL_COMPILE_MAX_CODE_FILES, SKILL_COMPILE_MAX_PAGES, SKILL_COMPILE_MAX_TEST_EXAMPLES,
    SKILL_EVAL_CONTRACT_FILENAME, SKILL_EVAL_DEFAULT_MIN_PRECISION, SKILL_EVAL_DEFAULT_MIN_RECALL,
    SecretVault, SkillAuthor, SkillCompileAction, SkillEvalContract, SkillSourceEntry,
    SkillSourceKind, SkillSourceManifest, SkillStatus, SkillsConfig, TOOL_SKILL_COMPILE, Tool,
    ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet,
    ToolSpec, ZCRAWL_DEFAULT_FIT_THRESHOLD, ZSEARCH_GITHUB_RAW_BASE, ZSEARCH_MAX_PAGE_BYTES,
    ZSEARCH_PAGE_TIMEOUT_SECS, ZenkoError, compact_preview, sanitize_untrusted_markup,
};
use zenko_memory::{
    CodeSymbolDef, SnapshotManager, detect_skill_code_conflicts, estimate_tokens,
    extract_workspace_code_symbols, lint_skill, plan_hub_and_spoke_split, scan_skill_security,
    score_skill_quality,
};

#[derive(Debug, Clone)]
struct IngestedSourceBundle {
    entry: SkillSourceEntry,
    sections: Vec<(String, String)>,
    extracted_symbols: BTreeMap<String, Vec<CodeSymbolDef>>,
    suggested_triggers: Vec<String>,
    suggested_tools: Vec<String>,
}

/// Declarative trait for modular multi-source skill ingestion (zero imperative ladders).
#[async_trait]
trait SkillSourceIngestor: Send + Sync {
    async fn ingest(&self, cancel: &CancellationToken) -> Result<IngestedSourceBundle>;
}

struct LocalCodebaseIngestor {
    root: PathBuf,
    max_files: usize,
}

#[async_trait]
impl SkillSourceIngestor for LocalCodebaseIngestor {
    async fn ingest(&self, _cancel: &CancellationToken) -> Result<IngestedSourceBundle> {
        let root = self.root.clone();
        let max_files = self.max_files;
        tokio::task::spawn_blocking(move || -> Result<IngestedSourceBundle> {
            if !root.is_dir() {
                return Err(ZenkoError::Tool(format!(
                    "local codebase directory `{}` does not exist",
                    root.display()
                )));
            }
            let syms = extract_workspace_code_symbols(&root, max_files);
            let git_head = read_git_head(&root);
            let mut sections = Vec::new();
            let mut triggers = Vec::new();

            // Stream 2: README + manifest overview
            if let Some((readme_name, readme_body)) = read_first_existing_doc(
                &root,
                &["README.md", "readme.md", "docs/README.md", "AGENTS.md"],
                6_000,
            ) {
                sections.push((
                    format!("Repository Overview ({readme_name})"),
                    readme_body,
                ));
            }

            let manifest_summary = summarize_project_manifests(&root);
            if !manifest_summary.is_empty() {
                sections.push(("Project Configuration & Stack".into(), manifest_summary));
            }

            // Stream 1: Public API surface from zero-regex code symbol scanner
            let mut pub_lines = Vec::new();
            for (name, defs) in &syms {
                if let Some(d) = defs.iter().find(|d| d.is_public) {
                    pub_lines.push(format!(
                        "- `{}` ({}..={} params) — `{}:{}`",
                        name, d.min_params, d.max_params, d.file, d.line
                    ));
                    if triggers.len() < 6 && name.len() >= 5 {
                        triggers.push(name.replace('_', " "));
                    }
                    if pub_lines.len() >= 48 {
                        break;
                    }
                }
            }
            if !pub_lines.is_empty() {
                sections.push((
                    "Verified Public API Surface (Code Truth)".into(),
                    pub_lines.join("\n"),
                ));
            }

            // Stream 1 (C3.2/C3.3): Ground-truth runnable examples from `tests/` & `examples/`
            let examples = extract_test_and_example_snippets(&root, SKILL_COMPILE_MAX_TEST_EXAMPLES);
            if !examples.is_empty() {
                sections.push(("Verified Usage Examples (From Tests & Examples)".into(), examples));
            }

            let entry = SkillSourceEntry {
                kind: SkillSourceKind::LocalCodebase,
                locator: root.display().to_string(),
                etag: None,
                last_modified: None,
                content_sha256: None,
                git_head,
                fetched_at: Utc::now(),
            };
            Ok(IngestedSourceBundle {
                entry,
                sections,
                extracted_symbols: syms,
                suggested_triggers: triggers,
                suggested_tools: vec![
                    "read_file".into(),
                    "code_search".into(),
                    "hash_edit".into(),
                    "shell_exec".into(),
                ],
            })
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("codebase ingest failed: {e}")))?
    }
}

struct LocalDocumentIngestor {
    path: PathBuf,
}

#[async_trait]
impl SkillSourceIngestor for LocalDocumentIngestor {
    async fn ingest(&self, _cancel: &CancellationToken) -> Result<IngestedSourceBundle> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || -> Result<IngestedSourceBundle> {
            let meta = std::fs::metadata(&path).map_err(|e| {
                ZenkoError::Tool(format!("cannot read document `{}`: {e}", path.display()))
            })?;
            if meta.len() > DOC_EXTRACT_MAX_FILE_BYTES {
                return Err(ZenkoError::Tool(format!(
                    "document `{}` exceeds {} byte limit",
                    path.display(),
                    DOC_EXTRACT_MAX_FILE_BYTES
                )));
            }
            let bytes = std::fs::read(&path)?;
            let mut hasher = Sha256::new();
            hasher.update(&bytes);
            let sha = hex::encode(hasher.finalize());

            let (label, md) = match try_extract_local_document(
                &path,
                &bytes,
                DOC_EXTRACT_MAX_OUTPUT_CHARS,
            )? {
                Some(doc) => (doc.format_label.to_string(), doc.markdown),
                None => (
                    "Markdown / Text Document".to_string(),
                    String::from_utf8_lossy(&bytes)
                        .chars()
                        .take(DOC_EXTRACT_MAX_OUTPUT_CHARS)
                        .collect(),
                ),
            };

            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("document");
            let mut sections = split_extracted_doc_into_sections(&md, &format!("{label}: {file_name}"));
            if sections.is_empty() {
                sections.push((format!("{label}: {file_name}"), md));
            }
            let entry = SkillSourceEntry {
                kind: SkillSourceKind::LocalDocument,
                locator: path.display().to_string(),
                etag: None,
                last_modified: None,
                content_sha256: Some(sha),
                git_head: None,
                fetched_at: Utc::now(),
            };
            Ok(IngestedSourceBundle {
                entry,
                sections,
                extracted_symbols: BTreeMap::new(),
                suggested_triggers: vec![file_name.to_ascii_lowercase()],
                suggested_tools: vec!["read_file".into()],
            })
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("document ingest failed: {e}")))?
    }
}

struct DocsUrlIngestor {
    client: Client,
    url: String,
    max_pages: usize,
}

#[async_trait]
impl SkillSourceIngestor for DocsUrlIngestor {
    async fn ingest(&self, cancel: &CancellationToken) -> Result<IngestedSourceBundle> {
        verify_url_safe(&self.url).await?;
        let mut sections = Vec::new();
        let mut etag = None;
        let mut last_modified = None;
        let mut sha = None;

        // Fast-path 1: `/llms-full.txt` or `/llms.txt`
        if let Some(doc) = probe_llms_txt(&self.client, &self.url, true, cancel).await {
            etag = doc.etag.clone();
            last_modified = doc.last_modified.clone();
            let mut hasher = Sha256::new();
            hasher.update(doc.body.as_bytes());
            sha = Some(hex::encode(hasher.finalize()));

            let clean_body = sanitize_untrusted_markup(&doc.body);
            if doc.is_full_bundle {
                sections.extend(split_extracted_doc_into_sections(
                    &clean_body,
                    match doc.title.is_empty() {
                        true => "Documentation (llms-full.txt)",
                        false => doc.title.as_str(),
                    },
                ));
            } else {
                let mut idx_lines = Vec::new();
                for l in doc.links.iter().take(32) {
                    idx_lines.push(format!("- [{}]({}): {}", l.title, l.url, l.description));
                }
                if !idx_lines.is_empty() {
                    sections.push(("Documentation Map (llms.txt)".into(), idx_lines.join("\n")));
                }
                for link in doc.links.iter().take(self.max_pages.min(8)) {
                    if cancel.is_cancelled() {
                        break;
                    }
                    if let Ok((body, _, _)) = fetch_clean_markdown_page(&self.client, &link.url, cancel).await
                        && body.len() >= 120
                    {
                        let title = match link.title.is_empty() {
                            true => link.url.clone(),
                            false => link.title.clone(),
                        };
                        sections.push((title, compact_preview(&body, 4_500)));
                    }
                }
            }
        }

        // Fallback: direct SSRF-safe Fit Markdown page fetch
        if sections.is_empty() {
            let (body, page_etag, page_lm) =
                fetch_clean_markdown_page(&self.client, &self.url, cancel).await?;
            etag = page_etag;
            last_modified = page_lm;
            let mut hasher = Sha256::new();
            hasher.update(body.as_bytes());
            sha = Some(hex::encode(hasher.finalize()));
            sections.extend(split_extracted_doc_into_sections(&body, "Documentation Reference"));
        }

        let host_trigger = parse_http_url(&self.url)
            .map(|p| p.host)
            .unwrap_or_else(|_| "docs".into());
        let entry = SkillSourceEntry {
            kind: SkillSourceKind::DocsUrl,
            locator: self.url.clone(),
            etag,
            last_modified,
            content_sha256: sha,
            git_head: None,
            fetched_at: Utc::now(),
        };
        Ok(IngestedSourceBundle {
            entry,
            sections,
            extracted_symbols: BTreeMap::new(),
            suggested_triggers: vec![host_trigger],
            suggested_tools: vec!["zcrawl".into(), "web_fetch".into()],
        })
    }
}

struct GithubRepoIngestor {
    client: Client,
    repo_slug: String,
}

#[async_trait]
impl SkillSourceIngestor for GithubRepoIngestor {
    async fn ingest(&self, cancel: &CancellationToken) -> Result<IngestedSourceBundle> {
        let normalized = normalize_github_repo_slug(&self.repo_slug).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "invalid `github_repo` `{}` (expected `owner/repo` or `https://github.com/owner/repo`)",
                self.repo_slug
            ))
        })?;
        let mut sections = Vec::new();
        let mut etag = None;
        let mut sha = None;

        // Stream 2: Raw README.md fast-path (main / master)
        for branch in ["main", "master"] {
            let raw_url = format!("{ZSEARCH_GITHUB_RAW_BASE}/{normalized}/{branch}/README.md");
            if let Ok((readme, e, _)) = fetch_clean_markdown_page(&self.client, &raw_url, cancel).await
                && readme.len() >= 100
            {
                etag = e;
                let mut h = Sha256::new();
                h.update(readme.as_bytes());
                sha = Some(hex::encode(h.finalize()));
                sections.extend(split_extracted_doc_into_sections(
                    &readme,
                    &format!("GitHub README ({normalized})"),
                ));
                break;
            }
        }

        // Stream 3: Community & Releases metadata (public GitHub API, bounded & optional)
        let api_url = format!("https://api.github.com/repos/{normalized}/releases?per_page=5");
        if verify_url_safe(&api_url).await.is_ok()
            && let Ok(resp) = self
                .client
                .get(&api_url)
                .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
                .header(reqwest::header::ACCEPT, "application/vnd.github+json")
                .timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS.min(8)))
                .send()
                .await
            && resp.status().is_success()
            && let Ok(bytes) = read_capped_bytes(resp, 128 * 1024).await
            && let Ok(Value::Array(releases)) = serde_json::from_slice::<Value>(&bytes)
        {
            let mut rel_lines = Vec::new();
            for r in releases.iter().take(5) {
                let tag = r.get("tag_name").and_then(Value::as_str).unwrap_or("");
                let name = r.get("name").and_then(Value::as_str).unwrap_or(tag);
                let body = r
                    .get("body")
                    .and_then(Value::as_str)
                    .map(|b| compact_preview(&sanitize_untrusted_markup(b), 220))
                    .unwrap_or_default();
                if !tag.is_empty() {
                    rel_lines.push(format!("- **{tag}** ({name}): {body}"));
                }
            }
            if !rel_lines.is_empty() {
                sections.push(("Recent Releases & Breaking Changes".into(), rel_lines.join("\n")));
            }
        }

        if sections.is_empty() {
            return Err(ZenkoError::Tool(format!(
                "could not fetch README or releases for GitHub repo `{normalized}`"
            )));
        }

        let repo_name = normalized
            .split_once('/')
            .map(|(_, r)| r.to_ascii_lowercase())
            .unwrap_or_else(|| normalized.to_ascii_lowercase());
        let entry = SkillSourceEntry {
            kind: SkillSourceKind::GithubRepo,
            locator: format!("https://github.com/{normalized}"),
            etag,
            last_modified: None,
            content_sha256: sha,
            git_head: None,
            fetched_at: Utc::now(),
        };
        Ok(IngestedSourceBundle {
            entry,
            sections,
            extracted_symbols: BTreeMap::new(),
            suggested_triggers: vec![repo_name, normalized],
            suggested_tools: vec!["zsearch".into(), "web_fetch".into()],
        })
    }
}

pub struct SkillCompileTool {
    client: Client,
    snapshots: Arc<SnapshotManager>,
    vault: Arc<SecretVault>,
    skills_cfg: Arc<RwLock<SkillsConfig>>,
}

impl SkillCompileTool {
    pub fn new(
        fallback_client: Client,
        snapshots: Arc<SnapshotManager>,
        vault: Arc<SecretVault>,
        skills_cfg: Arc<RwLock<SkillsConfig>>,
    ) -> Self {
        let client = crate::web::build_ssrf_safe_http_client().unwrap_or(fallback_client);
        Self {
            client,
            snapshots,
            vault,
            skills_cfg,
        }
    }
}

#[async_trait]
impl Tool for SkillCompileTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Memory
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .and_then(SkillCompileAction::parse);
        match action {
            Some(a) if !a.is_mutating() => ToolConcurrency::Shared,
            _ => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .unwrap_or("compile")
                    .trim()
                    .to_ascii_lowercase();
                ToolConcurrency::Keyed(ResourceLockKey::Skill(slug))
            }
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_SKILL_COMPILE.into(),
            description: "Compile documentation websites (`/llms-full.txt` & `/llms.txt` fast-path), GitHub repositories, local codebases (public APIs + ground-truth test examples), and local structured documents (`.pdf`, `.ipynb`, `.docx`, `.pptx`, `.xlsx`, `.epub`, OpenAPI) into lean Hub-and-Spoke Agent Skills (`SKILL.md` + `references/*.md` + `evals.json` + `sources.json`), check code-vs-docs drift (`check_conflicts`), split oversized monoliths (`split`), and incrementally verify upstream freshness (`sync`).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["compile", "sync", "split", "check_conflicts"],
                        "description": "Operation: `compile` (multi-source -> skill), `sync` (check/refresh `sources.json` freshness), `split` (auto-factor bloated skill into Hub + `references/`), or `check_conflicts` (zero-regex code-vs-docs drift audit)."
                    },
                    "slug": { "type": "string", "description": "Target skill slug (e.g. `axum-routing`, `stripe-openapi`)." },
                    "name": { "type": "string", "description": "Optional human-readable skill title for `compile`." },
                    "description": { "type": "string", "description": "Optional 1-line trigger description for `compile`." },
                    "docs_url": { "type": "string", "description": "Optional documentation site URL (probes `/llms-full.txt` and `/llms.txt` first)." },
                    "github_repo": { "type": "string", "description": "Optional GitHub repo (`owner/repo` or URL) for README + release gotchas ingestion." },
                    "local_path": { "type": "string", "description": "Optional local codebase directory (workspace-relative or jailed path) for Three-Stream API & test-example extraction or `check_conflicts`." },
                    "document_path": { "type": "string", "description": "Optional local structured document (`.pdf`, `.ipynb`, `.docx`, `.pptx`, `.xlsx`, `.epub`, OpenAPI `.json`/`.yaml`)." },
                    "triggers": { "type": "array", "items": { "type": "string" }, "description": "Optional explicit trigger phrases." },
                    "max_pages": { "type": "integer", "description": "Maximum doc pages to fetch when crawling `llms.txt` links (default 16, max 40)." },
                    "dry_run": { "type": "boolean", "description": "Preview compiled/split output or sync status without mutating disk (default false)." }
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
        let action_raw = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action` for `skill_compile`".into()))?;
        let action = SkillCompileAction::parse(action_raw).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "unknown `skill_compile` action `{action_raw}` (expected compile, sync, split, check_conflicts)"
            ))
        })?;
        let cfg = self
            .skills_cfg
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        let snapshots = SnapshotManager::new(self.snapshots.data_dir(), &ctx.workspace_dir)
            .with_hub_dir(self.snapshots.hub_dir());
        let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
        let secrets = self.vault.all_values();

        match action {
            SkillCompileAction::Compile => {
                self.execute_compile(ctx, &snapshots, &cfg, &args, &secrets, dry_run, &cancel)
                    .await
            }
            SkillCompileAction::Sync => {
                self.execute_sync(ctx, &snapshots, &cfg, &args, &cancel).await
            }
            SkillCompileAction::Split => {
                self.execute_split(&snapshots, &cfg, &args, &secrets, dry_run)
            }
            SkillCompileAction::CheckConflicts => {
                self.execute_check_conflicts(ctx, &snapshots, &cfg, &args)
            }
        }
    }
}

impl SkillCompileTool {
    #[allow(clippy::too_many_arguments)]
    async fn execute_compile(
        &self,
        ctx: &ToolContext,
        snapshots: &SnapshotManager,
        cfg: &SkillsConfig,
        args: &Value,
        secrets: &[String],
        dry_run: bool,
        cancel: &CancellationToken,
    ) -> Result<ToolOutput> {
        let slug = args
            .get("slug")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ZenkoError::Tool("`skill_compile(action=\"compile\")` requires `slug`".into()))?;
        let max_pages = args
            .get("max_pages")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(SKILL_COMPILE_DEFAULT_MAX_PAGES)
            .clamp(1, SKILL_COMPILE_MAX_PAGES);

        let mut ingestors: Vec<Box<dyn SkillSourceIngestor>> = Vec::new();
        if let Some(raw_dir) = opt_str(args, "local_path") {
            let resolved = resolve_readable_path_for_session(
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &ctx.data_dir,
                &ctx.session_id,
                raw_dir,
                true,
            )?;
            ingestors.push(Box::new(LocalCodebaseIngestor {
                root: resolved,
                max_files: SKILL_COMPILE_MAX_CODE_FILES,
            }));
        }
        if let Some(raw_doc) = opt_str(args, "document_path") {
            let resolved = resolve_readable_path_for_session(
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &ctx.data_dir,
                &ctx.session_id,
                raw_doc,
                true,
            )?;
            ingestors.push(Box::new(LocalDocumentIngestor { path: resolved }));
        }
        if let Some(docs_url) = opt_str(args, "docs_url") {
            ingestors.push(Box::new(DocsUrlIngestor {
                client: self.client.clone(),
                url: docs_url.to_string(),
                max_pages,
            }));
        }
        if let Some(gh) = opt_str(args, "github_repo") {
            ingestors.push(Box::new(GithubRepoIngestor {
                client: self.client.clone(),
                repo_slug: gh.to_string(),
            }));
        }

        if ingestors.is_empty() {
            return Err(ZenkoError::Tool(
                "`compile` requires at least one source: `docs_url`, `github_repo`, `local_path`, or `document_path`".into(),
            ));
        }

        let mut source_entries = Vec::new();
        let mut all_sections: Vec<(String, String)> = Vec::new();
        let mut code_symbols: BTreeMap<String, Vec<CodeSymbolDef>> = BTreeMap::new();
        let mut triggers: Vec<String> = args
            .get("triggers")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let mut allowed_tools: BTreeSet<String> = BTreeSet::new();

        for ing in ingestors {
            let bundle = ing.ingest(cancel).await?;
            source_entries.push(bundle.entry);
            all_sections.extend(bundle.sections);
            for (k, v) in bundle.extracted_symbols {
                code_symbols.entry(k).or_default().extend(v);
            }
            for t in bundle.suggested_triggers {
                if triggers.len() < 10 && !triggers.iter().any(|e| e.eq_ignore_ascii_case(&t)) {
                    triggers.push(t);
                }
            }
            for tool in bundle.suggested_tools {
                allowed_tools.insert(tool);
            }
        }
        if triggers.is_empty() {
            triggers.push(slug.replace('-', " "));
        }

        let title = opt_str(args, "name")
            .map(String::from)
            .unwrap_or_else(|| title_case_slug(slug));
        let description = opt_str(args, "description")
            .map(String::from)
            .unwrap_or_else(|| {
                format!(
                    "Compiled multi-source procedural skill for {} ({} grounded source(s)).",
                    title,
                    source_entries.len()
                )
            });

        let mut raw_body = format!("# {title}\n\n{description}\n\n");
        for (heading, body) in &all_sections {
            raw_body.push_str(&format!("## {heading}\n\n{}\n\n", body.trim()));
        }

        let allowed_vec: Vec<String> = allowed_tools.into_iter().collect();
        let mut draft_doc = zenko_memory::SkillDoc {
            slug: slug.to_ascii_lowercase(),
            name: title.clone(),
            description: description.clone(),
            content: raw_body.trim().to_string(),
            enabled: !cfg.require_approval,
            status: match cfg.require_approval {
                true => SkillStatus::Draft,
                false => SkillStatus::Active,
            },
            author: SkillAuthor::Agent,
            source: zenko_core::SkillSource::Global,
            triggers: triggers.clone(),
            allowed_tools: allowed_vec.clone(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: estimate_tokens(&raw_body),
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };

        // Cross-stream code-vs-docs conflict grounding (annotate `[DOCS DRIFT]` if any high drift exists).
        let conflict_report = match code_symbols.is_empty() {
            true => None,
            false => {
                let rep = detect_skill_code_conflicts(&draft_doc, &[], &code_symbols);
                if !rep.items.is_empty() {
                    let mut notes = String::from("\n\n## Code-vs-Docs Conflict Notes (Code Truth)\n\n");
                    for item in rep.items.iter().take(12) {
                        notes.push_str(&format!(
                            "- `[DOCS DRIFT · {}]` `{}` ({}): {}\n",
                            item.severity.as_str(),
                            item.symbol,
                            item.kind.as_str(),
                            item.detail
                        ));
                    }
                    draft_doc.content.push_str(&notes);
                    draft_doc.token_estimate = estimate_tokens(&draft_doc.content);
                }
                Some(rep)
            }
        };

        // Auto-split into lean Hub `SKILL.md` + `references/*.md` spokes when oversized.
        let split_plan =
            plan_hub_and_spoke_split(&draft_doc, cfg.opt.auto_split_threshold_tokens, false);
        let final_body = match split_plan.was_split {
            true => split_plan.hub_content.clone(),
            false => draft_doc.content.clone(),
        };
        draft_doc.content = final_body.clone();
        draft_doc.token_estimate = estimate_tokens(&final_body);
        draft_doc.subfiles = split_plan
            .references
            .iter()
            .map(|(p, _)| p.clone())
            .collect();
        draft_doc
            .subfiles
            .push(SKILL_EVAL_CONTRACT_FILENAME.to_string());
        draft_doc
            .subfiles
            .push(zenko_core::SKILL_SOURCES_MANIFEST_FILENAME.to_string());

        // Compound security + quality gate before writing.
        let sec = scan_skill_security(&draft_doc, None);
        if sec.verdict.is_blocked() {
            return Err(ZenkoError::PolicyDenied(format!(
                "compiled skill `{slug}` blocked by security gate ({}/100)",
                sec.score
            )));
        }
        let catalog = snapshots.list_skills_with_config(cfg).unwrap_or_default();
        let lint_findings = lint_skill(&draft_doc, &catalog, None);
        let quality = score_skill_quality(
            &draft_doc,
            &catalog,
            None,
            conflict_report.as_ref(),
            cfg.opt.quality_min_score,
        );

        let eval_contract = SkillEvalContract {
            positive_prompts: triggers
                .iter()
                .take(4)
                .map(|t| format!("Help me work with {t} using {title}"))
                .collect(),
            negative_prompts: vec![
                "What is the weather in Tokyo tomorrow?".into(),
                "Format my grocery shopping list alphabetically.".into(),
            ],
            min_precision: SKILL_EVAL_DEFAULT_MIN_PRECISION,
            min_recall: SKILL_EVAL_DEFAULT_MIN_RECALL,
            tasks: Vec::new(),
        };
        let manifest = SkillSourceManifest {
            schema_version: 1,
            slug: draft_doc.slug.clone(),
            sources: source_entries,
            last_compiled_at: Utc::now(),
            last_synced_at: Some(Utc::now()),
        };

        if !dry_run {
            let exists_global = snapshots.get_global_skill(&draft_doc.slug)?.is_some();
            let exists_builtin =
                zenko_memory::builtin_skills::find_any_virtual_skill(&draft_doc.slug).is_some();
            if exists_global || exists_builtin {
                return Err(ZenkoError::PolicyDenied(format!(
                    "Skill `{}` already exists ({}); pick a distinct `slug` or use `skill_manage(action=\"patch\")` instead of overwriting it with a draft.",
                    draft_doc.slug,
                    match exists_global {
                        true => "global",
                        false => "built-in",
                    }
                )));
            }
            let (saved, _) = snapshots.create_skill_structured(
                &draft_doc.slug,
                Some(&title),
                &description,
                &final_body,
                draft_doc.enabled,
                draft_doc.status,
                SkillAuthor::Agent,
                &triggers,
                &allowed_vec,
                "skill_compile",
                secrets,
                cfg.max_history_snapshots,
            )?;
            for (rel, body) in &split_plan.references {
                let _ = snapshots.write_skill_subfile_with_secrets(
                    &saved.slug,
                    rel,
                    body,
                    secrets,
                )?;
            }
            if let Ok(eval_json) = serde_json::to_string_pretty(&eval_contract) {
                let _ = snapshots.write_skill_subfile_with_secrets(
                    &saved.slug,
                    SKILL_EVAL_CONTRACT_FILENAME,
                    &eval_json,
                    secrets,
                );
            }
            let _ = snapshots.write_skill_source_manifest(&saved.slug, &manifest, secrets);
        }

        let summary = format!(
            "Compiled skill `{}`{} [status={}, hub=~{} tok, split={}, references={}, quality={}/100 ({}), security={}/100, lint_findings={}, conflicts={}]",
            draft_doc.slug,
            match dry_run {
                true => " (dry-run)",
                false => "",
            },
            draft_doc.status.as_str(),
            draft_doc.token_estimate,
            split_plan.was_split,
            split_plan.references.len(),
            quality.total_score,
            quality.grade,
            sec.score,
            lint_findings.len(),
            conflict_report.as_ref().map(|c| c.items.len()).unwrap_or(0)
        );
        let mut out = ToolOutput::ok(summary);
        out.metadata = Some(json!({
            "slug": draft_doc.slug,
            "dry_run": dry_run,
            "status": draft_doc.status.as_str(),
            "hub_tokens": draft_doc.token_estimate,
            "was_split": split_plan.was_split,
            "references": split_plan.references.iter().map(|(p, _)| p).collect::<Vec<_>>(),
            "quality": quality,
            "security": sec,
            "conflicts": conflict_report,
            "manifest": manifest,
        }));
        Ok(out)
    }

    async fn execute_sync(
        &self,
        ctx: &ToolContext,
        snapshots: &SnapshotManager,
        cfg: &SkillsConfig,
        args: &Value,
        cancel: &CancellationToken,
    ) -> Result<ToolOutput> {
        let slug_filter = opt_str(args, "slug").map(|s| s.to_ascii_lowercase());
        let skills = snapshots.list_skills_with_config(cfg)?;
        let targets: Vec<_> = skills
            .into_iter()
            .filter(|s| {
                slug_filter
                    .as_ref()
                    .is_none_or(|want| s.slug.eq_ignore_ascii_case(want))
            })
            .collect();

        let mut report_rows = Vec::new();
        for sk in targets {
            let Some(manifest) = snapshots.read_skill_source_manifest(&sk.slug) else {
                continue;
            };
            let mut changed_sources = Vec::new();
            for src in &manifest.sources {
                if cancel.is_cancelled() {
                    return Err(ZenkoError::Cancelled);
                }
                let stale = match src.kind {
                    SkillSourceKind::LocalCodebase => {
                        let live = read_git_head(Path::new(&src.locator));
                        src.git_head.is_some() && live.is_some() && src.git_head != live
                    }
                    SkillSourceKind::LocalDocument => {
                        let jailed = crate::jail::resolve_readable_path_for_session(
                            &ctx.workspace_dir,
                            &ctx.hub_dir,
                            &ctx.data_dir,
                            &ctx.session_id,
                            &src.locator,
                            true,
                        )
                        .ok()
                        .and_then(|abs| {
                            let artifacts_root =
                                ctx.data_dir.join(zenko_core::ARTIFACTS_DIR_NAME);
                            let root = if abs.starts_with(
                                std::fs::canonicalize(&artifacts_root)
                                    .unwrap_or_else(|_| artifacts_root.clone()),
                            ) {
                                artifacts_root
                            } else if abs.starts_with(
                                std::fs::canonicalize(&ctx.hub_dir)
                                    .unwrap_or_else(|_| ctx.hub_dir.clone()),
                            ) {
                                ctx.hub_dir.clone()
                            } else {
                                ctx.workspace_dir.clone()
                            };
                            crate::jail::read_jailed_string_bounded(
                                &root,
                                &abs,
                                zenko_core::FS_MAX_EDIT_FILE_BYTES,
                                &src.locator,
                            )
                            .ok()
                        });
                        if let (Some(prev), Some(text)) = (&src.content_sha256, jailed) {
                            let mut h = Sha256::new();
                            h.update(text.as_bytes());
                            hex::encode(h.finalize()) != *prev
                        } else {
                            true
                        }
                    }
                    SkillSourceKind::DocsUrl | SkillSourceKind::GithubRepo => {
                        check_remote_source_changed(&self.client, src, cancel).await
                    }
                };
                if stale {
                    changed_sources.push(src.locator.clone());
                }
            }
            report_rows.push(json!({
                "slug": sk.slug,
                "sources_checked": manifest.sources.len(),
                "stale": !changed_sources.is_empty(),
                "changed_sources": changed_sources,
            }));
        }

        let body = match report_rows.is_empty() {
            true => "No compiled skills with `sources.json` manifests found.".into(),
            false => report_rows
                .iter()
                .map(|r| {
                    format!(
                        "- `{}`: {} ({} source(s) checked)",
                        r["slug"].as_str().unwrap_or(""),
                        match r["stale"].as_bool().unwrap_or(false) {
                            true => "STALE — re-run `skill_compile(action=\"compile\")`",
                            false => "fresh",
                        },
                        r["sources_checked"].as_u64().unwrap_or(0)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let mut out = ToolOutput::ok(body);
        out.metadata = Some(json!({ "sync_results": report_rows }));
        Ok(out)
    }

    fn execute_split(
        &self,
        snapshots: &SnapshotManager,
        cfg: &SkillsConfig,
        args: &Value,
        secrets: &[String],
        dry_run: bool,
    ) -> Result<ToolOutput> {
        let slug = opt_str(args, "slug")
            .ok_or_else(|| ZenkoError::Tool("`split` requires `slug`".into()))?;
        let (skill, _) = snapshots.read_skill_with_config(slug, None, cfg)?;
        if skill.source == zenko_core::SkillSource::Builtin {
            return Err(ZenkoError::PolicyDenied(format!(
                "built-in skill `{slug}` cannot be split directly"
            )));
        }
        let plan = plan_hub_and_spoke_split(&skill, cfg.opt.auto_split_threshold_tokens, true);
        if !plan.was_split {
            return Ok(ToolOutput::ok(format!(
                "Skill `{slug}` (~{} tok) does not have >=2 sizable sections to factor into references/.",
                plan.original_tokens
            )));
        }
        if !dry_run {
            let _ = snapshots.patch_skill_guarded(
                &skill.slug,
                &skill.content,
                &plan.hub_content,
                "hub_spoke_split",
                secrets,
                cfg.max_history_snapshots,
                cfg.require_approval && skill.status == SkillStatus::Draft,
            )?;
            for (rel, body) in &plan.references {
                let _ = snapshots.write_skill_subfile_with_secrets(
                    &skill.slug,
                    rel,
                    body,
                    secrets,
                )?;
            }
        }
        let mut out = ToolOutput::ok(format!(
            "Split `{}`{}: ~{} tok -> Hub ~{} tok + {} reference subfile(s) ({}).",
            skill.slug,
            match dry_run {
                true => " (dry-run)",
                false => "",
            },
            plan.original_tokens,
            plan.hub_tokens,
            plan.references.len(),
            plan.references
                .iter()
                .map(|(p, _)| p.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        out.metadata = Some(json!({ "split_plan": plan, "dry_run": dry_run }));
        Ok(out)
    }

    fn execute_check_conflicts(
        &self,
        ctx: &ToolContext,
        snapshots: &SnapshotManager,
        cfg: &SkillsConfig,
        args: &Value,
    ) -> Result<ToolOutput> {
        let target_dir = match opt_str(args, "local_path") {
            Some(raw) => resolve_readable_path_for_session(
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &ctx.data_dir,
                &ctx.session_id,
                raw,
                true,
            )?,
            None => ctx.workspace_dir.clone(),
        };
        let slug_filter = opt_str(args, "slug").map(|s| s.to_ascii_lowercase());
        let skills = snapshots.list_skills_with_config(cfg)?;
        let syms = extract_workspace_code_symbols(&target_dir, SKILL_COMPILE_MAX_CODE_FILES);

        let mut reports = Vec::new();
        for sk in &skills {
            if let Some(ref want) = slug_filter {
                if !sk.slug.eq_ignore_ascii_case(want) {
                    continue;
                }
            } else if sk.source == zenko_core::SkillSource::Builtin {
                continue;
            }
            let mut refs = Vec::new();
            for rel in &sk.subfiles {
                if rel.starts_with("references/")
                    && let Ok((_, Some(body))) = snapshots.read_skill(&sk.slug, Some(rel))
                {
                    refs.push((rel.clone(), body));
                }
            }
            let rep = detect_skill_code_conflicts(sk, &refs, &syms);
            if slug_filter.is_some() || !rep.items.is_empty() {
                reports.push(rep);
            }
        }

        let summary = match reports.iter().all(|r| r.items.is_empty()) {
            true => format!(
                "Zero code-vs-docs conflicts detected across {} workspace symbol(s).",
                syms.len()
            ),
            false => {
                let mut lines = Vec::new();
                for rep in &reports {
                    if rep.items.is_empty() {
                        continue;
                    }
                    lines.push(format!(
                        "Skill `{}` (high={}, medium={}, low={}):",
                        rep.slug, rep.high_count, rep.medium_count, rep.low_count
                    ));
                    for item in rep.items.iter().take(12) {
                        lines.push(format!(
                            "  - [{} · {}] `{}` @ {}: {}",
                            item.severity.as_str(),
                            item.kind.as_str(),
                            item.symbol,
                            item.doc_location,
                            item.detail
                        ));
                    }
                }
                lines.join("\n")
            }
        };
        let mut out = ToolOutput::ok(summary);
        out.metadata = Some(json!({ "conflict_reports": reports }));
        Ok(out)
    }
}

// ─── Helpers (Zero Regex) ────────────────────────────────────────────────────

fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn title_case_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_github_repo_slug(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/').trim_end_matches(".git");
    let stripped = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);
    let mut parts = stripped.split('/').filter(|s| !s.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

fn read_git_head(dir: &Path) -> Option<String> {
    let head = std::fs::read_to_string(dir.join(".git/HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(ref_rel) = trimmed.strip_prefix("ref: ") {
        std::fs::read_to_string(dir.join(".git").join(ref_rel.trim()))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else if !trimmed.is_empty() {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn read_first_existing_doc(
    root: &Path,
    candidates: &[&str],
    max_chars: usize,
) -> Option<(String, String)> {
    for rel in candidates {
        let p = root.join(rel);
        if let Ok(raw) = std::fs::read_to_string(&p)
            && !raw.trim().is_empty()
        {
            return Some(((*rel).to_string(), compact_preview(raw.trim(), max_chars)));
        }
    }
    None
}

fn summarize_project_manifests(root: &Path) -> String {
    let mut lines = Vec::new();
    for (file, label) in zenko_core::REPO_MARKER_FILES {
        let p = root.join(file);
        if p.is_file() {
            lines.push(format!("- `{file}` ({label})"));
        }
    }
    lines.join("\n")
}

fn extract_test_and_example_snippets(root: &Path, max_examples: usize) -> String {
    let mut snippets = Vec::new();
    for sub in ["examples", "tests"] {
        let dir = root.join(sub);
        if !dir.is_dir() {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.filter_map(std::result::Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if snippets.len() >= max_examples {
                break;
            }
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("txt");
            if let Ok(raw) = std::fs::read_to_string(&p) {
                let preview: String = raw.lines().take(28).collect::<Vec<_>>().join("\n");
                if preview.trim().len() >= 40 {
                    let rel = p
                        .strip_prefix(root)
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| entry.file_name().to_string_lossy().into_owned());
                    snippets.push(format!("### `{rel}`\n```{ext}\n{}\n```", preview.trim()));
                }
            }
        }
    }
    snippets.join("\n\n")
}

fn split_extracted_doc_into_sections(md: &str, fallback_title: &str) -> Vec<(String, String)> {
    let (pre, secs) = zenko_memory::parse_h2_sections(md);
    let mut out = Vec::new();
    if !pre.trim().is_empty() && pre.trim().len() >= 40 {
        out.push((fallback_title.to_string(), compact_preview(&pre, 4_500)));
    }
    for (h, b) in secs.into_iter().take(16) {
        if b.trim().len() >= 30 {
            out.push((h, compact_preview(&b, 4_500)));
        }
    }
    out
}

async fn fetch_clean_markdown_page(
    client: &Client,
    url: &str,
    cancel: &CancellationToken,
) -> Result<(String, Option<String>, Option<String>)> {
    let parsed = verify_url_safe(url).await?;
    let req = client
        .get(&parsed.normalized)
        .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
        .timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS));
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
        r = req.send() => r.map_err(|e| ZenkoError::Tool(format!("fetch `{url}` failed: {e}")))?,
    };
    if !resp.status().is_success() {
        return Err(ZenkoError::Tool(format!(
            "fetch `{url}` returned HTTP {}",
            resp.status().as_u16()
        )));
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let lm = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let bytes = read_capped_bytes(resp, ZSEARCH_MAX_PAGE_BYTES)
        .await
        .map_err(|e| ZenkoError::Tool(format!("read `{url}` failed: {e}")))?;
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let md = match should_parse_as_html(ct.as_deref(), &raw) {
        true => {
            let (_, readable) = html_to_readable_markdown(&raw, None, None);
            prune_to_fit_markdown(&readable, ZCRAWL_DEFAULT_FIT_THRESHOLD)
        }
        false => raw,
    };
    Ok((sanitize_untrusted_markup(&md), etag, lm))
}

async fn check_remote_source_changed(
    client: &Client,
    src: &SkillSourceEntry,
    cancel: &CancellationToken,
) -> bool {
    let Ok(parsed) = verify_url_safe(&src.locator).await else {
        return false;
    };
    let mut req = client
        .head(&parsed.normalized)
        .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
        .timeout(Duration::from_secs(6));
    if let Some(ref etag) = src.etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    if let Some(ref lm) = src.last_modified {
        req = req.header(reqwest::header::IF_MODIFIED_SINCE, lm);
    }
    let Ok(resp) = tokio::select!(
        _ = cancel.cancelled() => return false,
        r = req.send() => r,
    ) else {
        return false;
    };
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return false;
    }
    if let (Some(prev), Some(live)) = (
        src.etag.as_deref(),
        resp.headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok()),
    ) {
        return prev != live;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::new_id;

    #[tokio::test]
    async fn compiles_local_codebase_and_openapi_with_evals_sources_and_sync_check() {
        let root = std::env::temp_dir().join(format!("zenko_skcomp_{}", new_id()));
        let ws = root.join("ws");
        let data = root.join("data");
        let hub = root.join("hub");
        std::fs::create_dir_all(ws.join("src")).expect("src");
        std::fs::create_dir_all(ws.join("tests")).expect("tests");
        std::fs::create_dir_all(&data).expect("data");
        std::fs::create_dir_all(&hub).expect("hub");

        std::fs::write(
            ws.join("README.md"),
            "# Acme Ledger\n\n## Architecture\nDeterministic double-entry ledger engine written in Rust.\n",
        )
        .expect("readme");
        std::fs::write(
            ws.join("src/ledger.rs"),
            "pub fn post_journal_entry(account: &str, cents: i64) -> bool { cents != 0 }\n",
        )
        .expect("rs");
        std::fs::write(
            ws.join("tests/basic.rs"),
            "#[test]\nfn posts_entry() {\n    assert!(post_journal_entry(\"cash\", 100));\n}\n",
        )
        .expect("test rs");
        std::fs::write(
            ws.join("openapi.yaml"),
            "openapi: 3.1.0\ninfo:\n  title: Acme Ledger API\n  version: 1.0.0\npaths:\n  /entries:\n    post:\n      summary: Post ledger entry\n",
        )
        .expect("openapi");

        let snaps = Arc::new(SnapshotManager::new(&data, &ws).with_hub_dir(&hub));
        let vault = Arc::new(SecretVault::open(data.join("vault.enc"), data.join("vault.key")));
        let cfg = Arc::new(RwLock::new(SkillsConfig::default()));
        let http = crate::web::build_ssrf_safe_http_client().expect("http");
        let tool = SkillCompileTool::new(http, snaps.clone(), vault, cfg);
        let ctx = ToolContext {
            session_id: "test_sess".into(),
            workspace_dir: ws.clone(),
            data_dir: data.clone(),
            hub_dir: hub.clone(),
            shell_timeout_secs: 10,
            auto_background_after_secs: 0,
            max_output_bytes: 32_768,
            headless_no_wait: true,
            demote_bg: Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        };
        let cancel = CancellationToken::new();

        // 1. Compile local codebase + OpenAPI spec into a draft skill
        let out = tool
            .execute(
                &ctx,
                json!({
                    "action": "compile",
                    "slug": "acme-ledger",
                    "local_path": ".",
                    "document_path": "openapi.yaml"
                }),
                cancel.clone(),
            )
            .await
            .expect("compile ok");
        assert!(!out.is_error);
        assert!(out.content.contains("acme-ledger"));
        assert!(out.content.contains("status=draft"));

        let (doc, _) = snaps
            .read_skill_with_config("acme-ledger", None, &SkillsConfig::default())
            .expect("read compiled");
        assert!(doc.content.contains("post_journal_entry"));
        assert!(doc.content.contains("/entries"));
        assert!(doc.subfiles.iter().any(|s| s == "evals.json"));
        assert!(doc.subfiles.iter().any(|s| s == "sources.json"));

        // 2. Sync reports fresh initially, then stale when openapi.yaml mutates
        let sync1 = tool
            .execute(&ctx, json!({ "action": "sync", "slug": "acme-ledger" }), cancel.clone())
            .await
            .expect("sync1");
        assert!(sync1.content.contains("fresh"));

        std::fs::write(
            ws.join("openapi.yaml"),
            "openapi: 3.1.0\ninfo:\n  title: Acme Ledger API\n  version: 2.0.0\npaths:\n  /entries:\n    post:\n      summary: Post ledger entry v2\n",
        )
        .expect("update openapi");
        let sync2 = tool
            .execute(&ctx, json!({ "action": "sync", "slug": "acme-ledger" }), cancel)
            .await
            .expect("sync2");
        assert!(sync2.content.contains("STALE"));

        let _ = std::fs::remove_dir_all(root);
    }
}
