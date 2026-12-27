//! Guarded Bi-Temporal Belief Revision, Subjective Logic (`Opinion(b, d, u, a)`),
//! and `StateMem` Downstream Staleness Cascade Helpers.
//! Pure Rust, zero regex, zero external crates, zero `.unwrap()`.

use serde::{Deserialize, Serialize};
use zenko_core::{
    BELIEF_AUTHORITY_WEIGHT, BELIEF_REVISION_DOMINANCE_MARGIN, BELIEF_TRUST_GAP_QUARANTINE,
    MEMORY_AUTHORITY_RANK_ASSISTANT, MEMORY_AUTHORITY_RANK_UNTRUSTED_TOOL,
    MEMORY_AUTHORITY_RANK_USER, MEMORY_AUTHORITY_RANK_VERIFIED_TOOL, MemoryKind,
    STATEMEM_BELIEF_UNCERTAINTY_SHIFT,
};

/// MemKernel-style write/supersession authority ring (`User > VerifiedTool > UntrustedTool > Assistant`).
/// Guarantees untrusted tool/web/subagent outputs or assistant chatter can never overwrite or
/// archive user-asserted rules/preferences or higher-authority verified entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum MemoryAuthorityTier {
    Assistant = MEMORY_AUTHORITY_RANK_ASSISTANT,
    UntrustedTool = MEMORY_AUTHORITY_RANK_UNTRUSTED_TOOL,
    VerifiedTool = MEMORY_AUTHORITY_RANK_VERIFIED_TOOL,
    User = MEMORY_AUTHORITY_RANK_USER,
}

impl MemoryAuthorityTier {
    pub const fn rank(self) -> u8 {
        self as u8
    }

    pub const fn can_override(self, existing: Self) -> bool {
        self.rank() >= existing.rank()
    }

    /// Deterministically resolves the write-authority ring from `(source_trust, memory_kind)`
    /// without `if/else` ladders.
    pub fn classify(source_trust: SourceTrust, kind: MemoryKind) -> Self {
        match (source_trust, kind) {
            (SourceTrust::HumanSpec, _) => Self::User,
            (SourceTrust::Unverified, _) => Self::UntrustedTool,
            (_, MemoryKind::User | MemoryKind::Feedback) => Self::User,
            (SourceTrust::VerifiedTest | SourceTrust::VerifiedTool, _) => Self::VerifiedTool,
            (SourceTrust::InternalWorkspace, _) => Self::UntrustedTool,
            (SourceTrust::AgentInferred, _) => Self::Assistant,
        }
    }

    pub fn classify_raw(source_trust: &str, kind: &str) -> Self {
        Self::classify(SourceTrust::parse(source_trust), MemoryKind::from_str_loose(kind))
    }
}

/// Kernel authority gate: returns `true` iff a memory with `(new_trust, new_kind)` is allowed to
/// supersede or archive an existing memory with `(old_trust, old_kind)` (immutable entries are
/// always protected).
pub fn can_supersede_memory(
    new_trust: &str,
    new_kind: &str,
    old_trust: &str,
    old_kind: &str,
    old_immutable: bool,
) -> bool {
    if old_immutable {
        return false;
    }
    let incoming = MemoryAuthorityTier::classify_raw(new_trust, new_kind);
    let existing = MemoryAuthorityTier::classify_raw(old_trust, old_kind);
    incoming.can_override(existing)
}

/// Epistemic source trust hierarchy governing AGM belief revision and anti-poisoning guards.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SourceTrust {
    Unverified = 0,
    #[default]
    AgentInferred = 1,
    InternalWorkspace = 2,
    HumanSpec = 3,
    VerifiedTool = 4,
    VerifiedTest = 5,
}

impl SourceTrust {
    pub const fn authority_rank(self) -> u8 {
        self as u8
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::AgentInferred => "agent_inferred",
            Self::InternalWorkspace => "internal_workspace",
            Self::HumanSpec => "human_spec",
            Self::VerifiedTool => "verified_tool",
            Self::VerifiedTest => "verified_test",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "unverified" | "web" | "external" => Self::Unverified,
            "internal_workspace" | "workspace" | "repo" | "code" => Self::InternalWorkspace,
            "human_spec" | "human" | "user" => Self::HumanSpec,
            "verified_tool" | "tool" => Self::VerifiedTool,
            "verified_test" | "test" | "ci" => Self::VerifiedTest,
            _ => Self::AgentInferred,
        }
    }

    pub const fn default_opinion(self) -> Opinion {
        match self {
            Self::VerifiedTest => Opinion::new_unchecked(0.96, 0.01, 0.03, 0.50),
            Self::VerifiedTool => Opinion::new_unchecked(0.90, 0.02, 0.08, 0.50),
            Self::HumanSpec => Opinion::new_unchecked(0.88, 0.02, 0.10, 0.50),
            Self::InternalWorkspace => Opinion::new_unchecked(0.80, 0.04, 0.16, 0.50),
            Self::AgentInferred => Opinion::new_unchecked(0.68, 0.04, 0.28, 0.50),
            Self::Unverified => Opinion::new_unchecked(0.20, 0.10, 0.70, 0.50),
        }
    }
}

/// Binomial Subjective Logic opinion `w = (b, d, u, a)` satisfying `b + d + u = 1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opinion {
    pub belief: f64,
    pub disbelief: f64,
    pub uncertainty: f64,
    pub base_rate: f64,
}

impl Default for Opinion {
    fn default() -> Self {
        SourceTrust::AgentInferred.default_opinion()
    }
}

impl Opinion {
    const fn new_unchecked(belief: f64, disbelief: f64, uncertainty: f64, base_rate: f64) -> Self {
        Self {
            belief,
            disbelief,
            uncertainty,
            base_rate,
        }
    }

    /// Constructs a normalized Subjective Logic opinion guaranteeing `b + d + u = 1.0`.
    pub fn from_bdu(belief: f64, disbelief: f64, uncertainty: f64, base_rate: f64) -> Self {
        let b = belief.clamp(0.0, 1.0);
        let d = disbelief.clamp(0.0, 1.0);
        let u = uncertainty.clamp(0.0, 1.0);
        let sum = b + d + u;
        if sum <= f64::EPSILON {
            return Self::default();
        }
        Self {
            belief: b / sum,
            disbelief: d / sum,
            uncertainty: u / sum,
            base_rate: base_rate.clamp(0.0, 1.0),
        }
    }

    /// Reconstructs an opinion from persisted `(belief, uncertainty)` columns cleanly.
    pub fn from_stored(belief: f64, uncertainty: f64) -> Self {
        let b = belief.clamp(0.0, 1.0);
        let u = uncertainty.clamp(0.0, 1.0 - b);
        let d = (1.0 - b - u).clamp(0.0, 1.0);
        Self::from_bdu(b, d, u, 0.5)
    }

    /// Projected probability `P(w) = b + a * u`.
    pub fn projected_probability(self) -> f64 {
        (self.belief + self.base_rate * self.uncertainty).clamp(0.0, 1.0)
    }

    /// Composite epistemic strength weighting direct belief, certainty-weighted expectation, and disbelief.
    pub fn epistemic_strength(self) -> f64 {
        let p = self.projected_probability();
        (0.55 * self.belief + 0.30 * p * (1.0 - self.uncertainty) + 0.15 * p - 0.45 * self.disbelief)
            .clamp(0.0, 1.0)
    }

    /// Cumulative belief fusion (`w1 (+) w2`) for corroborating independent observations.
    pub fn cumulative_fuse(self, other: Self) -> Self {
        let kappa = self.uncertainty + other.uncertainty - self.uncertainty * other.uncertainty;
        if kappa <= 1e-9 {
            return Self::from_bdu(
                0.5 * (self.belief + other.belief),
                0.5 * (self.disbelief + other.disbelief),
                0.0,
                0.5 * (self.base_rate + other.base_rate),
            );
        }
        let b = (self.belief * other.uncertainty + other.belief * self.uncertainty) / kappa;
        let d = (self.disbelief * other.uncertainty + other.disbelief * self.uncertainty) / kappa;
        let u = (self.uncertainty * other.uncertainty) / kappa;
        Self::from_bdu(b, d, u, self.base_rate)
    }

    /// `StateMem` staleness shift: moves `fraction` of `belief` into `uncertainty` while preserving
    /// `b + d + u = 1.0` when an upstream dependency is superseded.
    pub fn shift_belief_to_uncertainty(self, fraction: f64) -> Self {
        let f = fraction.clamp(0.0, 0.95);
        let delta = self.belief * f;
        Self::from_bdu(
            (self.belief - delta).max(0.0),
            self.disbelief,
            (self.uncertainty + delta).min(1.0),
            self.base_rate,
        )
    }

    /// Default `StateMem` downstream attenuation (`STATEMEM_BELIEF_UNCERTAINTY_SHIFT = 0.35`).
    pub fn attenuate_for_stale_dependency(self) -> Self {
        self.shift_belief_to_uncertainty(STATEMEM_BELIEF_UNCERTAINTY_SHIFT)
    }
}

/// Canonical structured claim key (`subject::predicate::scope`) used for guarded AGM belief
/// revision (strictly opt-in for structured claims — never guessed from loose prose!).
pub fn canonical_claim_key(subject: &str, predicate: &str, scope: &str) -> Option<String> {
    let norm = |s: &str| -> String {
        s.trim()
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("_")
    };
    let s = norm(subject);
    let p = norm(predicate);
    if s.is_empty() || p.is_empty() {
        return None;
    }
    let sc = norm(scope);
    let scope_part = match sc.is_empty() {
        true => "global".to_string(),
        false => sc,
    };
    Some(format!("{s}::{p}::{scope_part}"))
}

/// Outcome of guarded AGM belief revision for a structured `claim_key` write.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BeliefRevisionDecision {
    /// No active claim shared this `claim_key` — insert cleanly.
    InsertNew,
    /// Same value corroborated — fuse opinions via cumulative Subjective Logic.
    Corroborate { fused: Opinion },
    /// Incoming claim cleanly supersedes older active claim (triggers `StateMem` staleness cascade).
    SupersedeOld { new_opinion: Opinion },
    /// Low-trust incoming claim attempted to overwrite high-trust truth — quarantine as disputed.
    QuarantineDisputed { attenuated: Opinion },
    /// Equal-authority contradiction — retain with conflict flag and weakened opinions.
    FlagConflict {
        old_weakened: Opinion,
        new_weakened: Opinion,
    },
}

impl BeliefRevisionDecision {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::InsertNew => "insert_new",
            Self::Corroborate { .. } => "corroborate",
            Self::SupersedeOld { .. } => "supersede_old",
            Self::QuarantineDisputed { .. } => "quarantine_disputed",
            Self::FlagConflict { .. } => "flag_conflict",
        }
    }
}

/// Evaluates guarded AGM belief revision between an existing active structured claim and an
/// incoming write sharing the exact same `claim_key`.
pub fn evaluate_structured_claim_revision(
    existing_value: &str,
    existing_opinion: Opinion,
    existing_trust: SourceTrust,
    incoming_value: &str,
    incoming_opinion: Opinion,
    incoming_trust: SourceTrust,
    incoming_is_newer_valid_time: bool,
) -> BeliefRevisionDecision {
    let same_val = existing_value
        .trim()
        .eq_ignore_ascii_case(incoming_value.trim());
    if same_val {
        return BeliefRevisionDecision::Corroborate {
            fused: existing_opinion.cumulative_fuse(incoming_opinion),
        };
    }

    let old_strength = existing_opinion.epistemic_strength();
    let new_strength = incoming_opinion.epistemic_strength();

    // Anti-poisoning guard: block low-trust claim from overwriting significantly stronger verified truth.
    let trust_gap = existing_trust
        .authority_rank()
        .saturating_sub(incoming_trust.authority_rank());
    if trust_gap >= BELIEF_TRUST_GAP_QUARANTINE && old_strength > new_strength + 0.25 {
        return BeliefRevisionDecision::QuarantineDisputed {
            attenuated: incoming_opinion.shift_belief_to_uncertainty(0.50),
        };
    }

    if incoming_is_newer_valid_time {
        return BeliefRevisionDecision::SupersedeOld {
            new_opinion: incoming_opinion,
        };
    }

    let old_weighted =
        old_strength + BELIEF_AUTHORITY_WEIGHT * f64::from(existing_trust.authority_rank());
    let new_weighted =
        new_strength + BELIEF_AUTHORITY_WEIGHT * f64::from(incoming_trust.authority_rank());

    if new_weighted >= old_weighted + BELIEF_REVISION_DOMINANCE_MARGIN {
        BeliefRevisionDecision::SupersedeOld {
            new_opinion: incoming_opinion,
        }
    } else if old_weighted >= new_weighted + BELIEF_REVISION_DOMINANCE_MARGIN {
        BeliefRevisionDecision::QuarantineDisputed {
            attenuated: incoming_opinion.shift_belief_to_uncertainty(0.45),
        }
    } else {
        BeliefRevisionDecision::FlagConflict {
            old_weakened: existing_opinion.shift_belief_to_uncertainty(0.30),
            new_weakened: incoming_opinion.shift_belief_to_uncertainty(0.30),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subjective_logic_fusion_and_statemem_shift_preserve_unit_sum() {
        let o1 = SourceTrust::AgentInferred.default_opinion();
        let o2 = SourceTrust::InternalWorkspace.default_opinion();
        let fused = o1.cumulative_fuse(o2);
        assert!((fused.belief + fused.disbelief + fused.uncertainty - 1.0).abs() < 1e-9);
        assert!(fused.belief > o1.belief && fused.uncertainty < o1.uncertainty);

        let stale = fused.attenuate_for_stale_dependency();
        assert!((stale.belief + stale.disbelief + stale.uncertainty - 1.0).abs() < 1e-9);
        assert!(stale.belief < fused.belief && stale.uncertainty > fused.uncertainty);
    }

    #[test]
    fn guarded_agm_blocks_low_trust_poisoning_and_allows_valid_supersession() {
        let verified = SourceTrust::VerifiedTest.default_opinion();
        let unverified = SourceTrust::Unverified.default_opinion();

        // Low-trust overwrite attempt against VerifiedTest is quarantined even with newer timestamp
        let blocked = evaluate_structured_claim_revision(
            "port=7878",
            verified,
            SourceTrust::VerifiedTest,
            "port=9999",
            unverified,
            SourceTrust::Unverified,
            true,
        );
        assert!(matches!(
            blocked,
            BeliefRevisionDecision::QuarantineDisputed { .. }
        ));

        // Same-trust newer valid time supersedes cleanly
        let ok = evaluate_structured_claim_revision(
            "port=7878",
            SourceTrust::InternalWorkspace.default_opinion(),
            SourceTrust::InternalWorkspace,
            "port=8080",
            SourceTrust::InternalWorkspace.default_opinion(),
            SourceTrust::InternalWorkspace,
            true,
        );
        assert!(matches!(ok, BeliefRevisionDecision::SupersedeOld { .. }));

        // Corroboration fuses opinions cleanly
        let corr = evaluate_structured_claim_revision(
            "port=7878",
            SourceTrust::AgentInferred.default_opinion(),
            SourceTrust::AgentInferred,
            "PORT=7878",
            SourceTrust::InternalWorkspace.default_opinion(),
            SourceTrust::InternalWorkspace,
            true,
        );
        assert!(matches!(corr, BeliefRevisionDecision::Corroborate { .. }));
    }

    #[test]
    fn memory_authority_ring_blocks_lower_trust_superseding_user_rules() {
        assert!(MemoryAuthorityTier::User.can_override(MemoryAuthorityTier::User));
        assert!(MemoryAuthorityTier::User.can_override(MemoryAuthorityTier::VerifiedTool));
        assert!(MemoryAuthorityTier::VerifiedTool.can_override(MemoryAuthorityTier::UntrustedTool));
        assert!(!MemoryAuthorityTier::UntrustedTool.can_override(MemoryAuthorityTier::User));
        assert!(!MemoryAuthorityTier::Assistant.can_override(MemoryAuthorityTier::User));

        // AgentInferred project note cannot supersede a User rule or HumanSpec
        assert!(!can_supersede_memory(
            "agent_inferred",
            "project",
            "human_spec",
            "project",
            false
        ));
        assert!(!can_supersede_memory(
            "unverified",
            "project",
            "agent_inferred",
            "user",
            false
        ));
        // User rule can supersede Assistant note, unless immutable
        assert!(can_supersede_memory(
            "human_spec",
            "user",
            "agent_inferred",
            "project",
            false
        ));
        assert!(!can_supersede_memory(
            "human_spec",
            "user",
            "agent_inferred",
            "project",
            true
        ));
    }
}
