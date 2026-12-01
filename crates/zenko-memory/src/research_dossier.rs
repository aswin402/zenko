//! Human-Readable Compounding Markdown Dossier Mirror for Zenko's Internal Research Vault.
//!
//! Layout inside `<hub_dir>/research/`:
//! - `index.md`: compact human- & agent-readable catalog of active research topics
//! - `<topic-slug>/DOSSIER.md`: OKF-compatible frontmatter + compiled truth + active/superseded
//!   claims + canonical verified sources table + append-only revision log
//! - `<topic-slug>/.history/<timestamp>.md`: atomic rollback snapshots before updates
//!
//! Guarantees: zero regex, zero `.unwrap()`, secret-redacted atomic writes.

use crate::algorithms::sanitize_memory_text_with_secrets;
use crate::sqlite::SqliteStore;
use chrono::Utc;
use std::path::{Path, PathBuf};
use zenko_core::{
    HUB_SUBDIR_RESEARCH, RESEARCH_VAULT_DOSSIER_FILENAME, RESEARCH_VAULT_HISTORY_DIR,
    RESEARCH_VAULT_INDEX_FILENAME, RESEARCH_VAULT_MAX_HISTORY_SNAPSHOTS,
    RESEARCH_VAULT_MAX_INDEX_TOPICS, RESEARCH_VAULT_MAX_SLUG_CHARS, ResearchClaimStatus,
    ResearchTopicDetail, ResearchTopicRecord, Result, ZenkoError, compact_preview, new_id,
};

const RESEARCH_TRACKING_QUERY_KEYS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "fbclid",
    "gclid",
    "dclid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "si",
    "ref",
    "ref_src",
    "spm",
];

/// Resolves the canonical Research Vault dossier directory (`<hub_dir>/research`).
pub fn resolve_research_vault_root(hub_dir: &Path) -> PathBuf {
    hub_dir.join(HUB_SUBDIR_RESEARCH)
}

/// Normalizes any topic title/slug into strict kebab-case (`a-z`, `0-9`, `-`) with zero traversal.
pub fn sanitize_research_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(RESEARCH_VAULT_MAX_SLUG_CHARS));
    let mut prev_dash = true;
    for ch in raw.trim().chars() {
        if out.len() >= RESEARCH_VAULT_MAX_SLUG_CHARS {
            break;
        }
        match ch {
            'a'..='z' | '0'..='9' => {
                out.push(ch);
                prev_dash = false;
            }
            'A'..='Z' => {
                out.push(ch.to_ascii_lowercase());
                prev_dash = false;
            }
            '-' | '_' | ' ' | '/' | '.' | ':' if !prev_dash => {
                out.push('-');
                prev_dash = true;
            }
            _ => {}
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    match out.is_empty() {
        true => format!("topic-{}", &new_id()[..8]),
        false => out,
    }
}

/// Deterministic byte-level URL canonicalization returning `(canonical_url, domain, path)`.
/// Strips tracking params (`utm_*`, `fbclid`, etc.), `#fragments`, `www.`, and trailing slashes.
pub fn canonicalize_research_url(raw: &str) -> (String, String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new(), "/".to_string());
    }
    let no_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let (scheme, after_scheme) = match no_frag.find("://") {
        Some(pos) => (
            no_frag[..pos].to_ascii_lowercase(),
            &no_frag[pos + 3..],
        ),
        None => ("https".to_string(), no_frag),
    };
    let (authority_and_path, raw_query) = match after_scheme.find('?') {
        Some(pos) => (&after_scheme[..pos], Some(&after_scheme[pos + 1..])),
        None => (after_scheme, None),
    };
    let (raw_host, raw_path) = match authority_and_path.find('/') {
        Some(pos) => (&authority_and_path[..pos], &authority_and_path[pos..]),
        None => (authority_and_path, "/"),
    };
    let host_no_port = raw_host
        .split('@')
        .next_back()
        .unwrap_or(raw_host)
        .to_ascii_lowercase();
    let domain = host_no_port
        .split(':')
        .next()
        .unwrap_or(&host_no_port)
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_string();
    let host_for_url = host_no_port
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_string();

    let clean_path = match raw_path.trim_end_matches('/') {
        "" => "/".to_string(),
        p => p.to_string(),
    };

    let mut kept_params: Vec<String> = raw_query
        .map(|q| {
            q.split('&')
                .filter(|pair| !pair.is_empty())
                .filter(|pair| {
                    let key = pair
                        .split('=')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    !key.is_empty()
                        && !key.starts_with("utm_")
                        && !RESEARCH_TRACKING_QUERY_KEYS.contains(&key.as_str())
                })
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    kept_params.sort();
    kept_params.dedup();

    let path_segment = match clean_path.as_str() {
        "/" => "",
        p => p,
    };
    let canonical = match kept_params.is_empty() {
        true => format!("{scheme}://{host_for_url}{path_segment}"),
        false => format!(
            "{scheme}://{host_for_url}{path_segment}?{}",
            kept_params.join("&")
        ),
    };
    (canonical, domain, clean_path)
}

fn atomic_write_text(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", new_id()));
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        ZenkoError::Storage(format!("failed to atomically replace {}: {e}", path.display()))
    })
}

fn escape_yaml_scalar(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

fn escape_md_cell(raw: &str) -> String {
    raw.replace('|', "\\|").replace(['\r', '\n'], " ")
}

/// Renders an OKF-compatible compounding Markdown dossier for a curated Research Vault topic.
pub fn render_topic_dossier_markdown(detail: &ResearchTopicDetail, secrets: &[String]) -> String {
    let t = &detail.topic;
    let mut out = String::with_capacity(2048);

    out.push_str("---\n");
    out.push_str("type: research_dossier\n");
    out.push_str(&format!("slug: \"{}\"\n", escape_yaml_scalar(&t.slug)));
    out.push_str(&format!("title: \"{}\"\n", escape_yaml_scalar(&t.title)));
    out.push_str(&format!("category: \"{}\"\n", escape_yaml_scalar(&t.category)));
    out.push_str(&format!("volatility: {}\n", t.volatility.as_str()));
    out.push_str(&format!("freshness: {}\n", t.freshness_state.as_str()));
    out.push_str(&format!("pinned: {}\n", t.pinned));
    out.push_str(&format!("value_score: {:.3}\n", t.value_score));
    out.push_str(&format!("revision: {}\n", t.revision_count));
    out.push_str(&format!("verified_at: \"{}\"\n", t.last_verified_at.to_rfc3339()));
    out.push_str(&format!("updated_at: \"{}\"\n", t.updated_at.to_rfc3339()));
    if !t.tags.is_empty() {
        let quoted: Vec<String> = t
            .tags
            .iter()
            .map(|tag| format!("\"{}\"", escape_yaml_scalar(tag)))
            .collect();
        out.push_str(&format!("tags: [{}]\n", quoted.join(", ")));
    }
    if !detail.sources.is_empty() {
        out.push_str("sources:\n");
        for src in detail.sources.iter().take(24) {
            out.push_str(&format!("  - \"{}\"\n", escape_yaml_scalar(&src.canonical_url)));
        }
    }
    out.push_str("---\n\n");

    out.push_str(&format!("# {}\n\n", t.title));
    out.push_str("<!-- compiled_truth -->\n");
    out.push_str(t.summary.trim());
    out.push_str("\n\n");

    let active_claims: Vec<_> = t
        .claims
        .iter()
        .filter(|c| c.status == ResearchClaimStatus::Active)
        .collect();
    let historical_claims: Vec<_> = t
        .claims
        .iter()
        .filter(|c| c.status != ResearchClaimStatus::Active)
        .collect();

    if !active_claims.is_empty() {
        out.push_str("## Verified Claims\n\n");
        for c in active_claims {
            let cites = match c.source_urls.is_empty() {
                true => String::new(),
                false => format!(" ({})", c.source_urls.join(", ")),
            };
            out.push_str(&format!(
                "- [conf={:.2} · verified={}] {}{}\n",
                c.confidence,
                c.verified_at.format("%Y-%m-%d"),
                c.statement.trim(),
                cites
            ));
        }
        out.push('\n');
    }

    if !historical_claims.is_empty() {
        out.push_str("## Superseded & Disputed Claims\n\n");
        for c in historical_claims {
            let note = c
                .superseded_by
                .as_deref()
                .map(|s| format!(" -> {s}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "- [{} · {}] {}{}\n",
                c.status.as_str(),
                c.verified_at.format("%Y-%m-%d"),
                c.statement.trim(),
                note
            ));
        }
        out.push('\n');
    }

    if !detail.sources.is_empty() {
        out.push_str("## Canonical Sources\n\n");
        out.push_str("| Title | URL | Tier | Value | Freshness | Verified |\n");
        out.push_str("|---|---|---|---:|---|---|\n");
        for src in &detail.sources {
            let pin_tag = match src.pinned {
                true => " [pinned]",
                false => "",
            };
            out.push_str(&format!(
                "| {}{} | {} | {} | {:.2} | {} | {} |\n",
                escape_md_cell(&src.title),
                pin_tag,
                escape_md_cell(&src.canonical_url),
                src.source_tier.as_str(),
                src.value_score,
                src.freshness_state.as_str(),
                src.last_verified_at.format("%Y-%m-%d"),
            ));
        }
        out.push('\n');
    }

    if !detail.revisions.is_empty() {
        out.push_str("## Revision Log\n\n");
        for rev in detail.revisions.iter().take(20) {
            out.push_str(&format!(
                "- **r{}** ({} · `{}`): {}\n",
                rev.revision_num,
                rev.created_at.format("%Y-%m-%d %H:%M UTC"),
                rev.trigger,
                rev.delta_summary.trim()
            ));
        }
    }

    sanitize_memory_text_with_secrets(&out, secrets)
}

/// Mirrors a Research Vault topic atomically to `<hub_dir>/research/<slug>/DOSSIER.md`
/// with automatic `.history/` rollback snapshots before overwriting changed content.
pub fn sync_topic_dossier(
    hub_dir: &Path,
    detail: &ResearchTopicDetail,
    secrets: &[String],
) -> Result<String> {
    let slug = sanitize_research_slug(&detail.topic.slug);
    let root = resolve_research_vault_root(hub_dir);
    let topic_dir = root.join(&slug);
    let dossier_path = topic_dir.join(RESEARCH_VAULT_DOSSIER_FILENAME);
    let rendered = render_topic_dossier_markdown(detail, secrets);

    if let Ok(prev) = std::fs::read_to_string(&dossier_path)
        && prev != rendered
    {
        let hist_dir = topic_dir.join(RESEARCH_VAULT_HISTORY_DIR);
        let _ = std::fs::create_dir_all(&hist_dir);
        let snap_name = format!("{}.md", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
        let _ = atomic_write_text(&hist_dir.join(snap_name), &prev);
        prune_history_dir(&hist_dir, RESEARCH_VAULT_MAX_HISTORY_SNAPSHOTS);
    }

    atomic_write_text(&dossier_path, &rendered)?;
    Ok(format!("hub:{HUB_SUBDIR_RESEARCH}/{slug}/{RESEARCH_VAULT_DOSSIER_FILENAME}"))
}

fn prune_history_dir(hist_dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(hist_dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| p.is_file())
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort();
    let drop_n = files.len().saturating_sub(keep);
    for old in files.into_iter().take(drop_n) {
        let _ = std::fs::remove_file(old);
    }
}

/// Removes a topic's dossier directory cleanly when deleted from the Research Vault.
pub fn delete_topic_dossier(hub_dir: &Path, slug: &str) -> Result<()> {
    let clean = sanitize_research_slug(slug);
    let topic_dir = resolve_research_vault_root(hub_dir).join(&clean);
    if topic_dir.is_dir() {
        std::fs::remove_dir_all(&topic_dir)?;
    }
    Ok(())
}

/// Rebuilds `<hub_dir>/research/index.md` atomically from active Research Vault topics.
pub fn rebuild_research_index(hub_dir: &Path, topics: &[ResearchTopicRecord]) -> Result<()> {
    let root = resolve_research_vault_root(hub_dir);
    let index_path = root.join(RESEARCH_VAULT_INDEX_FILENAME);
    let mut out = String::from("# Zenko Research Vault Index\n\n");
    out.push_str(&format!(
        "_Updated {} · {} active topic(s)_\n\n",
        Utc::now().format("%Y-%m-%d %H:%M UTC"),
        topics.len()
    ));
    if topics.is_empty() {
        out.push_str("_No research dossiers stored yet._\n");
    } else {
        out.push_str("| Slug | Title | Volatility | Freshness | Sources | Verified |\n");
        out.push_str("|---|---|---|---|---:|---|\n");
        for t in topics {
            let pin = match t.pinned {
                true => " [pinned]",
                false => "",
            };
            out.push_str(&format!(
                "| [{}]({}/{}) | {}{} | {} | {} ({:.0}%) | {} | {} |\n",
                t.slug,
                t.slug,
                RESEARCH_VAULT_DOSSIER_FILENAME,
                escape_md_cell(&t.title),
                pin,
                t.volatility.as_str(),
                t.freshness_state.as_str(),
                t.freshness_score * 100.0,
                t.source_count,
                t.last_verified_at.format("%Y-%m-%d"),
            ));
        }
    }
    atomic_write_text(&index_path, &out)
}

/// Builds compact Level-0 index lines for Tier-2 `<research_vault_index>` progressive disclosure.
pub fn build_research_vault_index_lines(store: &SqliteStore) -> (usize, Vec<String>) {
    let Ok(topics) = store.list_research_topics(false, false, None, None, RESEARCH_VAULT_MAX_INDEX_TOPICS) else {
        return (0, Vec::new());
    };
    let count = topics.len();
    let now = Utc::now();
    let lines = topics
        .into_iter()
        .map(|t| {
            let age_days = (now - t.last_verified_at).num_days().max(0);
            let age_label = match age_days {
                0 => "today".to_string(),
                1 => "1d ago".to_string(),
                d => format!("{d}d ago"),
            };
            let pin = match t.pinned {
                true => " · pinned",
                false => "",
            };
            format!(
                "- `{}` — {} [{} · {} · {}{} · {} url(s)]: {}",
                t.slug,
                t.title,
                t.volatility.as_str(),
                t.freshness_state.as_str(),
                age_label,
                pin,
                t.source_count,
                compact_preview(&t.summary, 110)
            )
        })
        .collect();
    (count, lines)
}

/// Pure zero-regex Level-0 index scanner reading `<hub_dir>/research/*/DOSSIER.md` frontmatter
/// for `SnapshotManager` Tier-2 `<research_vault_index>` without coupling `SnapshotManager` to SQLite.
pub fn build_research_vault_index_from_hub(hub_dir: &Path) -> (usize, Vec<String>) {
    let root = resolve_research_vault_root(hub_dir);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return (0, Vec::new());
    };
    let now = Utc::now();
    let mut items: Vec<(bool, String, String)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let dossier = path.join(RESEARCH_VAULT_DOSSIER_FILENAME);
        let Ok(raw) = std::fs::read_to_string(&dossier) else {
            continue;
        };
        if let Some((pinned, updated_key, line)) = parse_dossier_index_line(&raw, now) {
            items.push((pinned, updated_key, line));
        }
    }

    let total = items.len();
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let lines = items
        .into_iter()
        .take(RESEARCH_VAULT_MAX_INDEX_TOPICS)
        .map(|(_, _, line)| line)
        .collect();
    (total, lines)
}

fn unquote_fm_value(raw: &str) -> String {
    let t = raw.trim();
    match (t.starts_with('"'), t.ends_with('"')) {
        (true, true) if t.len() >= 2 => t[1..t.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\"),
        _ => t.to_string(),
    }
}

fn parse_dossier_index_line(raw: &str, now: chrono::DateTime<Utc>) -> Option<(bool, String, String)> {
    let mut lines = raw.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut slug = String::new();
    let mut title = String::new();
    let mut volatility = zenko_core::ResearchVolatility::FastMoving;
    let mut pinned = false;
    let mut verified_at = now;
    let mut updated_key = String::new();
    let mut source_count = 0usize;
    let mut in_sources = false;

    for line in lines.by_ref() {
        let t = line.trim();
        if t == "---" {
            break;
        }
        if in_sources {
            if t.starts_with("- ") {
                source_count += 1;
                continue;
            }
            in_sources = false;
        }
        if let Some((k, v)) = t.split_once(':') {
            let key = k.trim();
            let val = unquote_fm_value(v);
            match key {
                "slug" => slug = val,
                "title" => title = val,
                "volatility" => {
                    if let Some(vol) = zenko_core::ResearchVolatility::parse(&val) {
                        volatility = vol;
                    }
                }
                "pinned" => pinned = val.eq_ignore_ascii_case("true"),
                "verified_at" => {
                    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&val) {
                        verified_at = dt.with_timezone(&Utc);
                    }
                }
                "updated_at" => updated_key = val,
                "sources" => in_sources = true,
                _ => {}
            }
        }
    }
    if slug.is_empty() || title.is_empty() {
        return None;
    }
    let (_, freshness_state) = zenko_core::compute_research_freshness(verified_at, now, volatility);
    let age_days = (now - verified_at).num_days().max(0);
    let age_label = match age_days {
        0 => "today".to_string(),
        1 => "1d ago".to_string(),
        d => format!("{d}d ago"),
    };
    let pin_tag = match pinned {
        true => " · pinned",
        false => "",
    };
    let line = format!(
        "- `{slug}` — {title} [{} · {} · {age_label}{pin_tag} · {source_count} url(s)]",
        volatility.as_str(),
        freshness_state.as_str(),
    );
    Some((pinned, updated_key, line))
}
