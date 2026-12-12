//! **ZenkoSuggest** — Ultra-fast local-first ghost-text prompt autocomplete engine.
//!
//! Architecture (2-Tier Hybrid):
//! 1. **Tier 1 (Pure Rust + SQLite, <3 ms, <5 MB RAM, 100% offline):**
//!    - **Recency + Frequency + Workspace Prefix Matcher (`history`):** Exact case-insensitive
//!      prefix continuation over past user prompts with recency decay and active-workspace boost.
//!    - **Parameterized Workspace Slot Templates (`workspace_slot`):** Generalizes file/path
//!      tokens from past prompts into `<file>` slots and completes live workspace filenames,
//!      relative paths, and Knowledge Graph entities.
//!    - **Interpolated Kneser-Ney Phrase Graph (`phrase_graph`):** Variable-order contiguous
//!      4-gram -> 3-gram -> 2-gram backoff over tokenized prompts weighted by distinct-left-context
//!      diversity (true continuation probability, zero word-salad shuffling). Supports both
//!      end-of-word multi-word rollouts and mid-word prefix completion.
//! 2. **Tier 2 (Optional Fast AI Fallback, `fast_ai`):**
//!    - Only invoked in `Hybrid` (when Tier-1 confidence is low and user paused) or `AiOnly`
//!      modes via a strict 32-token / 4-second bounded LLM call.

use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use zenko_core::{
    AutocompleteConfig, AutocompleteMode, SUGGEST_MAX_CANDIDATES, SUGGEST_MAX_GHOST_CHARS,
    SUGGEST_MIN_PREFIX_CHARS, WORKSPACE_FILE_SEARCH_IGNORED_DIRS,
};

#[derive(Debug, Clone, Serialize)]
pub struct SuggestCandidate {
    pub completion: String,
    pub source: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuggestResponse {
    pub completion: String,
    pub source: String,
    pub confidence: f32,
    pub alternates: Vec<SuggestCandidate>,
    pub latency_ms: u64,
    pub engine_mode: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuggestStats {
    pub indexed_prompts: usize,
    pub unique_prompts: usize,
    pub template_count: usize,
    pub phrase_edges: usize,
    pub workspace_entries: usize,
    pub mode: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
struct PromptRecord {
    text: String,
    lower: String,
    score: f32,
}

#[derive(Debug, Default)]
pub struct ZenkoSuggestIndex {
    prompts: Vec<PromptRecord>,
    total_raw_prompts: usize,
    /// Contiguous order-1..3 context keys -> map of next token (lower) -> (display form, raw count).
    ngrams: HashMap<String, HashMap<String, (String, u32)>>,
    /// Kneser-Ney distinct left-context count per token (lower) for continuation probability.
    left_diversity: HashMap<String, u32>,
    total_diversity_edges: u32,
    /// Normalized `<file>` slot templates -> prefix strings preceding `<file>` (lowercased).
    slot_prefixes: HashSet<String>,
    /// Active workspace relative paths + basenames + Knowledge Graph entity labels.
    workspace_targets: Vec<String>,
}

fn is_path_like_token(tok: &str) -> bool {
    let trimmed = tok.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '(' | ')' | '`' | '"' | '\''));
    if trimmed.len() < 3 {
        return false;
    }
    if trimmed.contains('/') && !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return true;
    }
    const CODE_SUFFIXES: &[&str] = &[
        ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".toml", ".json", ".md", ".css",
        ".html", ".yml", ".yaml", ".sql", ".sh", ".mjs", ".cjs",
    ];
    let lower = trimmed.to_ascii_lowercase();
    CODE_SUFFIXES.iter().any(|ext| lower.ends_with(ext))
}

fn normalize_ws_single_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(512));
    let mut prev_space = false;
    for ch in input.chars() {
        if ch == '\n' || ch == '\r' || ch == '\t' || ch == ' ' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn clamp_ghost_suffix(raw: &str, max_chars: usize) -> String {
    let mut char_count = 0usize;
    let mut last_word_end = 0usize;
    let mut hard_end = raw.len();
    for (idx, ch) in raw.char_indices() {
        if ch.is_whitespace() && char_count > 12 {
            last_word_end = idx;
        }
        if char_count >= max_chars {
            hard_end = match last_word_end > 0 {
                true => last_word_end,
                false => idx,
            };
            break;
        }
        char_count += 1;
    }
    raw[..hard_end].trim_end().to_string()
}

/// Safe case-insensitive UTF-8 prefix match returning the exact untouched continuation slice
/// from `candidate` when `candidate` starts with `prefix` (preserving original casing).
fn strip_prefix_case_insensitive<'a>(candidate: &'a str, prefix: &str) -> Option<&'a str> {
    let mut cand_chars = candidate.char_indices().peekable();
    for p_ch in prefix.chars() {
        let (_, c_ch) = cand_chars.next()?;
        let p_low: String = p_ch.to_lowercase().collect();
        let c_low: String = c_ch.to_lowercase().collect();
        if p_low != c_low {
            return None;
        }
    }
    let byte_offset = match cand_chars.peek() {
        Some((idx, _)) => *idx,
        None => candidate.len(),
    };
    Some(&candidate[byte_offset..])
}

/// Collects a fast bounded list of workspace relative paths & basenames (skipping ignored build dirs).
pub fn collect_workspace_slot_targets(root: &Path, limit: usize) -> Vec<String> {
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));
    let mut out = Vec::with_capacity(limit.min(256));
    let mut scanned = 0usize;

    while let Some((dir, depth)) = queue.pop_front() {
        if out.len() >= limit || scanned >= 1_500 || depth > 5 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|d| d.file_name());
        for dent in entries {
            if out.len() >= limit || scanned >= 1_500 {
                break;
            }
            scanned += 1;
            let name = dent.file_name().to_string_lossy().to_string();
            let Ok(ft) = dent.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let is_dir = ft.is_dir();
            if is_dir && WORKSPACE_FILE_SEARCH_IGNORED_DIRS.contains(&name.as_str()) {
                continue;
            }
            let full = dent.path();
            if let Ok(rel) = full.strip_prefix(root) {
                let rel_str = rel.display().to_string();
                if !rel_str.is_empty() {
                    out.push(match is_dir {
                        true => format!("{rel_str}/"),
                        false => rel_str,
                    });
                }
            }
            if is_dir {
                queue.push_back((full, depth + 1));
            }
        }
    }
    out
}

impl ZenkoSuggestIndex {
    /// Builds an in-memory Tier-1 ZenkoSuggest index from recent `(prompt_text, workspace_dir)` rows,
    /// active workspace path, and live workspace/entity slot targets. Runs in ~0.5–2 ms for 600 prompts.
    pub fn build(
        recent_prompts: &[(String, String)],
        active_workspace: &str,
        workspace_targets: Vec<String>,
        use_phrase_graph: bool,
        use_workspace_slots: bool,
    ) -> Self {
        let mut dedup: HashMap<String, (String, f32, u32)> = HashMap::new();
        let active_ws_norm = active_workspace.trim();

        for (rank, (raw, ws)) in recent_prompts.iter().enumerate() {
            let cleaned = normalize_ws_single_line(raw);
            if cleaned.chars().count() < SUGGEST_MIN_PREFIX_CHARS || cleaned.len() > 600 {
                continue;
            }
            let lower = cleaned.to_lowercase();
            let recency = 1.0_f32 / (1.0_f32 + (rank as f32) * 0.035);
            let ws_boost = match !active_ws_norm.is_empty() && ws.trim() == active_ws_norm {
                true => 1.35_f32,
                false => 1.0_f32,
            };
            let entry = dedup
                .entry(lower)
                .or_insert_with(|| (cleaned.clone(), 0.0, 0));
            entry.1 += recency * ws_boost;
            entry.2 = entry.2.saturating_add(1);
        }

        let mut prompts: Vec<PromptRecord> = dedup
            .into_iter()
            .map(|(lower, (text, base_score, freq))| {
                let freq_boost = 1.0 + ((freq.saturating_sub(1)) as f32 * 0.22).min(1.5);
                PromptRecord {
                    text,
                    lower,
                    score: base_score * freq_boost,
                }
            })
            .collect();
        prompts.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut ngrams: HashMap<String, HashMap<String, (String, u32)>> = HashMap::new();
        let mut left_contexts: HashMap<String, HashSet<String>> = HashMap::new();
        let mut slot_prefixes: HashSet<String> = HashSet::new();

        // Seed universally helpful coding-agent slot triggers alongside learned prompt templates
        if use_workspace_slots {
            for seed in &[
                "in ", "fix ", "edit ", "read ", "check ", "open ", "update ", "inspect ",
                "review ", "refactor ", "test ", "file ",
            ] {
                slot_prefixes.insert((*seed).to_string());
            }
        }

        for rec in &prompts {
            let words: Vec<&str> = rec.text.split_whitespace().collect();
            if use_workspace_slots {
                for (idx, w) in words.iter().enumerate() {
                    if idx > 0 && is_path_like_token(w) {
                        let start = idx.saturating_sub(3);
                        let ctx = words[start..idx]
                            .iter()
                            .map(|s| s.to_lowercase())
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !ctx.is_empty() {
                            slot_prefixes.insert(format!("{ctx} "));
                        }
                    }
                }
            }
            if use_phrase_graph && words.len() >= 2 {
                let lowers: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
                for i in 1..words.len() {
                    let next_disp = words[i];
                    let next_low = &lowers[i];
                    // Track Kneser-Ney distinct left predecessor for continuation scoring
                    left_contexts
                        .entry(next_low.clone())
                        .or_default()
                        .insert(lowers[i - 1].clone());
                    for order in 1..=3usize {
                        if i < order {
                            continue;
                        }
                        let key = lowers[(i - order)..i].join(" ");
                        let bucket = ngrams.entry(key).or_default();
                        let e = bucket
                            .entry(next_low.clone())
                            .or_insert_with(|| (next_disp.to_string(), 0));
                        e.1 = e.1.saturating_add(1);
                    }
                }
            }
        }

        let mut left_diversity = HashMap::with_capacity(left_contexts.len());
        let mut total_diversity_edges = 0u32;
        for (tok, preds) in left_contexts {
            let cnt = preds.len() as u32;
            total_diversity_edges = total_diversity_edges.saturating_add(cnt);
            left_diversity.insert(tok, cnt);
        }

        Self {
            prompts,
            total_raw_prompts: recent_prompts.len(),
            ngrams,
            left_diversity,
            total_diversity_edges,
            slot_prefixes,
            workspace_targets: match use_workspace_slots {
                true => workspace_targets,
                false => Vec::new(),
            },
        }
    }

    pub fn stats(&self, cfg: &AutocompleteConfig) -> SuggestStats {
        SuggestStats {
            indexed_prompts: self.total_raw_prompts,
            unique_prompts: self.prompts.len(),
            template_count: self.slot_prefixes.len(),
            phrase_edges: self.ngrams.values().map(HashMap::len).sum(),
            workspace_entries: self.workspace_targets.len(),
            mode: cfg.mode.as_str().to_string(),
            enabled: cfg.enabled && cfg.mode != AutocompleteMode::Off,
        }
    }

    /// Computes ranked inline ghost-text continuation candidates for `raw_prefix`.
    pub fn suggest(&self, raw_prefix: &str) -> Vec<SuggestCandidate> {
        let trimmed_start = raw_prefix.trim_start();
        if trimmed_start.chars().count() < SUGGEST_MIN_PREFIX_CHARS {
            return Vec::new();
        }
        // Only operate on the active trailing line for multi-line prompts
        let active_line = raw_prefix.rsplit('\n').next().unwrap_or(raw_prefix);
        if active_line.trim().chars().count() < SUGGEST_MIN_PREFIX_CHARS {
            return Vec::new();
        }

        let mut candidates: Vec<SuggestCandidate> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut push_candidate = |completion: String, source: &str, confidence: f32| {
            let clamped = clamp_ghost_suffix(&completion, SUGGEST_MAX_GHOST_CHARS);
            if clamped.is_empty() || clamped.trim().is_empty() {
                return;
            }
            let key = clamped.to_lowercase();
            if seen.insert(key) {
                candidates.push(SuggestCandidate {
                    completion: clamped,
                    source: source.to_string(),
                    confidence: confidence.clamp(0.05, 0.99),
                });
            }
        };

        // 1. Exact case-insensitive History Prefix Match (recency + frequency + workspace weighted)
        let prefix_len = active_line.chars().count();
        let mut history_hits = 0usize;
        for rec in &self.prompts {
            if let Some(rest) = strip_prefix_case_insensitive(&rec.text, active_line)
                && !rest.trim().is_empty()
            {
                let match_ratio = (prefix_len as f32 / rec.text.chars().count().max(1) as f32).min(1.0);
                let conf = (0.68 + 0.24 * match_ratio + (rec.score.min(3.0) * 0.02)).min(0.97);
                push_candidate(rest.to_string(), "history", conf);
                history_hits += 1;
                if history_hits >= 3 {
                    break;
                }
            }
        }

        // 2. Parameterized Workspace / Entity Slot Completion
        if !self.workspace_targets.is_empty() {
            if let Some((slot_suffix, slot_conf)) = self.suggest_workspace_slot(active_line) {
                push_candidate(slot_suffix, "workspace_slot", slot_conf);
            }
        }

        // 3. Interpolated Kneser-Ney Variable-Order Phrase Graph (Order 3 -> 2 -> 1 Backoff)
        if !self.ngrams.is_empty() {
            if let Some((phrase_suffix, phrase_conf)) = self.suggest_phrase_graph(active_line) {
                push_candidate(phrase_suffix, "phrase_graph", phrase_conf);
            }
        }

        candidates.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        candidates.truncate(SUGGEST_MAX_CANDIDATES);
        candidates
    }

    fn suggest_workspace_slot(&self, line: &str) -> Option<(String, f32)> {
        let lower_line = line.to_lowercase();
        let trailing_space = line.ends_with(' ');

        if trailing_space {
            // Check whether the line ends with a learned or seeded `<file>` slot prefix
            let matched_slot = self
                .slot_prefixes
                .iter()
                .any(|p| lower_line.ends_with(p.as_str()));
            if !matched_slot {
                return None;
            }
            // Prefer top-level or short relevant file target
            let first = self
                .workspace_targets
                .iter()
                .find(|t| !t.ends_with('/'))
                .or_else(|| self.workspace_targets.first())?;
            return Some((first.clone(), 0.56));
        }

        // Mid-token file/path prefix completion (e.g. `crates/zenko-w` or `PromptComp`)
        let last_tok = line.rsplit(' ').next().unwrap_or("");
        if last_tok.len() < 3 {
            return None;
        }
        let looks_like_path_query = last_tok.contains('/')
            || last_tok.contains('.')
            || last_tok.contains('_')
            || last_tok.chars().any(|c| c.is_ascii_uppercase());
        let preceded_by_slot = line
            .strip_suffix(last_tok)
            .map(str::to_lowercase)
            .is_some_and(|before| self.slot_prefixes.iter().any(|p| before.ends_with(p.as_str())));

        if !looks_like_path_query && !preceded_by_slot {
            return None;
        }

        // 1) Exact path prefix match
        let mut best: Option<(&str, f32)> = None;
        for target in &self.workspace_targets {
            if let Some(rest) = strip_prefix_case_insensitive(target, last_tok)
                && !rest.is_empty()
            {
                let score = 0.78 + (last_tok.len() as f32 / target.len().max(1) as f32) * 0.14;
                if best.is_none_or(|(_, s)| score > s) {
                    best = Some((rest, score));
                }
            }
            // 2) Basename prefix match (e.g. `PromptCom` -> `poser.tsx`)
            if let Some(base) = target.trim_end_matches('/').rsplit('/').next()
                && base != target
                && let Some(rest) = strip_prefix_case_insensitive(base, last_tok)
                && !rest.is_empty()
            {
                let score = 0.72 + (last_tok.len() as f32 / base.len().max(1) as f32) * 0.14;
                if best.is_none_or(|(_, s)| score > s) {
                    best = Some((rest, score));
                }
            }
        }
        best.map(|(rest, score)| (rest.to_string(), score))
    }

    fn kneser_ney_score(&self, next_low: &str, count: u32, bucket_total: u32, order: usize) -> f32 {
        let discount = 0.75_f32;
        let mle = ((count as f32 - discount).max(0.1)) / (bucket_total.max(1) as f32);
        let div = *self.left_diversity.get(next_low).unwrap_or(&1) as f32;
        let p_cont = div / (self.total_diversity_edges.max(1) as f32);
        let order_weight = match order {
            3 => 1.30_f32,
            2 => 1.12_f32,
            _ => 0.92_f32,
        };
        (mle + 0.35 * p_cont) * order_weight
    }

    fn best_next_token(&self, ctx_words: &[String], partial_word: Option<&str>) -> Option<(String, String, f32)> {
        let max_order = ctx_words.len().min(3);
        let mut best: Option<(String, String, f32)> = None;

        for order in (1..=max_order).rev() {
            let key = ctx_words[(ctx_words.len() - order)..].join(" ");
            let Some(bucket) = self.ngrams.get(&key) else {
                continue;
            };
            let total: u32 = bucket.values().map(|(_, c)| *c).sum();
            for (next_low, (next_disp, count)) in bucket {
                if let Some(partial) = partial_word {
                    if strip_prefix_case_insensitive(next_disp, partial).is_none()
                        || next_low.len() <= partial.len()
                    {
                        continue;
                    }
                }
                let score = self.kneser_ney_score(next_low, *count, total, order);
                if best.as_ref().is_none_or(|(_, _, s)| score > *s) {
                    best = Some((next_disp.clone(), next_low.clone(), score));
                }
            }
            // Prefer higher-order exact matches once we have a strong hit
            if best.as_ref().is_some_and(|(_, _, s)| *s >= 0.45) {
                break;
            }
        }
        best
    }

    fn suggest_phrase_graph(&self, line: &str) -> Option<(String, f32)> {
        let trailing_space = line.ends_with(' ');
        let raw_words: Vec<&str> = line.split_whitespace().collect();
        if raw_words.is_empty() {
            return None;
        }

        let mut ctx: Vec<String>;
        let mut out = String::new();
        let mut first_conf = 0.0_f32;

        if trailing_space {
            ctx = raw_words.iter().map(|w| w.to_lowercase()).collect();
        } else {
            // Complete partial last word using preceding context first
            let partial = *raw_words.last()?;
            ctx = raw_words[..(raw_words.len() - 1)]
                .iter()
                .map(|w| w.to_lowercase())
                .collect();
            if ctx.is_empty() {
                return None;
            }
            let (next_disp, next_low, score) = self.best_next_token(&ctx, Some(partial))?;
            let rest = strip_prefix_case_insensitive(&next_disp, partial)?;
            if rest.is_empty() {
                return None;
            }
            out.push_str(rest);
            ctx.push(next_low);
            first_conf = score;
        }

        // Roll forward up to 6 contiguous phrase-graph tokens, stopping cleanly on clause boundary or low score
        let mut steps = 0usize;
        let mut seen_steps: HashSet<String> = HashSet::new();
        while steps < 6 {
            let Some((next_disp, next_low, score)) = self.best_next_token(&ctx, None) else {
                break;
            };
            if steps > 0 && score < 0.34 {
                break;
            }
            if !seen_steps.insert(next_low.clone()) {
                break;
            }
            if !out.is_empty() || !trailing_space {
                out.push(' ');
            }
            out.push_str(&next_disp);
            if first_conf == 0.0 {
                first_conf = score;
            }
            ctx.push(next_low);
            steps += 1;
            if next_disp.ends_with('.') || next_disp.ends_with('?') || next_disp.ends_with('!') {
                break;
            }
        }

        if out.trim().is_empty() {
            return None;
        }
        let confidence = (0.42 + (first_conf.min(1.2) * 0.34)).min(0.84);
        Some((out, confidence))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zenkoshuggest_history_phrase_graph_and_workspace_slots() {
        let history = vec![
            (
                "fix the ui bug in webui/src/components/chat/PromptComposer.tsx and run just verify".into(),
                "/ws/zenko".into(),
            ),
            (
                "add customization for composer attachments in Appearance Studio".into(),
                "/ws/zenko".into(),
            ),
            (
                "add customization for reasoning stream in Appearance Studio".into(),
                "/ws/zenko".into(),
            ),
            (
                "check why vertical streaming hides the badge".into(),
                "/ws/zenko".into(),
            ),
            (
                "தமிழ் உரையை சுருக்கமாக விளக்கு".into(),
                "/ws/zenko".into(),
            ),
        ];
        let ws_targets = vec![
            "crates/zenko-webui/src/api/attachments.rs".into(),
            "webui/src/components/chat/PromptComposer.tsx".into(),
            "webui/src/components/chat/ChatStream.tsx".into(),
        ];

        let idx = ZenkoSuggestIndex::build(&history, "/ws/zenko", ws_targets, true, true);

        // 1. Exact history prefix completion
        let hits = idx.suggest("check why vert");
        assert!(!hits.is_empty());
        assert_eq!(hits[0].source, "history");
        assert_eq!(hits[0].completion, "ical streaming hides the badge");

        // 2. Kneser-Ney phrase graph continuation mid-sentence
        let phrase = idx.suggest("please add customization ");
        assert!(
            phrase.iter().any(|c| c.completion.contains("for")),
            "expected phrase graph to continue 'add customization ' -> got {phrase:?}"
        );

        // 3. Workspace slot filename completion
        let slot = idx.suggest("inspect PromptCom");
        assert!(
            slot.iter().any(|c| c.source == "workspace_slot" && c.completion == "poser.tsx"),
            "expected workspace_slot completion for PromptCom -> got {slot:?}"
        );

        // 4. Unicode / Tamil UTF-8 safety (zero panics)
        let ta = idx.suggest("தமிழ் உரை");
        assert!(!ta.is_empty());
        assert!(ta[0].completion.contains("சுருக்கமாக"));
    }
}
