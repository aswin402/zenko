//! OpenViking-inspired `zenko://resources/` Bottom-Up L0/L1 DAG Indexer (`SemanticProcessor`)
//! and Incremental `session_commit` Archival & Typed Memory Extractor (zero regex, pure Rust).

use crate::algorithms::{extract_searchable_event_text, sanitize_memory_text_with_secrets};
use crate::context_tiers::{synthesize_l0_abstract, synthesize_l1_overview};
use crate::episode::{EpisodeTurnInput, format_episodes_overview, segment_turns_by_surprise};
use crate::sqlite::SqliteStore;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use zenko_core::{
    CONTEXT_RESOURCE_MAX_FILE_BYTES, CONTEXT_RESOURCE_MAX_FILES, CONTEXT_TIER_CACHE_MAX_DEPTH,
    CONTEXT_URI_SCHEME, ContextRelationKind, EventRole, MemoryDedupVerdict,
    MountedResourceRecord, Result, SESSION_COMMIT_MAX_EVENTS, SessionCommitReport, ZenkoError,
    compact_preview,
};

const RESOURCE_SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".next",
    "__pycache__",
    ".venv",
    "vendor",
];

const RESOURCE_TEXT_EXTS: &[&str] = &[
    "md", "markdown", "txt", "rst", "adoc", "rs", "ts", "tsx", "js", "jsx", "py", "go", "java",
    "kt", "c", "h", "cpp", "hpp", "cs", "rb", "php", "swift", "toml", "yaml", "yml", "json",
    "sql", "sh", "bash", "zsh", "html", "css", "scss", "xml", "graphql", "proto", "dockerfile",
];

pub fn sanitize_resource_slug(raw: &str) -> Result<String> {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if matches!(ch, '-' | '_' | ' ' | '.' | '/') && !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let clean = out.trim_matches('-').chars().take(48).collect::<String>();
    if clean.is_empty() {
        return Err(ZenkoError::Tool(
            "resource slug must contain at least one alphanumeric character".into(),
        ));
    }
    Ok(clean)
}

/// Mounts a local file or directory tree under `zenko://resources/<slug>/...` and computes
/// bottom-up persisted L0 abstracts & L1 overviews for every leaf and ancestor directory
/// inside SQLite `context_tier_cache` (OpenViking `SemanticProcessor` DAG pattern).
pub fn mount_resource_tree(
    store: &SqliteStore,
    slug: &str,
    title_opt: Option<&str>,
    source_path: &Path,
    max_files: usize,
    known_secrets: &[String],
) -> Result<MountedResourceRecord> {
    let clean_slug = sanitize_resource_slug(slug)?;
    if !source_path.exists() {
        return Err(ZenkoError::NotFound(format!(
            "resource source path `{}` does not exist",
            source_path.display()
        )));
    }
    let canon_root = std::fs::canonicalize(source_path)?;
    let cap = max_files.clamp(1, CONTEXT_RESOURCE_MAX_FILES);
    let root_uri = format!("{CONTEXT_URI_SCHEME}resources/{clean_slug}");
    let _ = store.delete_context_tier_subtree(&root_uri);

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let kind = match canon_root.is_dir() {
        true => {
            collect_resource_files(&canon_root, &canon_root, 0, cap, &mut files);
            "directory"
        }
        false => {
            let fname = canon_root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("document.txt")
                .to_string();
            files.push((fname, canon_root.clone()));
            "file"
        }
    };

    let mut total_bytes: u64 = 0;
    // Map `dir_rel -> Vec<(child_uri, child_title, child_l0, is_dir)>` for bottom-up aggregation.
    let mut dir_children: BTreeMap<String, Vec<(String, String, String, bool)>> = BTreeMap::new();
    dir_children.entry(String::new()).or_default();

    for (rel_path, abs_path) in &files {
        let Ok(meta) = std::fs::metadata(abs_path) else {
            continue;
        };
        if meta.len() as usize > CONTEXT_RESOURCE_MAX_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(abs_path) else {
            continue;
        };
        // Skip binary files containing NUL bytes.
        if bytes.iter().take(1024).any(|&b| b == 0) {
            continue;
        }
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        let mut h = Sha256::new();
        h.update(&bytes);
        let sha = hex::encode(h.finalize());
        let raw_text = String::from_utf8_lossy(&bytes);
        let clean_text = sanitize_memory_text_with_secrets(&raw_text, known_secrets);

        let uri = format!("{root_uri}/{rel_path}");
        let (parent_rel, file_title) = match rel_path.rsplit_once('/') {
            Some((dir, name)) => (dir.to_string(), name.to_string()),
            None => (String::new(), rel_path.clone()),
        };
        let parent_uri = match parent_rel.is_empty() {
            true => root_uri.clone(),
            false => format!("{root_uri}/{parent_rel}"),
        };

        let heading_opt = extract_doc_heading(&clean_text);
        let leaf_label = match heading_opt.as_deref() {
            Some(h) if !h.eq_ignore_ascii_case(&file_title) => format!("{file_title} — {h}"),
            _ => file_title.clone(),
        };
        let raw_l0 = synthesize_l0_abstract(&leaf_label, &clean_text, 0);
        let l0 = match heading_opt.as_deref() {
            Some(h) if !raw_l0.to_ascii_lowercase().contains(&h.to_ascii_lowercase()) => {
                compact_preview(&format!("{h}: {raw_l0}"), 340)
            }
            _ => raw_l0,
        };
        let l1 = synthesize_l1_overview(&leaf_label, &clean_text, &[], &[]);
        store.upsert_context_tier_node(
            &uri,
            &parent_uri,
            "resources",
            &file_title,
            false,
            &sha,
            &l0,
            &l1,
            0,
        )?;

        // Register leaf under its parent directory and ensure every intermediate directory exists.
        dir_children
            .entry(parent_rel.clone())
            .or_default()
            .push((uri, file_title, l0, false));
        let mut anc = parent_rel;
        while !anc.is_empty() {
            let parent_of_anc = anc
                .rsplit_once('/')
                .map(|(p, _)| p.to_string())
                .unwrap_or_default();
            dir_children.entry(parent_of_anc.clone()).or_default();
            anc = parent_of_anc;
        }
    }

    // Bottom-up DAG pass: sort directories deepest-first so each parent summarizes its children's L0s!
    let mut dirs_by_depth: Vec<String> = dir_children.keys().cloned().collect();
    dirs_by_depth.sort_by(|a, b| {
        let da = match a.is_empty() {
            true => 0usize,
            false => a.split('/').count(),
        };
        let db = match b.is_empty() {
            true => 0usize,
            false => b.split('/').count(),
        };
        db.cmp(&da).then_with(|| a.cmp(b))
    });

    let display_title = title_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            canon_root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&clean_slug)
                .to_string()
        });

    let mut root_l0 = format!("{display_title} ({} files)", files.len());
    let mut root_l1 = String::new();

    for dir_rel in dirs_by_depth {
        let children = dir_children.get(&dir_rel).cloned().unwrap_or_default();
        let dir_uri = match dir_rel.is_empty() {
            true => root_uri.clone(),
            false => format!("{root_uri}/{dir_rel}"),
        };
        let (parent_rel, dir_title) = match dir_rel.is_empty() {
            true => (None, display_title.clone()),
            false => match dir_rel.rsplit_once('/') {
                Some((p, name)) => (Some(p.to_string()), name.to_string()),
                None => (Some(String::new()), dir_rel.clone()),
            },
        };
        let parent_uri = match &parent_rel {
            None => format!("{CONTEXT_URI_SCHEME}resources"),
            Some(p) if p.is_empty() => root_uri.clone(),
            Some(p) => format!("{root_uri}/{p}"),
        };

        let mut overview_lines = Vec::new();
        let mut topic_snippets = Vec::new();
        for (c_uri, c_title, c_l0, c_is_dir) in children.iter().take(24) {
            let kind_tag = match c_is_dir {
                true => "dir",
                false => "file",
            };
            overview_lines.push(format!(
                "- [{kind_tag}] `{c_title}` ({c_uri}): {}",
                compact_preview(c_l0, 120)
            ));
            if topic_snippets.len() < 5 {
                topic_snippets.push(format!("{c_title}: {}", compact_preview(c_l0, 56)));
            }
        }
        let l0 = compact_preview(
            &format!(
                "{dir_title} ({} items): {}",
                children.len(),
                topic_snippets.join(" · ")
            ),
            340,
        );
        let l1 = format!(
            "# {dir_title}\n\n{l0}\n\n## Contents ({} entries)\n{}",
            children.len(),
            overview_lines.join("\n")
        );
        let mut h = Sha256::new();
        h.update(l1.as_bytes());
        let sha = hex::encode(h.finalize());

        store.upsert_context_tier_node(
            &dir_uri,
            &parent_uri,
            "resources",
            &dir_title,
            true,
            &sha,
            &l0,
            &l1,
            children.len(),
        )?;

        if let Some(p_rel) = parent_rel {
            let entry_list = dir_children.entry(p_rel).or_default();
            if !entry_list.iter().any(|(u, _, _, _)| u == &dir_uri) {
                entry_list.push((dir_uri, dir_title, l0, true));
            }
        } else {
            root_l0 = l0;
            root_l1 = l1;
        }
    }

    store.upsert_mounted_resource(
        &clean_slug,
        &display_title,
        &canon_root.display().to_string(),
        kind,
        files.len(),
        total_bytes,
        &root_l0,
        &root_l1,
    )
}

fn collect_resource_files(
    root: &Path,
    dir: &Path,
    depth: usize,
    cap: usize,
    out: &mut Vec<(String, PathBuf)>,
) {
    if out.len() >= cap || depth > CONTEXT_TIER_CACHE_MAX_DEPTH {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.filter_map(std::result::Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= cap {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name.starts_with('.') || RESOURCE_SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_resource_files(root, &path, depth + 1, cap, out);
        } else if is_indexable_resource_file(&path) {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or(name);
            out.push((rel, path));
        }
    }
}

fn extract_doc_heading(text: &str) -> Option<String> {
    for line in text.lines().take(20) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("# ") {
            let clean = rest.trim().trim_end_matches('#').trim();
            if !clean.is_empty() {
                return Some(compact_preview(clean, 80));
            }
        }
    }
    None
}

fn is_indexable_resource_file(path: &Path) -> bool {
    let fname_low = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        fname_low.as_str(),
        "readme" | "license" | "makefile" | "justfile" | "dockerfile"
    ) {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            RESOURCE_TEXT_EXTS
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(ext))
        })
}

/// Declarative zero-LLM session commit & incremental typed-memory extractor (OpenViking
/// `session.commit()` analogue): archives the recent session window into
/// `zenko://sessions/<id>/archives/<n>` with persisted L0/L1 summaries and immediately extracts
/// durable preferences, decisions, and milestone events via `MEMORY_CATEGORY_POLICY_TABLE`.
pub fn commit_session_window(
    store: &SqliteStore,
    session_id: &str,
    scope: &str,
    explicit_notes: &[String],
    known_secrets: &[String],
) -> Result<SessionCommitReport> {
    let events = store.get_active_branch(session_id)?;
    let tail: Vec<_> = events
        .iter()
        .rev()
        .take(SESSION_COMMIT_MAX_EVENTS)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    let mut transcript_lines = Vec::new();
    let mut user_highlights = Vec::new();
    let mut candidate_memories: Vec<(&'static str, String, String)> = Vec::new();
    let mut episode_turns: Vec<EpisodeTurnInput> = Vec::new();

    for (turn_idx, ev) in tail.iter().enumerate() {
        let extracted = extract_searchable_event_text(ev.role, ev.kind, &ev.content_json);
        let raw = extracted.trim();
        if raw.is_empty() {
            continue;
        }
        let clean = sanitize_memory_text_with_secrets(raw, known_secrets);
        let is_tool_call = matches!(ev.kind, zenko_core::EventKind::ToolCall);
        let is_error = matches!(ev.kind, zenko_core::EventKind::ToolResult)
            && ev
                .content_json
                .get("is_error")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
        episode_turns.push(EpisodeTurnInput {
            turn_index: turn_idx,
            role: ev.role.as_str().to_string(),
            text: clean.clone(),
            is_tool_call,
            is_error,
        });
        match ev.role {
            EventRole::User => {
                transcript_lines.push(format!("[USER] {}", compact_preview(&clean, 360)));
                user_highlights.push(compact_preview(&clean, 100));
                if let Some((cat, title)) = classify_durable_user_signal(&clean) {
                    candidate_memories.push((cat, title, compact_preview(&clean, 400)));
                }
            }
            EventRole::Assistant => {
                transcript_lines.push(format!("[ASSISTANT] {}", compact_preview(&clean, 360)));
            }
            _ => {}
        }
    }

    for note in explicit_notes {
        let clean = sanitize_memory_text_with_secrets(note.trim(), known_secrets);
        if clean.len() >= 12 {
            let (cat, title) = classify_durable_user_signal(&clean)
                .unwrap_or(("event", compact_preview(&clean, 72)));
            candidate_memories.push((cat, title, clean));
        }
    }

    let body = match transcript_lines.is_empty() {
        true => "(empty session window)".to_string(),
        false => transcript_lines.join("\n"),
    };
    let l0 = compact_preview(
        &format!(
            "Session `{session_id}` archive ({} msgs): {}",
            transcript_lines.len(),
            user_highlights
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ")
        ),
        340,
    );
    let episodes = segment_turns_by_surprise(&episode_turns);
    let episode_block = format_episodes_overview(&episodes);
    let base_l1 = synthesize_l1_overview(&format!("Session Archive {session_id}"), &body, &[], &[]);
    let l1 = match episode_block.is_empty() {
        true => base_l1,
        false => format!("{base_l1}\n\n{episode_block}"),
    };

    let mut extracted_ids = Vec::new();
    let mut seen_titles = BTreeSet::new();
    let mut created = 0usize;
    let mut merged = 0usize;
    let mut superseded = 0usize;

    for (cat, title, content) in candidate_memories.into_iter().take(6) {
        if !seen_titles.insert(title.to_ascii_lowercase()) {
            continue;
        }
        if let Ok(res) = store.upsert_memory_dedup_with_secrets(
            scope,
            cat,
            &title,
            &content,
            1.15,
            Some(session_id),
            None,
            true,
            known_secrets,
        ) {
            extracted_ids.push(res.entry.id.clone());
            match res.verdict {
                MemoryDedupVerdict::Create => created += 1,
                MemoryDedupVerdict::Merge => merged += 1,
                MemoryDedupVerdict::Supersede => superseded += 1,
                MemoryDedupVerdict::Skip => {}
            }
        }
    }

    let archive = store.insert_session_archive(
        session_id,
        transcript_lines.len(),
        &l0,
        &l1,
        &body,
        &extracted_ids,
    )?;
    let archive_uri = format!(
        "{CONTEXT_URI_SCHEME}sessions/{session_id}/archives/{}",
        archive.archive_index
    );
    let parent_uri = format!("{CONTEXT_URI_SCHEME}sessions/{session_id}/archives");
    let mut h = Sha256::new();
    h.update(body.as_bytes());
    let sha = hex::encode(h.finalize());
    let _ = store.upsert_context_tier_node(
        &archive_uri,
        &parent_uri,
        "sessions",
        &format!("Archive #{}", archive.archive_index),
        false,
        &sha,
        &l0,
        &l1,
        0,
    );
    for mem_id in &extracted_ids {
        let _ = store.upsert_context_relation(
            &format!("{CONTEXT_URI_SCHEME}memories/{mem_id}"),
            &archive_uri,
            ContextRelationKind::DerivedFrom,
            "Extracted incrementally during session_commit",
            None,
        );
    }

    Ok(SessionCommitReport {
        session_id: session_id.to_string(),
        archive_uri,
        archive_index: archive.archive_index,
        events_archived: transcript_lines.len(),
        memories_created: created,
        memories_merged: merged,
        memories_superseded: superseded,
        l0_abstract: l0,
    })
}

/// Declarative signal matcher classifying explicit durable user instructions into OpenViking
/// memory categories without ad-hoc regexes.
fn classify_durable_user_signal(text: &str) -> Option<(&'static str, String)> {
    const CATEGORY_CUES: &[(&str, &[&str])] = &[
        (
            "preference",
            &[
                "always use",
                "never use",
                "i prefer",
                "from now on",
                "don't use",
                "stop using",
                "instead of",
            ],
        ),
        (
            "profile",
            &["my name is", "i am a ", "my role is", "my stack is"],
        ),
        (
            "event",
            &["we migrated", "we shipped", "we switched to", "released v"],
        ),
    ];
    let low = text.to_ascii_lowercase();
    for (cat, cues) in CATEGORY_CUES {
        if cues.iter().any(|c| low.contains(c)) {
            let first_line = text
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or(text);
            return Some((*cat, compact_preview(first_line, 72)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::new_id;

    #[test]
    fn mounts_resource_tree_with_bottom_up_l0_l1_tier_cache() {
        let root = std::env::temp_dir().join(format!("zenko_res_test_{}", new_id()));
        let docs = root.join("docs");
        let sub = docs.join("guides");
        std::fs::create_dir_all(&sub).expect("sub");
        std::fs::write(
            docs.join("README.md"),
            "# Auth SDK\nToken-based authentication library for Rust services.\n",
        )
        .expect("readme");
        std::fs::write(
            sub.join("oauth.md"),
            "# OAuth2 PKCE\n## Flow\nExchange authorization code with S256 verifier.\n",
        )
        .expect("oauth");

        let store = SqliteStore::open(root.join("zenko.db")).expect("db");
        let mounted = mount_resource_tree(&store, "auth-sdk", None, &docs, 32, &[]).expect("mount");
        assert_eq!(mounted.slug, "auth-sdk");
        assert_eq!(mounted.file_count, 2);

        let root_node = store
            .get_context_tier_node("zenko://resources/auth-sdk")
            .expect("get root")
            .expect("root cached");
        assert!(root_node.is_dir);
        assert!(root_node.l1_overview.contains("guides"));

        let sub_node = store
            .get_context_tier_node("zenko://resources/auth-sdk/guides")
            .expect("get sub")
            .expect("sub cached");
        assert!(sub_node.is_dir);
        assert!(sub_node.l0_abstract.contains("oauth.md"));

        let leaf = store
            .get_context_tier_node("zenko://resources/auth-sdk/guides/oauth.md")
            .expect("get leaf")
            .expect("leaf cached");
        assert!(!leaf.is_dir);
        assert!(leaf.l0_abstract.contains("OAuth2 PKCE"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn typed_memory_policies_preserve_immutable_events_and_supersede_preferences() {
        let root = std::env::temp_dir().join(format!("zenko_memcat_{}", new_id()));
        std::fs::create_dir_all(&root).expect("root");
        let store = SqliteStore::open(root.join("zenko.db")).expect("db");

        // 1. Chronological `event` is immutable: a second related event creates a new entry instead of overwriting
        let ev1 = store
            .upsert_memory_dedup(
                "global",
                "event",
                "Release Milestone",
                "Shipped v0.1.129 SkillOpt release cleanly.",
                1.0,
                None,
                None,
                true,
            )
            .expect("ev1");
        let ev2 = store
            .upsert_memory_dedup(
                "global",
                "event",
                "Release Milestone",
                "Shipped v0.1.130 OpenViking Context OS cleanly.",
                1.0,
                None,
                None,
                true,
            )
            .expect("ev2");
        assert_eq!(ev1.verdict, MemoryDedupVerdict::Create);
        assert_eq!(ev2.verdict, MemoryDedupVerdict::Create);
        assert_ne!(ev1.entry.id, ev2.entry.id);

        // 2. `preference` with same topic or contradiction supersedes prior entry & records Supersedes edge
        let pref1 = store
            .upsert_memory_dedup(
                "global",
                "preference",
                "Package Manager",
                "Use npm for frontend builds.",
                1.0,
                None,
                None,
                true,
            )
            .expect("pref1");
        let pref2 = store
            .upsert_memory_dedup(
                "global",
                "preference",
                "Package Manager",
                "Always use bun instead of npm for frontend builds.",
                1.0,
                None,
                None,
                true,
            )
            .expect("pref2");
        assert_eq!(pref1.verdict, MemoryDedupVerdict::Create);
        assert_eq!(pref2.verdict, MemoryDedupVerdict::Supersede);
        assert_eq!(pref2.superseded_id.as_deref(), Some(pref1.entry.id.as_str()));

        let _ = std::fs::remove_dir_all(root);
    }
}
