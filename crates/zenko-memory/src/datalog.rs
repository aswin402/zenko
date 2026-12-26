//! Stratified **Semi-Naive Recursive `Datalog` Reasoning Engine** with Verifiable Derivation
//! Proof Trees (100% pure Rust, zero external crates, zero regex, zero production `.unwrap()`).
//!
//! Projects Zenko's live [`KnowledgeGraphSnapshot`] (nodes, domains, tags, communities, god-nodes,
//! parent hierarchy, and typed edges) into an Extensional Database (`EDB`), validates stratification
//! (rejecting unstratifiable negative recursion), evaluates recursive Horn clauses to fixpoint via
//! semi-naive delta propagation, and emits exact derivation proof trees (`explain_fact`).
//!
//! Example program:
//! ```text
//! reaches(X, Y) :- depends_on(X, Y).
//! reaches(X, Z) :- reaches(X, Y), depends_on(Y, Z).
//! unaudited_risk(X) :- reaches(X, Y), has_tag(Y, "unsafe"), !has_tag(X, "audited").
//! ```

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use zenko_core::{
    DATALOG_MAX_DERIVED_FACTS, DATALOG_MAX_ITERATIONS, KnowledgeGraphSnapshot, Result, ZenkoError,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct DatalogFact {
    pub predicate: String,
    pub args: Vec<String>,
}

impl DatalogFact {
    pub fn new(predicate: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            predicate: predicate.into().to_ascii_lowercase(),
            args,
        }
    }

    pub fn display(&self) -> String {
        format!("{}({})", self.predicate, self.args.join(", "))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatalogTerm {
    Var(String),
    Const(String),
    Wildcard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatalogAtom {
    pub predicate: String,
    pub terms: Vec<DatalogTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatalogLiteral {
    pub negated: bool,
    pub atom: DatalogAtom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatalogRule {
    pub name: String,
    pub head: DatalogAtom,
    pub body: Vec<DatalogLiteral>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DerivationStep {
    pub fact: DatalogFact,
    pub rule_name: String,
    pub premises: Vec<DatalogFact>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatalogEvalReport {
    pub edb_fact_count: usize,
    pub derived_facts: Vec<DatalogFact>,
    pub facts_by_pred: BTreeMap<String, BTreeSet<Vec<String>>>,
    #[serde(skip)]
    pub derivations: BTreeMap<DatalogFact, DerivationStep>,
    pub iterations: usize,
    pub strata_count: usize,
    pub truncated: bool,
}

impl DatalogEvalReport {
    pub fn query_predicate(&self, predicate: &str) -> Vec<DatalogFact> {
        let key = predicate.trim().to_ascii_lowercase();
        self.facts_by_pred
            .get(&key)
            .map(|set| {
                set.iter()
                    .map(|args| DatalogFact::new(key.clone(), args.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn explain_fact(&self, fact: &DatalogFact, max_depth: usize) -> String {
        let mut out = String::new();
        let mut visited = BTreeSet::new();
        self.write_proof(fact, 0, max_depth, &mut visited, &mut out);
        out
    }

    fn write_proof(
        &self,
        fact: &DatalogFact,
        indent: usize,
        max_depth: usize,
        visited: &mut BTreeSet<DatalogFact>,
        out: &mut String,
    ) {
        let pad = "  ".repeat(indent);
        if let Some(step) = self.derivations.get(fact) {
            let _ = writeln!(out, "{pad}- {} [via {}]", fact.display(), step.rule_name);
            if indent < max_depth && visited.insert(fact.clone()) {
                for prem in &step.premises {
                    self.write_proof(prem, indent + 1, max_depth, visited, out);
                }
            }
        } else {
            let exists = self
                .facts_by_pred
                .get(&fact.predicate)
                .is_some_and(|s| s.contains(&fact.args));
            let tag = match exists {
                true => "EDB base fact",
                false => "NOT DERIVED",
            };
            let _ = writeln!(out, "{pad}- {} [{tag}]", fact.display());
        }
    }
}

/// Projects Zenko's live [`KnowledgeGraphSnapshot`] into a Datalog Extensional Database (`EDB`).
pub fn project_knowledge_graph_to_edb(
    snapshot: &KnowledgeGraphSnapshot,
) -> BTreeMap<String, BTreeSet<Vec<String>>> {
    let mut db: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
    let mut add = |pred: &str, args: Vec<String>| {
        let p = sanitize_predicate_name(pred);
        if !p.is_empty() {
            db.entry(p).or_default().insert(args);
        }
    };

    for node in &snapshot.nodes {
        add("node", vec![node.id.clone(), node.label.clone()]);
        add(
            "domain",
            vec![node.id.clone(), node.domain.as_str().to_string()],
        );
        if !node.subtype.trim().is_empty() {
            add(
                "subtype",
                vec![node.id.clone(), node.subtype.to_ascii_lowercase()],
            );
        }
        add(
            "community",
            vec![node.id.clone(), node.community_id.to_string()],
        );
        if node.is_god_node {
            add("god_node", vec![node.id.clone()]);
        }
        if let Some(ref parent) = node.parent_id {
            add("parent", vec![node.id.clone(), parent.clone()]);
        }
        for tag in &node.tags {
            let t = tag.trim().to_ascii_lowercase();
            if !t.is_empty() {
                add("has_tag", vec![node.id.clone(), t]);
            }
        }
    }

    for edge in &snapshot.edges {
        let kind = sanitize_predicate_name(&edge.kind);
        add("edge", vec![edge.from.clone(), kind.clone(), edge.to.clone()]);
        if !kind.is_empty() {
            add(&kind, vec![edge.from.clone(), edge.to.clone()]);
        }
    }

    db
}

fn sanitize_predicate_name(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() || c == '_' {
            true => c,
            false => '_',
        })
        .collect()
}

/// Parses `.`-terminated Horn-clause rules (ignoring `#`, `%`, `//` comments).
pub fn parse_datalog_rules(program: &str) -> Result<Vec<DatalogRule>> {
    let mut cleaned = String::with_capacity(program.len());
    for line in program.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with('%')
            || trimmed.starts_with("//")
        {
            continue;
        }
        cleaned.push_str(trimmed);
        cleaned.push(' ');
    }

    let mut rules = Vec::new();
    for (idx, raw_stmt) in split_top_level_dots(&cleaned).into_iter().enumerate() {
        let stmt = raw_stmt.trim();
        if stmt.is_empty() {
            continue;
        }
        let (head_str, body_str) = stmt
            .split_once(":-")
            .ok_or_else(|| ZenkoError::Tool(format!("Datalog rule missing `:-`: `{stmt}`")))?;
        let head = parse_atom(head_str.trim())?;
        let body_parts = split_top_level_commas(body_str.trim());
        if body_parts.is_empty() {
            return Err(ZenkoError::Tool(format!(
                "Datalog rule has empty body: `{stmt}`"
            )));
        }
        let mut body = Vec::with_capacity(body_parts.len());
        for part in body_parts {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let (negated, atom_str) = match (p.strip_prefix('!'), p.strip_prefix("not ")) {
                (Some(rest), _) => (true, rest.trim()),
                (None, Some(rest)) => (true, rest.trim()),
                (None, None) => (false, p),
            };
            body.push(DatalogLiteral {
                negated,
                atom: parse_atom(atom_str)?,
            });
        }
        // Range-restriction safety check: every head variable must appear in at least one positive literal.
        let pos_vars: BTreeSet<&str> = body
            .iter()
            .filter(|l| !l.negated)
            .flat_map(|l| l.atom.terms.iter())
            .filter_map(|t| match t {
                DatalogTerm::Var(v) => Some(v.as_str()),
                _ => None,
            })
            .collect();
        for term in &head.terms {
            if let DatalogTerm::Var(v) = term
                && !pos_vars.contains(v.as_str())
            {
                return Err(ZenkoError::Tool(format!(
                    "Datalog rule `{stmt}` has unbound head variable `{v}` (must appear in a positive body literal)"
                )));
            }
        }
        rules.push(DatalogRule {
            name: format!("rule_{}", idx + 1),
            head,
            body,
        });
    }

    if rules.is_empty() {
        return Err(ZenkoError::Tool(
            "Datalog program parsed to zero rules (terminate each rule with `.`)".into(),
        ));
    }
    Ok(rules)
}

fn split_top_level_dots(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_quotes = false;
    let mut quote_ch = '"';
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quotes = true;
                quote_ch = ch;
            }
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => {
                out.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_quotes = false;
    let mut quote_ch = '"';
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quotes = true;
                quote_ch = ch;
            }
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn parse_atom(raw: &str) -> Result<DatalogAtom> {
    let open = raw
        .find('(')
        .ok_or_else(|| ZenkoError::Tool(format!("Datalog atom missing `(`: `{raw}`")))?;
    let close = raw
        .rfind(')')
        .ok_or_else(|| ZenkoError::Tool(format!("Datalog atom missing `)`: `{raw}`")))?;
    if close <= open {
        return Err(ZenkoError::Tool(format!("Malformed Datalog atom: `{raw}`")));
    }
    let predicate = sanitize_predicate_name(&raw[..open]);
    if predicate.is_empty() {
        return Err(ZenkoError::Tool(format!(
            "Empty predicate in Datalog atom: `{raw}`"
        )));
    }
    let inner = &raw[open + 1..close];
    let mut terms = Vec::new();
    for part in split_top_level_commas(inner) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let parsed = match t {
            "_" => DatalogTerm::Wildcard,
            s if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
                || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2) =>
            {
                DatalogTerm::Const(s[1..s.len() - 1].to_string())
            }
            s if s
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase() || c == '?') =>
            {
                DatalogTerm::Var(s.trim_start_matches('?').to_string())
            }
            s => DatalogTerm::Const(s.to_string()),
        };
        terms.push(parsed);
    }
    Ok(DatalogAtom { predicate, terms })
}

/// Computes Bellman-Ford predicate stratification order.
/// Returns `Err` when a negative recursion cycle makes the program unstratifiable.
fn stratify_rules(rules: &[DatalogRule]) -> Result<Vec<Vec<usize>>> {
    let mut preds: BTreeSet<&str> = BTreeSet::new();
    for r in rules {
        preds.insert(r.head.predicate.as_str());
        for lit in &r.body {
            preds.insert(lit.atom.predicate.as_str());
        }
    }
    let max_stratum = preds.len().max(1);
    let mut stratum: BTreeMap<&str, usize> = preds.iter().map(|&p| (p, 0usize)).collect();

    for _ in 0..=max_stratum {
        let mut changed = false;
        for r in rules {
            let h = r.head.predicate.as_str();
            let cur_h = stratum.get(h).copied().unwrap_or(0);
            let mut next_h = cur_h;
            for lit in &r.body {
                let b_s = stratum.get(lit.atom.predicate.as_str()).copied().unwrap_or(0);
                let req = match lit.negated {
                    true => b_s + 1,
                    false => b_s,
                };
                if req > next_h {
                    next_h = req;
                }
            }
            if next_h > max_stratum {
                return Err(ZenkoError::Tool(format!(
                    "Unstratifiable Datalog program: negative recursion cycle involving predicate `{h}`"
                )));
            }
            if next_h != cur_h {
                stratum.insert(h, next_h);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut grouped: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, r) in rules.iter().enumerate() {
        let s = stratum.get(r.head.predicate.as_str()).copied().unwrap_or(0);
        grouped.entry(s).or_default().push(idx);
    }
    Ok(grouped.into_values().collect())
}

fn unify_atom(
    atom: &DatalogAtom,
    tuple: &[String],
    env: &BTreeMap<String, String>,
) -> Option<BTreeMap<String, String>> {
    if atom.terms.len() != tuple.len() {
        return None;
    }
    let mut next = env.clone();
    for (term, val) in atom.terms.iter().zip(tuple.iter()) {
        match term {
            DatalogTerm::Wildcard => {}
            DatalogTerm::Const(c) => {
                if c != val {
                    return None;
                }
            }
            DatalogTerm::Var(v) => match next.get(v) {
                Some(bound) if bound != val => return None,
                Some(_) => {}
                None => {
                    next.insert(v.clone(), val.clone());
                }
            },
        }
    }
    Some(next)
}

fn ground_atom(atom: &DatalogAtom, env: &BTreeMap<String, String>) -> Option<DatalogFact> {
    let mut args = Vec::with_capacity(atom.terms.len());
    for term in &atom.terms {
        match term {
            DatalogTerm::Const(c) => args.push(c.clone()),
            DatalogTerm::Var(v) => args.push(env.get(v)?.clone()),
            DatalogTerm::Wildcard => return None,
        }
    }
    Some(DatalogFact::new(atom.predicate.clone(), args))
}

fn matches_any_tuple(
    atom: &DatalogAtom,
    env: &BTreeMap<String, String>,
    db: &BTreeMap<String, BTreeSet<Vec<String>>>,
) -> bool {
    let Some(tuples) = db.get(&atom.predicate) else {
        return false;
    };
    tuples
        .iter()
        .any(|tup| unify_atom(atom, tup, env).is_some())
}

fn eval_positive_join(
    pos_lits: &[&DatalogLiteral],
    idx: usize,
    delta_lit_idx: Option<usize>,
    env: &BTreeMap<String, String>,
    premises: &mut Vec<DatalogFact>,
    db: &BTreeMap<String, BTreeSet<Vec<String>>>,
    delta: &BTreeMap<String, BTreeSet<Vec<String>>>,
    out: &mut Vec<(BTreeMap<String, String>, Vec<DatalogFact>)>,
    cap: usize,
) {
    if out.len() >= cap {
        return;
    }
    if idx == pos_lits.len() {
        out.push((env.clone(), premises.clone()));
        return;
    }
    let lit = pos_lits[idx];
    let source_table = match delta_lit_idx == Some(idx) {
        true => delta.get(&lit.atom.predicate),
        false => db.get(&lit.atom.predicate),
    };
    let Some(tuples) = source_table else {
        return;
    };
    for tup in tuples {
        if out.len() >= cap {
            break;
        }
        if let Some(next_env) = unify_atom(&lit.atom, tup, env) {
            premises.push(DatalogFact::new(lit.atom.predicate.clone(), tup.clone()));
            eval_positive_join(
                pos_lits,
                idx + 1,
                delta_lit_idx,
                &next_env,
                premises,
                db,
                delta,
                out,
                cap,
            );
            premises.pop();
        }
    }
}

/// Evaluates stratified recursive `rules` over `edb` to fixpoint via semi-naive delta propagation.
pub fn evaluate_datalog(
    edb: BTreeMap<String, BTreeSet<Vec<String>>>,
    rules: &[DatalogRule],
    max_derived: usize,
) -> Result<DatalogEvalReport> {
    let strata = stratify_rules(rules)?;
    let strata_count = strata.len();
    let cap = max_derived.clamp(1, DATALOG_MAX_DERIVED_FACTS);

    let edb_fact_count: usize = edb.values().map(BTreeSet::len).sum();
    let mut facts = edb;
    let mut derived_facts: Vec<DatalogFact> = Vec::new();
    let mut derivations: BTreeMap<DatalogFact, DerivationStep> = BTreeMap::new();
    let mut iterations = 0usize;
    let mut truncated = false;

    for stratum_rule_indices in strata {
        let mut delta: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
        let mut first_pass = true;

        for _ in 0..DATALOG_MAX_ITERATIONS {
            iterations += 1;
            let mut newly_derived: Vec<(DatalogFact, String, Vec<DatalogFact>)> = Vec::new();

            for &r_idx in &stratum_rule_indices {
                let rule = &rules[r_idx];
                let pos_lits: Vec<&DatalogLiteral> =
                    rule.body.iter().filter(|l| !l.negated).collect();
                let neg_lits: Vec<&DatalogLiteral> =
                    rule.body.iter().filter(|l| l.negated).collect();

                let join_modes: Vec<Option<usize>> = match first_pass {
                    true => vec![None],
                    false => (0..pos_lits.len())
                        .filter(|&k| delta.contains_key(&pos_lits[k].atom.predicate))
                        .map(Some)
                        .collect(),
                };

                for mode in join_modes {
                    let mut bindings = Vec::new();
                    let mut prem_buf = Vec::new();
                    eval_positive_join(
                        &pos_lits,
                        0,
                        mode,
                        &BTreeMap::new(),
                        &mut prem_buf,
                        &facts,
                        &delta,
                        &mut bindings,
                        cap.saturating_sub(derived_facts.len()).max(64),
                    );
                    for (env, premises) in bindings {
                        let neg_ok = neg_lits
                            .iter()
                            .all(|nl| !matches_any_tuple(&nl.atom, &env, &facts));
                        if !neg_ok {
                            continue;
                        }
                        if let Some(head_fact) = ground_atom(&rule.head, &env) {
                            let already = facts
                                .get(&head_fact.predicate)
                                .is_some_and(|s| s.contains(&head_fact.args));
                            if !already {
                                newly_derived.push((head_fact, rule.name.clone(), premises));
                            }
                        }
                    }
                }
            }

            first_pass = false;
            let mut next_delta: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
            for (fact, rule_name, premises) in newly_derived {
                if derived_facts.len() >= cap {
                    truncated = true;
                    break;
                }
                let inserted = facts
                    .entry(fact.predicate.clone())
                    .or_default()
                    .insert(fact.args.clone());
                if inserted {
                    next_delta
                        .entry(fact.predicate.clone())
                        .or_default()
                        .insert(fact.args.clone());
                    derivations.insert(
                        fact.clone(),
                        DerivationStep {
                            fact: fact.clone(),
                            rule_name,
                            premises,
                        },
                    );
                    derived_facts.push(fact);
                }
            }

            if truncated || next_delta.is_empty() {
                break;
            }
            delta = next_delta;
        }
        if truncated {
            break;
        }
    }

    Ok(DatalogEvalReport {
        edb_fact_count,
        derived_facts,
        facts_by_pred: facts,
        derivations,
        iterations,
        strata_count,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datalog_computes_recursive_closure_stratified_negation_and_proof_tree() {
        let mut edb: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
        for (a, b) in [("api", "auth"), ("auth", "db"), ("worker", "db")] {
            edb.entry("depends_on".into())
                .or_default()
                .insert(vec![a.into(), b.into()]);
        }
        edb.entry("has_tag".into())
            .or_default()
            .insert(vec!["db".into(), "pii".into()]);
        edb.entry("has_tag".into())
            .or_default()
            .insert(vec!["auth".into(), "audited".into()]);

        let program = r#"
            # Transitive dependency reachability + stratified security audit
            reaches(X, Y) :- depends_on(X, Y).
            reaches(X, Z) :- reaches(X, Y), depends_on(Y, Z).
            unaudited_pii_path(X) :- reaches(X, Y), has_tag(Y, "pii"), !has_tag(X, "audited").
        "#;
        let rules = parse_datalog_rules(program).expect("parse");
        let rep = evaluate_datalog(edb, &rules, 500).expect("eval");

        assert_eq!(rep.strata_count, 2);
        let reaches = rep.query_predicate("reaches");
        assert!(reaches.contains(&DatalogFact::new("reaches", vec!["api".into(), "db".into()])));

        let risky = rep.query_predicate("unaudited_pii_path");
        assert!(risky.contains(&DatalogFact::new("unaudited_pii_path", vec!["api".into()])));
        assert!(risky.contains(&DatalogFact::new("unaudited_pii_path", vec!["worker".into()])));
        // `auth` has `audited` tag so stratified negation excludes it
        assert!(!risky.contains(&DatalogFact::new("unaudited_pii_path", vec!["auth".into()])));

        let proof = rep.explain_fact(
            &DatalogFact::new("unaudited_pii_path", vec!["api".into()]),
            6,
        );
        assert!(proof.contains("[via rule_3]"));
        assert!(proof.contains("[EDB base fact]"));
    }

    #[test]
    fn datalog_rejects_unstratifiable_negative_recursion() {
        let rules = parse_datalog_rules("a(X) :- node(X), !b(X).\nb(X) :- node(X), !a(X).")
            .expect("parse");
        let err = evaluate_datalog(BTreeMap::new(), &rules, 100).expect_err("must reject");
        assert!(err.to_string().contains("Unstratifiable"));
    }
}
