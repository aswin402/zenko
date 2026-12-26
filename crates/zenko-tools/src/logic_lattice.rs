//! Symbolic `WorldState` Precondition Lattice, Bounded Horn-Clause Backward Chaining,
//! Dynamic Ready-Frontier Gating `F*(S*, W)`, and Pink-Elephant Opacity.
//!
//! Pure Rust, zero external crates, zero regex, zero `.unwrap()` in production:
//! - Deductively resolves zero-lexical-overlap prerequisite chains up to `TOOL_LOGIC_MAX_CHAIN_DEPTH`
//!   with cycle prevention and lexicographic `(depth, chain_len, risk_rank, name)` minimization.
//! - Masks unsatisfiable (`Blocked`) tools out before prompting so models never waste tokens on
//!   structurally impossible calls.
//! - Projects the Ready Frontier `F*(S*, W)`: exposes only precondition-satisfied tools, prunes
//!   completed prerequisites to avoid redundant loops, and reports locked downstream tools purely
//!   via an opaque count (Pink-Elephant Opacity: never leaking locked tool IDs into prose).

use std::collections::{BTreeMap, BTreeSet};
use zenko_core::{
    ReadyFrontierReport, RiskLevel, TOOL_LOGIC_MAX_CHAIN_DEPTH, ToolPreconditionContract, ToolSpec,
    WorldState,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolFeasibility {
    /// All preconditions are already satisfied in `WorldState`.
    Ready,
    /// Unsatisfied preconditions are deductively reachable via `prerequisite_chain` (earliest first).
    Reachable {
        missing: Vec<String>,
        prerequisite_chain: Vec<String>,
        depth: usize,
    },
    /// At least one precondition has no permitted enabler chain within `max_chain_depth`.
    Blocked { reason: String },
}

impl ToolFeasibility {
    pub fn is_feasible(&self) -> bool {
        !matches!(self, Self::Blocked { .. })
    }

    pub fn depth(&self) -> usize {
        match self {
            Self::Ready => 0,
            Self::Reachable { depth, .. } => *depth,
            Self::Blocked { .. } => usize::MAX,
        }
    }

    pub fn prerequisites(&self) -> &[String] {
        match self {
            Self::Reachable {
                prerequisite_chain, ..
            } => prerequisite_chain.as_slice(),
            Self::Ready | Self::Blocked { .. } => &[],
        }
    }
}

#[inline]
fn risk_cost_rank(risk: RiskLevel) -> u8 {
    match risk {
        RiskLevel::Safe => 0,
        RiskLevel::Moderate => 1,
        RiskLevel::Dangerous => 2,
    }
}

/// Pure deductive Horn-clause backward chainer over permitted tool contracts.
#[derive(Debug, Clone)]
pub struct LogicLatticeEngine {
    max_chain_depth: usize,
}

impl Default for LogicLatticeEngine {
    fn default() -> Self {
        Self {
            max_chain_depth: TOOL_LOGIC_MAX_CHAIN_DEPTH,
        }
    }
}

impl LogicLatticeEngine {
    pub fn new(max_chain_depth: usize) -> Self {
        Self {
            max_chain_depth: max_chain_depth.max(1),
        }
    }

    /// Evaluates feasibility of `targets` over the full permitted `contracts` universe and `world`.
    pub fn evaluate_targets(
        &self,
        targets: &[String],
        contracts: &BTreeMap<String, ToolPreconditionContract>,
        risks: &BTreeMap<String, RiskLevel>,
        world: &WorldState,
    ) -> BTreeMap<String, ToolFeasibility> {
        let mut providers: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (tool_name, contract) in contracts {
            for eff in &contract.add_effects {
                if let Some(norm) = WorldState::normalize_predicate(eff) {
                    providers.entry(norm).or_default().push(tool_name.clone());
                }
            }
        }
        for list in providers.values_mut() {
            list.sort();
            list.dedup();
        }

        let mut results = BTreeMap::new();
        for target in targets {
            let Some(contract) = contracts.get(target) else {
                results.insert(target.clone(), ToolFeasibility::Ready);
                continue;
            };
            if world.satisfies(&contract.preconditions) {
                results.insert(target.clone(), ToolFeasibility::Ready);
                continue;
            }
            let missing: Vec<String> = world
                .missing(&contract.preconditions)
                .into_iter()
                .map(String::from)
                .collect();
            let mut visiting = BTreeSet::new();
            visiting.insert(target.clone());
            let mut established = world.predicates.clone();

            match self.resolve_predicates(
                &missing,
                contracts,
                risks,
                &providers,
                &mut visiting,
                &mut established,
                0,
            ) {
                Some((chain, depth)) => {
                    results.insert(
                        target.clone(),
                        ToolFeasibility::Reachable {
                            missing,
                            prerequisite_chain: chain,
                            depth,
                        },
                    );
                }
                None => {
                    results.insert(
                        target.clone(),
                        ToolFeasibility::Blocked {
                            reason: format!(
                                "unsatisfied precondition(s): {}",
                                missing.join(", ")
                            ),
                        },
                    );
                }
            }
        }
        results
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_predicates(
        &self,
        preds: &[String],
        contracts: &BTreeMap<String, ToolPreconditionContract>,
        risks: &BTreeMap<String, RiskLevel>,
        providers: &BTreeMap<String, Vec<String>>,
        visiting: &mut BTreeSet<String>,
        established: &mut BTreeSet<String>,
        current_depth: usize,
    ) -> Option<(Vec<String>, usize)> {
        let mut combined_chain: Vec<String> = Vec::new();
        let mut seen_in_chain: BTreeSet<String> = BTreeSet::new();
        let mut max_depth = current_depth;

        for raw_pred in preds {
            let Some(pred) = WorldState::normalize_predicate(raw_pred) else {
                continue;
            };
            if established.contains(&pred) {
                continue;
            }
            if current_depth >= self.max_chain_depth {
                return None;
            }
            let enablers = providers.get(&pred)?;

            let mut best: Option<((usize, usize, u8, String), Vec<String>, BTreeSet<String>)> =
                None;

            for enabler_name in enablers {
                if visiting.contains(enabler_name) {
                    continue;
                }
                let Some(enabler_contract) = contracts.get(enabler_name) else {
                    continue;
                };
                let mut branch_established = established.clone();
                visiting.insert(enabler_name.clone());

                let sub_res = match enabler_contract.preconditions.is_empty() {
                    true => Some((Vec::new(), current_depth + 1)),
                    false => self.resolve_predicates(
                        &enabler_contract.preconditions,
                        contracts,
                        risks,
                        providers,
                        visiting,
                        &mut branch_established,
                        current_depth + 1,
                    ),
                };

                visiting.remove(enabler_name);

                let Some((mut sub_chain, branch_depth)) = sub_res else {
                    continue;
                };
                if !sub_chain.iter().any(|t| t == enabler_name) {
                    sub_chain.push(enabler_name.clone());
                }
                for eff in &enabler_contract.add_effects {
                    if let Some(norm) = WorldState::normalize_predicate(eff) {
                        branch_established.insert(norm);
                    }
                }
                let cost_rank = risks
                    .get(enabler_name)
                    .copied()
                    .map(risk_cost_rank)
                    .unwrap_or(0);
                let rank_key = (branch_depth, sub_chain.len(), cost_rank, enabler_name.clone());
                let is_better = best
                    .as_ref()
                    .is_none_or(|(prev_key, _, _)| rank_key < *prev_key);
                if is_better {
                    best = Some((rank_key, sub_chain, branch_established));
                }
            }

            let ((branch_depth, _, _, _), chosen_chain, next_established) = best?;
            max_depth = max_depth.max(branch_depth);
            *established = next_established;
            for step in chosen_chain {
                if seen_in_chain.insert(step.clone()) {
                    combined_chain.push(step);
                }
            }
        }

        Some((combined_chain, max_depth))
    }

    /// Projects `selected_specs` onto the Dynamic Ready Frontier `F*(S*, W)`:
    /// - Keeps only tools whose preconditions are satisfied in `world`.
    /// - Prunes prerequisite tools whose `add_effects` are already established in `world`.
    /// - Records locked downstream tools strictly as an opaque `locked_count` (Pink-Elephant Opacity).
    pub fn project_ready_frontier(
        selected_specs: Vec<ToolSpec>,
        prereq_names: &BTreeSet<String>,
        contracts: &BTreeMap<String, ToolPreconditionContract>,
        world: &WorldState,
    ) -> ReadyFrontierReport {
        let mut ready_tools: Vec<ToolSpec> = Vec::with_capacity(selected_specs.len());
        let mut fallback_ready: Vec<ToolSpec> = Vec::new();
        let mut ready_contracts: BTreeMap<String, ToolPreconditionContract> = BTreeMap::new();
        let mut prerequisite_order: Vec<String> = Vec::new();
        let mut locked_count = 0usize;
        let mut completed_prereq_count = 0usize;

        for spec in selected_specs {
            let contract = contracts.get(&spec.name).cloned().unwrap_or_default();
            let is_ready = world.satisfies(&contract.preconditions);
            if !is_ready {
                locked_count = locked_count.saturating_add(1);
                continue;
            }
            let is_prereq = prereq_names.contains(&spec.name);
            let done_prereq = is_prereq
                && !contract.add_effects.is_empty()
                && world.satisfies(&contract.add_effects);
            if done_prereq {
                completed_prereq_count = completed_prereq_count.saturating_add(1);
                fallback_ready.push(spec);
                continue;
            }
            if is_prereq {
                prerequisite_order.push(spec.name.clone());
            }
            if !contract.is_empty() {
                ready_contracts.insert(spec.name.clone(), contract);
            }
            ready_tools.push(spec);
        }

        if ready_tools.is_empty() && !fallback_ready.is_empty() {
            for spec in fallback_ready {
                if let Some(c) = contracts.get(&spec.name)
                    && !c.is_empty()
                {
                    ready_contracts.insert(spec.name.clone(), c.clone());
                }
                ready_tools.push(spec);
            }
        }

        ReadyFrontierReport {
            ready_tools,
            contracts: ready_contracts,
            prerequisite_order,
            locked_count,
            completed_prereq_count,
        }
    }
}

/// Renders an opaque, Pink-Elephant-safe workflow status banner for `tool_search` results:
/// NEVER mentions locked downstream tool names — only ready prerequisites and opaque step counts.
pub fn format_ready_frontier_banner(report: &ReadyFrontierReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !report.prerequisite_order.is_empty() {
        lines.push(format!(
            "PREREQUISITE ORDER (run ready enabler(s) first): {}",
            report.prerequisite_order.join(" -> ")
        ));
    }
    if report.locked_count > 0 {
        lines.push(format!(
            "WORKFLOW PROGRESS: {} downstream step(s) will unlock automatically once ready prerequisites complete.",
            report.locked_count
        ));
    }
    if report.completed_prereq_count > 0 {
        lines.push(format!(
            "COMPLETED PREREQUISITES: {} step(s) already satisfied in current session state.",
            report.completed_prereq_count
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dummy_spec(name: &str, risk: RiskLevel) -> ToolSpec {
        ToolSpec {
            name: name.to_string(),
            description: format!("Tool {name}"),
            parameters: json!({"type": "object", "properties": {}}),
            risk,
        }
    }

    #[test]
    fn horn_chaining_resolves_multi_hop_zero_overlap_and_enforces_pink_elephant_opacity() {
        let mut contracts = BTreeMap::new();
        contracts.insert(
            "vault_unlock".into(),
            ToolPreconditionContract {
                add_effects: vec!["vault:unlocked".into()],
                ..Default::default()
            },
        );
        contracts.insert(
            "ci_verify".into(),
            ToolPreconditionContract {
                preconditions: vec!["vault:unlocked".into()],
                add_effects: vec!["ci:green".into()],
                ..Default::default()
            },
        );
        contracts.insert(
            "docs_publish_release".into(),
            ToolPreconditionContract {
                preconditions: vec!["ci:green".into()],
                ..Default::default()
            },
        );
        contracts.insert(
            "impossible_tool".into(),
            ToolPreconditionContract {
                preconditions: vec!["unobtainable:key".into()],
                ..Default::default()
            },
        );

        let risks = BTreeMap::from([
            ("vault_unlock".into(), RiskLevel::Safe),
            ("ci_verify".into(), RiskLevel::Safe),
            ("docs_publish_release".into(), RiskLevel::Dangerous),
            ("impossible_tool".into(), RiskLevel::Dangerous),
        ]);

        let engine = LogicLatticeEngine::default();
        let mut world = WorldState::new();

        let eval = engine.evaluate_targets(
            &["docs_publish_release".into(), "impossible_tool".into()],
            &contracts,
            &risks,
            &world,
        );
        assert_eq!(
            eval.get("docs_publish_release"),
            Some(&ToolFeasibility::Reachable {
                missing: vec!["ci:green".into()],
                prerequisite_chain: vec!["vault_unlock".into(), "ci_verify".into()],
                depth: 2,
            })
        );
        assert!(matches!(
            eval.get("impossible_tool"),
            Some(ToolFeasibility::Blocked { .. })
        ));

        // Turn 1: Only `vault_unlock` is ready; `ci_verify` and `docs_publish_release` are locked.
        let selected = vec![
            dummy_spec("vault_unlock", RiskLevel::Safe),
            dummy_spec("ci_verify", RiskLevel::Safe),
            dummy_spec("docs_publish_release", RiskLevel::Dangerous),
        ];
        let prereqs = BTreeSet::from(["vault_unlock".into(), "ci_verify".into()]);
        let r1 = LogicLatticeEngine::project_ready_frontier(
            selected.clone(),
            &prereqs,
            &contracts,
            &world,
        );
        assert_eq!(r1.ready_tools.len(), 1);
        assert_eq!(r1.ready_tools[0].name, "vault_unlock");
        assert_eq!(r1.locked_count, 2);
        let banner1 = format_ready_frontier_banner(&r1);
        assert!(banner1.contains("2 downstream step(s)"));
        assert!(!banner1.contains("docs_publish_release"));
        assert!(!banner1.contains("ci_verify"));

        // Turn 2: `vault_unlock` succeeds -> `vault_unlock` pruned, `ci_verify` unlocks!
        world.apply_effects(&["vault:unlocked".into()], &[]);
        let r2 = LogicLatticeEngine::project_ready_frontier(
            selected.clone(),
            &prereqs,
            &contracts,
            &world,
        );
        assert_eq!(r2.ready_tools.len(), 1);
        assert_eq!(r2.ready_tools[0].name, "ci_verify");
        assert_eq!(r2.locked_count, 1);
        assert_eq!(r2.completed_prereq_count, 1);

        // Turn 3: `ci_verify` succeeds -> `docs_publish_release` unlocks!
        world.apply_effects(&["ci:green".into()], &[]);
        let r3 = LogicLatticeEngine::project_ready_frontier(selected, &prereqs, &contracts, &world);
        assert_eq!(r3.ready_tools.len(), 1);
        assert_eq!(r3.ready_tools[0].name, "docs_publish_release");
        assert_eq!(r3.locked_count, 0);
        assert_eq!(r3.completed_prereq_count, 2);
    }

    #[test]
    fn horn_chaining_breaks_cycles_without_infinite_recursion() {
        let mut contracts = BTreeMap::new();
        contracts.insert(
            "a".into(),
            ToolPreconditionContract {
                preconditions: vec!["p_b".into()],
                add_effects: vec!["p_a".into()],
                ..Default::default()
            },
        );
        contracts.insert(
            "b".into(),
            ToolPreconditionContract {
                preconditions: vec!["p_a".into()],
                add_effects: vec!["p_b".into()],
                ..Default::default()
            },
        );
        let engine = LogicLatticeEngine::default();
        let eval = engine.evaluate_targets(
            &["a".into()],
            &contracts,
            &BTreeMap::new(),
            &WorldState::new(),
        );
        assert!(matches!(eval.get("a"), Some(ToolFeasibility::Blocked { .. })));
    }
}
