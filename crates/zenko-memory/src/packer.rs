//! CELF Multi-Resolution (`L0`/`L1`/`L2`) Submodular Knapsack Context Packer,
//! Cross-Turn Context Deduplication (`dedup_turns`), and `LongContextReorder`.
//! Pure Rust, zero regex, zero LLM cost, zero `.unwrap()`.

use crate::algorithms::shingle_jaccard;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use zenko_core::{
    CONTEXT_DEDUP_MAX_TRACKED, CONTEXT_DEDUP_WINDOW_TURNS, ContextRoot, PACKER_L0_FIDELITY,
    PACKER_L1_FIDELITY, PACKER_L2_FIDELITY, PACKER_MAX_CANDIDATES, PACKER_NEAR_DUPLICATE_CUTOFF,
    PACKER_W_COVERAGE, PACKER_W_KIND_DIVERSITY, PACKER_W_RELEVANCE,
};

/// Progressive resolution tier assigned to a packed context item.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PackTier {
    #[default]
    None = 0,
    L0 = 1,
    L1 = 2,
    L2 = 3,
}

impl PackTier {
    pub const fn fidelity(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::L0 => PACKER_L0_FIDELITY,
            Self::L1 => PACKER_L1_FIDELITY,
            Self::L2 => PACKER_L2_FIDELITY,
        }
    }

    pub const fn next_upgrade(self) -> Option<Self> {
        match self {
            Self::None => Some(Self::L0),
            Self::L0 => Some(Self::L1),
            Self::L1 => Some(Self::L2),
            Self::L2 => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::L0 => "l0",
            Self::L1 => "l1",
            Self::L2 => "l2",
        }
    }
}

/// Candidate item supplied to the CELF multi-resolution submodular knapsack packer.
#[derive(Debug, Clone)]
pub struct PackCandidate {
    pub uri: String,
    pub stable_id: Option<String>,
    pub root: ContextRoot,
    pub title: String,
    pub summary_l0: String,
    pub l0_line: String,
    pub l0_tokens: usize,
    pub l1_line: Option<String>,
    pub l1_tokens: usize,
    pub l2_line: Option<String>,
    pub l2_tokens: usize,
    /// Intrinsic utility score (`base_value * centrality * focus_boost * utility * tame_mult`).
    pub base_value: f64,
    pub relation_degree: usize,
    /// Text used for pairwise shingle-Jaccard redundancy/coverage computation.
    pub similarity_text: String,
}

impl PackCandidate {
    pub fn tier_tokens(&self, tier: PackTier) -> Option<usize> {
        match tier {
            PackTier::None => Some(0),
            PackTier::L0 => Some(self.l0_tokens.max(1)),
            PackTier::L1 => self.l1_line.as_ref().map(|_| self.l1_tokens.max(1)),
            PackTier::L2 => self.l2_line.as_ref().map(|_| self.l2_tokens.max(1)),
        }
    }

    pub fn tier_line(&self, tier: PackTier) -> Option<&str> {
        match tier {
            PackTier::None => None,
            PackTier::L0 => Some(self.l0_line.as_str()),
            PackTier::L1 => self.l1_line.as_deref(),
            PackTier::L2 => self.l2_line.as_deref(),
        }
    }

    /// Next available upgrade tier that actually carries distinct content and positive token delta.
    pub fn next_available_tier(&self, current: PackTier) -> Option<PackTier> {
        let mut probe = current.next_upgrade();
        let cur_tok = self.tier_tokens(current).unwrap_or(0);
        while let Some(next) = probe {
            if let Some(tok) = self.tier_tokens(next)
                && tok > cur_tok
            {
                return Some(next);
            }
            probe = next.next_upgrade();
        }
        None
    }
}

/// Selected item emitted by [`pack_submodular_celf`].
#[derive(Debug, Clone)]
pub struct PackedItem {
    pub candidate_idx: usize,
    pub tier: PackTier,
    pub tokens: usize,
    pub marginal_density: f64,
}

#[derive(Debug, Clone, Copy)]
struct HeapEntry {
    density: f64,
    idx: usize,
    target_tier: PackTier,
    round: usize,
}

impl PartialEq for HeapEntry {
    fn eq(&self, other: &Self) -> bool {
        self.density.to_bits() == other.density.to_bits()
            && self.idx == other.idx
            && self.target_tier == other.target_tier
    }
}

impl Eq for HeapEntry {}

impl PartialOrd for HeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.density
            .total_cmp(&other.density)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

fn root_bucket_idx(root: ContextRoot) -> usize {
    ContextRoot::ALL
        .iter()
        .position(|&r| r == root)
        .unwrap_or(0)
}

/// Evaluates the full multi-resolution submodular objective `F(tiers)` combining:
/// 1. Novelty-discounted relevance (`val * fid * (1 - max_prior_sim^2)`),
/// 2. Facility-location coverage across the candidate pool,
/// 3. Concave cross-root kind diversity (`sum sqrt(kind_mass)`).
fn evaluate_submodular_objective(
    pool: &[&PackCandidate],
    sim: &[Vec<f64>],
    tiers: &[PackTier],
) -> f64 {
    let n = pool.len();
    if n == 0 {
        return 0.0;
    }

    let mut rel_sum = 0.0;
    let mut kind_mass = [0.0f64; 16];
    let mut active_indices: Vec<usize> = Vec::new();
    for (i, &tier) in tiers.iter().enumerate() {
        if tier != PackTier::None {
            active_indices.push(i);
        }
    }
    if active_indices.is_empty() {
        return 0.0;
    }

    for &i in &active_indices {
        let fid = tiers[i].fidelity();
        let mut max_other_sim = 0.0f64;
        for &j in &active_indices {
            if j != i {
                max_other_sim = max_other_sim.max(sim[i][j]);
            }
        }
        let novelty = (1.0 - max_other_sim * max_other_sim).clamp(0.0, 1.0);
        let contrib = pool[i].base_value.max(0.0) * fid * novelty;
        rel_sum += contrib;
        let bucket = root_bucket_idx(pool[i].root);
        if bucket < kind_mass.len() {
            kind_mass[bucket] += fid;
        }
    }

    // Facility-location coverage normalized by sqrt(n) so large pools do not swamp relevance.
    let mut cov_sum = 0.0;
    for u in 0..n {
        let mut best = 0.0f64;
        for &i in &active_indices {
            let s = if u == i { 1.0 } else { sim[u][i] };
            best = best.max(tiers[i].fidelity() * s);
        }
        cov_sum += best;
    }
    let cov_norm = cov_sum / (n as f64).sqrt().max(1.0);

    let div_sum: f64 = kind_mass
        .iter()
        .filter(|&&m| m > 0.0)
        .map(|&m| m.sqrt())
        .sum();

    PACKER_W_RELEVANCE * rel_sum + PACKER_W_COVERAGE * cov_norm + PACKER_W_KIND_DIVERSITY * div_sum
}

/// Packs context candidates under `token_budget` and `max_entries` via CELF lazy-greedy
/// multi-resolution submodular knapsack optimization with hard near-duplicate exclusion
/// (`sim >= PACKER_NEAR_DUPLICATE_CUTOFF`) and Khuller-Leskovec best-single comparison.
pub fn pack_submodular_celf(
    candidates: &[PackCandidate],
    token_budget: usize,
    max_entries: usize,
) -> Vec<PackedItem> {
    if candidates.is_empty() || token_budget == 0 || max_entries == 0 {
        return Vec::new();
    }

    // Pre-rank into a bounded working pool so pairwise similarity remains strictly microsecond-fast.
    let mut ranked_orig: Vec<usize> = (0..candidates.len()).collect();
    ranked_orig.sort_by(|&a, &b| {
        let da = candidates[a].base_value / (candidates[a].l0_tokens.max(1) as f64);
        let db = candidates[b].base_value / (candidates[b].l0_tokens.max(1) as f64);
        db.total_cmp(&da)
            .then_with(|| candidates[a].uri.cmp(&candidates[b].uri))
    });
    ranked_orig.truncate(PACKER_MAX_CANDIDATES);

    let pool: Vec<&PackCandidate> = ranked_orig.iter().map(|&idx| &candidates[idx]).collect();
    let n = pool.len();

    let mut sim = vec![vec![0.0f64; n]; n];
    for i in 0..n {
        sim[i][i] = 1.0;
        for j in (i + 1)..n {
            let s = shingle_jaccard(&pool[i].similarity_text, &pool[j].similarity_text);
            sim[i][j] = s;
            sim[j][i] = s;
        }
    }

    let mut tiers = vec![PackTier::None; n];
    let mut used_tokens = 0usize;
    let mut selected_count = 0usize;
    let mut current_obj = 0.0f64;
    let mut round = 0usize;
    let mut densities = vec![0.0f64; n];

    // Seed CELF priority queue with initial L0 marginal densities.
    let mut heap: BinaryHeap<HeapEntry> = BinaryHeap::with_capacity(n);
    for i in 0..n {
        let Some(next_tier) = pool[i].next_available_tier(PackTier::None) else {
            continue;
        };
        let delta_tok = pool[i].tier_tokens(next_tier).unwrap_or(1).max(1);
        if delta_tok > token_budget {
            continue;
        }
        tiers[i] = next_tier;
        let gain = evaluate_submodular_objective(&pool, &sim, &tiers) - current_obj;
        tiers[i] = PackTier::None;
        if gain > 0.0 {
            heap.push(HeapEntry {
                density: gain / (delta_tok as f64),
                idx: i,
                target_tier: next_tier,
                round: 0,
            });
        }
    }

    // Track Khuller-Leskovec best single feasible item as a lower bound against poor greedy starts.
    let mut best_single: Option<(usize, PackTier, usize, f64)> = None;
    for i in 0..n {
        for tier in [PackTier::L2, PackTier::L1, PackTier::L0] {
            let Some(tok) = pool[i].tier_tokens(tier) else {
                continue;
            };
            if tok <= token_budget {
                tiers[i] = tier;
                let val = evaluate_submodular_objective(&pool, &sim, &tiers);
                tiers[i] = PackTier::None;
                if best_single.as_ref().is_none_or(|b| val > b.3) {
                    best_single = Some((i, tier, tok, val));
                }
                break;
            }
        }
    }

    while let Some(top) = heap.pop() {
        let i = top.idx;
        let cur_tier = tiers[i];
        // Drop stale entries if already upgraded past target or capacity/budget exceeded.
        if top.target_tier <= cur_tier {
            continue;
        }
        if cur_tier == PackTier::None && selected_count >= max_entries {
            continue;
        }
        let cur_tok = pool[i].tier_tokens(cur_tier).unwrap_or(0);
        let target_tok = match pool[i].tier_tokens(top.target_tier) {
            Some(t) if t > cur_tok => t,
            _ => continue,
        };
        let delta_tok = target_tok - cur_tok;
        if used_tokens.saturating_add(delta_tok) > token_budget {
            continue;
        }

        // Hard near-duplicate exclusion when introducing a brand-new node.
        if cur_tier == PackTier::None {
            let is_dup = (0..n).any(|j| {
                j != i
                    && tiers[j] != PackTier::None
                    && sim[i][j] >= PACKER_NEAR_DUPLICATE_CUTOFF
            });
            if is_dup {
                continue;
            }
        }

        if top.round == round {
            // Up-to-date CELF maximum — commit this upgrade!
            tiers[i] = top.target_tier;
            used_tokens = used_tokens.saturating_add(delta_tok);
            if cur_tier == PackTier::None {
                selected_count += 1;
            }
            current_obj = evaluate_submodular_objective(&pool, &sim, &tiers);
            densities[i] = top.density;
            round += 1;

            // Enqueue next progressive resolution upgrade (L0 -> L1 -> L2) if available.
            if let Some(next_tier) = pool[i].next_available_tier(tiers[i])
                && let Some(next_tok) = pool[i].tier_tokens(next_tier)
                && next_tok > target_tok
                && used_tokens.saturating_add(next_tok - target_tok) <= token_budget
            {
                let prev = tiers[i];
                tiers[i] = next_tier;
                let gain = evaluate_submodular_objective(&pool, &sim, &tiers) - current_obj;
                tiers[i] = prev;
                if gain > 0.0 {
                    heap.push(HeapEntry {
                        density: gain / ((next_tok - target_tok) as f64),
                        idx: i,
                        target_tier: next_tier,
                        round,
                    });
                }
            }
        } else {
            // Lazy CELF re-evaluation against current state.
            tiers[i] = top.target_tier;
            let gain = evaluate_submodular_objective(&pool, &sim, &tiers) - current_obj;
            tiers[i] = cur_tier;
            if gain > 0.0 {
                heap.push(HeapEntry {
                    density: gain / (delta_tok as f64),
                    idx: i,
                    target_tier: top.target_tier,
                    round,
                });
            }
        }
    }

    // Khuller-Leskovec guarantee: prefer the single best feasible item if it beats the greedy pack.
    if let Some((best_i, best_tier, best_tok, best_val)) = best_single
        && best_val > current_obj + f64::EPSILON
    {
        return vec![PackedItem {
            candidate_idx: ranked_orig[best_i],
            tier: best_tier,
            tokens: best_tok,
            marginal_density: best_val / (best_tok.max(1) as f64),
        }];
    }

    let mut items: Vec<PackedItem> = (0..n)
        .filter(|&i| tiers[i] != PackTier::None)
        .map(|i| PackedItem {
            candidate_idx: ranked_orig[i],
            tier: tiers[i],
            tokens: pool[i].tier_tokens(tiers[i]).unwrap_or(1),
            marginal_density: densities[i],
        })
        .collect();

    // Sort by descending intrinsic relevance * fidelity so downstream LongContextReorder has a
    // well-defined relevance ordering.
    items.sort_by(|a, b| {
        let sa = candidates[a.candidate_idx].base_value * a.tier.fidelity();
        let sb = candidates[b.candidate_idx].base_value * b.tier.fidelity();
        sb.total_cmp(&sa)
            .then_with(|| candidates[a.candidate_idx].uri.cmp(&candidates[b.candidate_idx].uri))
    });
    items
}

/// Reorders relevance-ranked volatile Tier-3 tail entries to outer edges (`[0, 2, 4, ..., 5, 3, 1]`)
/// to counter LLM "lost in the middle" attention decay.
/// Must ONLY be applied to volatile Tier-3 tail context — never to Tier-1/2 KV-cached prefixes.
pub fn apply_long_context_reorder<T>(items: Vec<T>) -> Vec<T> {
    if items.len() <= 2 {
        return items;
    }
    let mut front = Vec::with_capacity(items.len().div_ceil(2));
    let mut back = Vec::with_capacity(items.len() / 2);
    for (idx, item) in items.into_iter().enumerate() {
        match idx % 2 == 0 {
            true => front.push(item),
            false => back.push(item),
        }
    }
    back.reverse();
    front.extend(back);
    front
}

/// Action returned by [`SessionContextDedupWindow`] for a recalled `zenko://` URI on `turn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DedupAction {
    /// Emit the full snippet/summary (fresh or expired beyond `dedup_turns`).
    EmitFull,
    /// URI was already emitted recently — collapse to a compact `[in-context @ turn T]` pointer.
    CollapseToPointer { prior_turn: usize },
}

/// Bounded per-session cross-turn context deduplication window (`dedup_turns`).
/// Collapses repeated `zenko://` recalls within the last `window_turns` turns into compact L0
/// pointers, automatically refreshing full content after expiry or compaction reset.
#[derive(Debug, Clone)]
pub struct SessionContextDedupWindow {
    window_turns: usize,
    last_emitted: HashMap<String, usize>,
}

impl Default for SessionContextDedupWindow {
    fn default() -> Self {
        Self::new(CONTEXT_DEDUP_WINDOW_TURNS)
    }
}

impl SessionContextDedupWindow {
    pub fn new(window_turns: usize) -> Self {
        Self {
            window_turns: window_turns.max(1),
            last_emitted: HashMap::new(),
        }
    }

    /// Clears tracked turns (call after Stage-B compaction so subsequent recalls emit fresh snippets).
    pub fn clear(&mut self) {
        self.last_emitted.clear();
    }

    /// Checks whether `uri` was already emitted within `window_turns` of `current_turn`; records
    /// `current_turn` when emitting full content.
    pub fn classify_and_record(&mut self, uri: &str, current_turn: usize) -> DedupAction {
        let key = uri.trim().to_ascii_lowercase();
        if let Some(&prior_turn) = self.last_emitted.get(&key)
            && current_turn > prior_turn
            && current_turn.saturating_sub(prior_turn) <= self.window_turns
        {
            return DedupAction::CollapseToPointer { prior_turn };
        }
        if self.last_emitted.len() >= CONTEXT_DEDUP_MAX_TRACKED && !self.last_emitted.contains_key(&key)
        {
            // Evict oldest tracked entry to keep memory strictly bounded.
            if let Some(oldest_key) = self
                .last_emitted
                .iter()
                .min_by_key(|&(_, &t)| t)
                .map(|(k, _)| k.clone())
            {
                self.last_emitted.remove(&oldest_key);
            }
        }
        self.last_emitted.insert(key, current_turn);
        DedupAction::EmitFull
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_cand(uri: &str, root: ContextRoot, text: &str, value: f64, l0_tok: usize) -> PackCandidate {
        PackCandidate {
            uri: uri.into(),
            stable_id: None,
            root,
            title: uri.into(),
            summary_l0: text.into(),
            l0_line: format!("- `{uri}`: {text}\n"),
            l0_tokens: l0_tok,
            l1_line: Some(format!("- `{uri}` [L1]: {text} details\n")),
            l1_tokens: l0_tok + 12,
            l2_line: None,
            l2_tokens: 0,
            base_value: value,
            relation_degree: 0,
            similarity_text: text.into(),
        }
    }

    #[test]
    fn celf_packer_eliminates_near_duplicates_and_maximizes_diverse_coverage() {
        let mut candidates = vec![
            make_cand(
                "zenko://memories/dup1",
                ContextRoot::Memories,
                "configure sqlite wal mode with bounded cache size for low ram",
                2.0,
                20,
            ),
            make_cand(
                "zenko://memories/dup2",
                ContextRoot::Memories,
                "configure sqlite wal mode with bounded cache size for low ram",
                1.95,
                20,
            ),
            make_cand(
                "zenko://brain/auth",
                ContextRoot::Brain,
                "oauth token verification uses constant time comparison and rustls",
                1.4,
                20,
            ),
            make_cand(
                "zenko://knowledge/deploy",
                ContextRoot::Knowledge,
                "release pipeline builds embedded webui and strips release binary",
                1.3,
                20,
            ),
        ];

        // 1. Multi-resolution packing under generous budget selects all 3 diverse roots,
        // upgrades high-value entries to L1, and strictly excludes the near-duplicate sibling.
        let packed_multi = pack_submodular_celf(&candidates, 96, 8);
        let uris_multi: Vec<&str> = packed_multi
            .iter()
            .map(|p| candidates[p.candidate_idx].uri.as_str())
            .collect();
        assert!(uris_multi.contains(&"zenko://memories/dup1"));
        assert!(
            !uris_multi.contains(&"zenko://memories/dup2"),
            "near-duplicate memory must be excluded by CELF cutoff: {uris_multi:?}"
        );
        assert!(uris_multi.contains(&"zenko://brain/auth"));
        assert!(uris_multi.contains(&"zenko://knowledge/deploy"));
        assert!(
            packed_multi.iter().any(|p| p.tier == PackTier::L1),
            "multi-resolution CELF should upgrade high-gain entries to L1 when budget allows"
        );

        // 2. Pure L0 manifest mode packs all 3 diverse roots within 65 tokens while dropping dup2.
        for c in &mut candidates {
            c.l1_line = None;
            c.l1_tokens = 0;
        }
        let packed_l0 = pack_submodular_celf(&candidates, 65, 8);
        let uris_l0: Vec<&str> = packed_l0
            .iter()
            .map(|p| candidates[p.candidate_idx].uri.as_str())
            .collect();
        assert_eq!(uris_l0.len(), 3);
        assert!(!uris_l0.contains(&"zenko://memories/dup2"));
    }

    #[test]
    fn long_context_reorder_places_highest_relevance_items_at_outer_edges() {
        let reordered = apply_long_context_reorder(vec!["r1", "r2", "r3", "r4", "r5", "r6"]);
        assert_eq!(reordered, vec!["r1", "r3", "r5", "r6", "r4", "r2"]);
    }

    #[test]
    fn dedup_window_collapses_recent_recalls_and_refreshes_after_expiry() {
        let mut win = SessionContextDedupWindow::new(4);
        assert_eq!(
            win.classify_and_record("zenko://memories/a", 1),
            DedupAction::EmitFull
        );
        assert_eq!(
            win.classify_and_record("zenko://memories/a", 3),
            DedupAction::CollapseToPointer { prior_turn: 1 }
        );
        assert_eq!(
            win.classify_and_record("zenko://memories/a", 6),
            DedupAction::EmitFull
        );
        win.clear();
        assert_eq!(
            win.classify_and_record("zenko://memories/a", 7),
            DedupAction::EmitFull
        );
    }
}
