//! Pure-Rust SARIF v2.1.0 serializer for Zenko Shield (`HarnessAuditReport`).
//!
//! Produces OASIS SARIF v2.1.0 JSON directly consumable by GitHub Code Scanning,
//! VS Code SARIF Viewer, GitLab SAST converters, and CI/CD security gates without
//! external converters, Python wrappers, or `.unwrap()` calls.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use zenko_core::{
    AuditFinding, AuditSeverity, HarnessAuditReport, SARIF_FALLBACK_ARTIFACT_URI,
    SARIF_FINGERPRINT_KEY, SARIF_SCHEMA_URI, SARIF_TOOL_INFO_URI, SARIF_TOOL_NAME, SARIF_VERSION,
};

/// Maps Zenko Shield `AuditSeverity` to canonical SARIF v2.1.0 `level`.
fn sarif_level(severity: AuditSeverity) -> &'static str {
    match severity {
        AuditSeverity::Critical | AuditSeverity::High => "error",
        AuditSeverity::Medium => "warning",
        AuditSeverity::Low | AuditSeverity::Info => "note",
    }
}

/// Maps Zenko Shield `AuditSeverity` to GitHub Code Scanning `security-severity` CVSS-scale score.
fn sarif_security_severity(severity: AuditSeverity) -> &'static str {
    match severity {
        AuditSeverity::Critical => "9.5",
        AuditSeverity::High => "7.8",
        AuditSeverity::Medium => "5.3",
        AuditSeverity::Low => "2.5",
        AuditSeverity::Info => "1.0",
    }
}

/// Normalizes a finding `location` into a valid SARIF `artifactLocation.uri`.
/// Preserves virtual URIs (`mcp://`, `zenko://`, `https://`), converts backslashes,
/// strips the workspace prefix when present so CI tools map files cleanly, and
/// percent-encodes spaces deterministically (zero regex).
pub fn normalize_sarif_artifact_uri(location: &str, workspace_dir: &str) -> String {
    let trimmed = location.trim();
    if trimmed.is_empty() {
        return SARIF_FALLBACK_ARTIFACT_URI.to_string();
    }
    if trimmed.contains("://") {
        return trimmed.replace(' ', "%20");
    }

    let loc_norm = trimmed.replace('\\', "/");
    let ws_norm = workspace_dir
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();

    let stripped = match !ws_norm.is_empty() {
        true => match loc_norm.strip_prefix(&ws_norm) {
            Some("") => ".",
            Some(rest) => rest.strip_prefix('/').unwrap_or(rest),
            None => loc_norm.as_str(),
        },
        false => loc_norm.as_str(),
    };

    let clean = stripped.strip_prefix("./").unwrap_or(stripped).trim();
    match clean.is_empty() {
        true => SARIF_FALLBACK_ARTIFACT_URI.to_string(),
        false => clean.replace(' ', "%20"),
    }
}

/// Stable deterministic SHA-256 fingerprint for SARIF `partialFingerprints` alert tracking.
fn finding_fingerprint(finding: &AuditFinding, normalized_uri: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(finding.id.as_bytes());
    hasher.update([0]);
    hasher.update(finding.category.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(normalized_uri.as_bytes());
    hasher.update([0]);
    hasher.update(finding.title.as_bytes());
    let digest = hasher.finalize();
    hex::encode(&digest[..16])
}

/// Renders a `HarnessAuditReport` into a compliant OASIS SARIF v2.1.0 JSON document.
pub fn render_harness_audit_sarif(report: &HarnessAuditReport) -> Value {
    let mut rule_indices: BTreeMap<&str, usize> = BTreeMap::new();
    let mut rules: Vec<Value> = Vec::new();
    let mut results: Vec<Value> = Vec::with_capacity(report.findings.len());

    for finding in &report.findings {
        let rule_index = match rule_indices.get(finding.id.as_str()) {
            Some(&idx) => idx,
            None => {
                let idx = rules.len();
                rule_indices.insert(finding.id.as_str(), idx);
                rules.push(json!({
                    "id": finding.id,
                    "name": finding.id,
                    "shortDescription": { "text": finding.title },
                    "fullDescription": { "text": finding.detail },
                    "help": { "text": finding.remediation },
                    "defaultConfiguration": {
                        "level": sarif_level(finding.severity),
                    },
                    "properties": {
                        "category": finding.category.as_str(),
                        "categoryLabel": finding.category.label(),
                        "security-severity": sarif_security_severity(finding.severity),
                        "tags": ["security", "zenko-shield", finding.category.as_str()],
                    }
                }));
                idx
            }
        };

        let artifact_uri = normalize_sarif_artifact_uri(&finding.location, &report.workspace_dir);
        let fingerprint = finding_fingerprint(finding, &artifact_uri);

        results.push(json!({
            "ruleId": finding.id,
            "ruleIndex": rule_index,
            "level": sarif_level(finding.severity),
            "message": {
                "text": format!(
                    "{} — {} Remediation: {}",
                    finding.title, finding.detail, finding.remediation
                )
            },
            "locations": [
                {
                    "physicalLocation": {
                        "artifactLocation": {
                            "uri": artifact_uri,
                        }
                    }
                }
            ],
            "partialFingerprints": {
                SARIF_FINGERPRINT_KEY: fingerprint,
            },
            "properties": {
                "category": finding.category.as_str(),
                "severity": finding.severity.as_str(),
                "remediation": finding.remediation,
            }
        }));
    }

    json!({
        "$schema": SARIF_SCHEMA_URI,
        "version": SARIF_VERSION,
        "runs": [
            {
                "tool": {
                    "driver": {
                        "name": SARIF_TOOL_NAME,
                        "version": env!("CARGO_PKG_VERSION"),
                        "informationUri": SARIF_TOOL_INFO_URI,
                        "rules": rules,
                    }
                },
                "invocations": [
                    {
                        "executionSuccessful": true,
                        "endTimeUtc": report.generated_at.to_rfc3339(),
                        "properties": {
                            "elapsedMs": report.elapsed_ms,
                            "checksRun": report.checks_run,
                        }
                    }
                ],
                "results": results,
                "properties": {
                    "zenkoScore": report.score,
                    "zenkoGrade": report.grade,
                    "workspaceDir": report.workspace_dir,
                    "checksRun": report.checks_run,
                    "passedChecksCount": report.passed_checks.len(),
                    "severityCounts": {
                        "critical": report.critical_count,
                        "high": report.high_count,
                        "medium": report.medium_count,
                        "low": report.low_count,
                        "info": report.info_count,
                    },
                    "categories": report.categories,
                }
            }
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use zenko_core::{AuditCategory, AuditCategoryScore, AuditOutputFormat};

    fn sample_report(findings: Vec<AuditFinding>) -> HarnessAuditReport {
        HarnessAuditReport {
            generated_at: Utc::now(),
            workspace_dir: "/tmp/demo-repo".to_string(),
            config_path: "/tmp/demo-repo/zenko.toml".to_string(),
            elapsed_ms: 14,
            score: if findings.is_empty() { 100 } else { 72 },
            grade: if findings.is_empty() { "A" } else { "C" }.to_string(),
            checks_run: 24,
            critical_count: findings
                .iter()
                .filter(|f| f.severity == AuditSeverity::Critical)
                .count(),
            high_count: findings
                .iter()
                .filter(|f| f.severity == AuditSeverity::High)
                .count(),
            medium_count: findings
                .iter()
                .filter(|f| f.severity == AuditSeverity::Medium)
                .count(),
            low_count: findings
                .iter()
                .filter(|f| f.severity == AuditSeverity::Low)
                .count(),
            info_count: findings
                .iter()
                .filter(|f| f.severity == AuditSeverity::Info)
                .count(),
            categories: vec![AuditCategoryScore {
                category: AuditCategory::Skills,
                label: AuditCategory::Skills.label().to_string(),
                score: 80,
                checks_run: 6,
                findings_count: findings.len(),
                highest_severity: findings.first().map(|f| f.severity),
            }],
            findings,
            passed_checks: vec!["Vault permissions verified".to_string()],
        }
    }

    #[test]
    fn sarif_empty_report_is_valid_v210_envelope() {
        let sarif = render_harness_audit_sarif(&sample_report(Vec::new()));
        assert_eq!(sarif["$schema"], SARIF_SCHEMA_URI);
        assert_eq!(sarif["version"], SARIF_VERSION);
        let run = &sarif["runs"][0];
        assert_eq!(run["tool"]["driver"]["name"], SARIF_TOOL_NAME);
        assert_eq!(run["tool"]["driver"]["rules"].as_array().map(Vec::len), Some(0));
        assert_eq!(run["results"].as_array().map(Vec::len), Some(0));
        assert_eq!(run["invocations"][0]["executionSuccessful"], true);
        assert_eq!(run["properties"]["zenkoGrade"], "A");
    }

    #[test]
    fn sarif_deduplicates_rules_maps_levels_and_normalizes_uris() {
        let findings = vec![
            AuditFinding {
                id: "SKSEC-002".to_string(),
                category: AuditCategory::Skills,
                severity: AuditSeverity::Critical,
                title: "Credential taint exfiltration".to_string(),
                detail: "Reads .env and posts to external webhook".to_string(),
                location: "/tmp/demo-repo/.zenko/skills/bad/SKILL.md".to_string(),
                remediation: "Quarantine or remove exfiltration command.".to_string(),
            },
            AuditFinding {
                id: "SKSEC-002".to_string(),
                category: AuditCategory::Skills,
                severity: AuditSeverity::High,
                title: "Credential taint exfiltration in script".to_string(),
                detail: "Subfile reads id_rsa and runs curl".to_string(),
                location: "/tmp/demo-repo/.zenko/skills/bad/scripts/run me.sh".to_string(),
                remediation: "Delete scripts/run me.sh.".to_string(),
            },
            AuditFinding {
                id: "MCP-011".to_string(),
                category: AuditCategory::Mcp,
                severity: AuditSeverity::Medium,
                title: "MCP tool schema rug-pull".to_string(),
                detail: "SHA-256 fingerprint drifted".to_string(),
                location: "mcp://docs/fetch_page".to_string(),
                remediation: "Inspect server diff before approving.".to_string(),
            },
            AuditFinding {
                id: "WS-003".to_string(),
                category: AuditCategory::Workspace,
                severity: AuditSeverity::Low,
                title: "Unignored session directory".to_string(),
                detail: ".zenko/sessions/ missing from .gitignore".to_string(),
                location: "".to_string(),
                remediation: "Add .zenko/sessions/ to .gitignore".to_string(),
            },
        ];

        let sarif = render_harness_audit_sarif(&sample_report(findings));
        let run = &sarif["runs"][0];
        let rules = run["tool"]["driver"]["rules"].as_array().expect("rules array");
        let results = run["results"].as_array().expect("results array");

        // SKSEC-002 deduplicated into a single rule descriptor, 4 results total
        assert_eq!(rules.len(), 3);
        assert_eq!(results.len(), 4);
        assert_eq!(results[0]["ruleIndex"], 0);
        assert_eq!(results[1]["ruleIndex"], 0);
        assert_eq!(results[2]["ruleIndex"], 1);
        assert_eq!(results[3]["ruleIndex"], 2);

        // Severity -> SARIF level + security-severity mapping
        assert_eq!(results[0]["level"], "error");
        assert_eq!(rules[0]["properties"]["security-severity"], "9.5");
        assert_eq!(results[2]["level"], "warning");
        assert_eq!(rules[1]["properties"]["security-severity"], "5.3");
        assert_eq!(results[3]["level"], "note");

        // Workspace-relative, space-encoded, virtual URI, and fallback URI handling
        assert_eq!(
            results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            ".zenko/skills/bad/SKILL.md"
        );
        assert_eq!(
            results[1]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            ".zenko/skills/bad/scripts/run%20me.sh"
        );
        assert_eq!(
            results[2]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "mcp://docs/fetch_page"
        );
        assert_eq!(
            results[3]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            SARIF_FALLBACK_ARTIFACT_URI
        );

        // Partial fingerprint is non-empty 32-char hex
        let fp = results[0]["partialFingerprints"][SARIF_FINGERPRINT_KEY]
            .as_str()
            .unwrap_or("");
        assert_eq!(fp.len(), 32);
        assert!(fp.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn audit_output_format_parser_handles_variants() {
        assert_eq!(AuditOutputFormat::parse_loose("text"), Some(AuditOutputFormat::Text));
        assert_eq!(AuditOutputFormat::parse_loose("JSON"), Some(AuditOutputFormat::Json));
        assert_eq!(AuditOutputFormat::parse_loose("sarif"), Some(AuditOutputFormat::Sarif));
        assert_eq!(AuditOutputFormat::parse_loose("sarif-2.1.0"), Some(AuditOutputFormat::Sarif));
        assert_eq!(AuditOutputFormat::parse_loose("xml"), None);
    }
}
