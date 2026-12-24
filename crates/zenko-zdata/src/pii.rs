//! Zero-Regex Deterministic Byte-State-Machine PII Scanner & Redactor
//! (Emails, Luhn-validated Credit Cards, SSNs, Phone Numbers, IPv4, and API Keys/Secrets).

use crate::constants::SECRET_TOKEN_PREFIXES;
use crate::frame::{DataFrame, DataType, Scalar};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PiiKind {
    Email,
    CreditCard,
    Ssn,
    Phone,
    Ipv4,
    ApiKey,
}

impl PiiKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Email => "email",
            Self::CreditCard => "credit_card",
            Self::Ssn => "ssn",
            Self::Phone => "phone",
            Self::Ipv4 => "ipv4",
            Self::ApiKey => "api_key",
        }
    }

    pub const fn placeholder(self) -> &'static str {
        match self {
            Self::Email => "[REDACTED_EMAIL]",
            Self::CreditCard => "[REDACTED_CARD]",
            Self::Ssn => "[REDACTED_SSN]",
            Self::Phone => "[REDACTED_PHONE]",
            Self::Ipv4 => "[REDACTED_IP]",
            Self::ApiKey => "[REDACTED_SECRET]",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactMode {
    #[default]
    Mask,
    Hash,
    Redact,
    DropColumn,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnPiiFinding {
    pub column: String,
    pub kinds: Vec<String>,
    pub affected_rows: usize,
    pub sample_masked: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PiiScanReport {
    pub dataset: String,
    pub total_rows: usize,
    pub total_findings: usize,
    pub affected_columns: Vec<ColumnPiiFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PiiRedactReceipt {
    pub mode: RedactMode,
    pub cells_redacted: usize,
    pub columns_dropped: Vec<String>,
    pub affected_columns: Vec<String>,
}

/// Scans every text column in `df` for deterministic PII patterns (zero regex).
pub fn scan_dataframe_pii(df: &DataFrame) -> PiiScanReport {
    let mut findings = Vec::new();
    let mut total_findings = 0usize;

    for col in &df.columns {
        if col.dtype.is_numeric() || col.dtype == DataType::Bool || col.dtype == DataType::Null {
            continue;
        }
        let col_lower = col.name.to_ascii_lowercase();
        let phone_col_hint = col_lower.contains("phone")
            || col_lower.contains("mobile")
            || col_lower.contains("tel")
            || col_lower.contains("contact");

        let mut kind_counts: BTreeMap<PiiKind, usize> = BTreeMap::new();
        let mut affected_rows = 0usize;
        let mut samples = Vec::new();

        for val in &col.values {
            if let Scalar::Text(s) = val
                && let Some(kind) = classify_pii_cell(s, phone_col_hint)
            {
                *kind_counts.entry(kind).or_insert(0) += 1;
                affected_rows += 1;
                total_findings += 1;
                if samples.len() < 3 {
                    samples.push(mask_pii_value(s, kind));
                }
            }
        }

        if affected_rows > 0 {
            findings.push(ColumnPiiFinding {
                column: col.name.clone(),
                kinds: kind_counts
                    .keys()
                    .map(|k| k.as_str().to_string())
                    .collect(),
                affected_rows,
                sample_masked: samples,
            });
        }
    }

    PiiScanReport {
        dataset: df.name.clone(),
        total_rows: df.nrows,
        total_findings,
        affected_columns: findings,
    }
}

/// Redacts detected PII (optionally restricted to `target_columns` and `target_kinds`) in place.
pub fn redact_dataframe_pii(
    df: &mut DataFrame,
    mode: RedactMode,
    target_columns: Option<&[String]>,
    target_kinds: Option<&[PiiKind]>,
) -> PiiRedactReceipt {
    let mut cells_redacted = 0usize;
    let mut columns_dropped = Vec::new();
    let mut affected_columns = Vec::new();
    let mut drop_indices = Vec::new();

    for (idx, col) in df.columns.iter_mut().enumerate() {
        if let Some(targets) = target_columns
            && !targets.is_empty()
            && !targets.iter().any(|t| t.eq_ignore_ascii_case(&col.name))
        {
            continue;
        }
        if col.dtype.is_numeric() || col.dtype == DataType::Bool || col.dtype == DataType::Null {
            continue;
        }
        let col_lower = col.name.to_ascii_lowercase();
        let phone_col_hint = col_lower.contains("phone")
            || col_lower.contains("mobile")
            || col_lower.contains("tel")
            || col_lower.contains("contact");

        let mut col_hit = false;
        for val in &mut col.values {
            if let Scalar::Text(s) = val
                && let Some(kind) = classify_pii_cell(s, phone_col_hint)
            {
                if let Some(allowed_kinds) = target_kinds
                    && !allowed_kinds.is_empty()
                    && !allowed_kinds.contains(&kind)
                {
                    continue;
                }
                col_hit = true;
                match mode {
                    RedactMode::Mask => {
                        *s = mask_pii_value(s, kind);
                        cells_redacted += 1;
                    }
                    RedactMode::Hash => {
                        *s = hash_pii_value(s, kind);
                        cells_redacted += 1;
                    }
                    RedactMode::Redact => {
                        *s = kind.placeholder().to_string();
                        cells_redacted += 1;
                    }
                    RedactMode::DropColumn => {
                        cells_redacted += 1;
                    }
                }
            }
        }

        if col_hit {
            affected_columns.push(col.name.clone());
            if mode == RedactMode::DropColumn {
                columns_dropped.push(col.name.clone());
                drop_indices.push(idx);
            }
        }
    }

    if mode == RedactMode::DropColumn && !drop_indices.is_empty() {
        for idx in drop_indices.into_iter().rev() {
            df.columns.remove(idx);
        }
    }

    PiiRedactReceipt {
        mode,
        cells_redacted,
        columns_dropped,
        affected_columns,
    }
}

/// Deterministic zero-regex PII classifier for a single cell value.
pub fn classify_pii_cell(raw: &str, phone_col_hint: bool) -> Option<PiiKind> {
    let s = raw.trim();
    if s.len() < 7 {
        return None;
    }
    if looks_like_api_key(s) {
        return Some(PiiKind::ApiKey);
    }
    if looks_like_email(s) {
        return Some(PiiKind::Email);
    }
    if looks_like_credit_card(s) {
        return Some(PiiKind::CreditCard);
    }
    if looks_like_ssn(s) {
        return Some(PiiKind::Ssn);
    }
    if looks_like_ipv4(s) {
        return Some(PiiKind::Ipv4);
    }
    if looks_like_phone(s, phone_col_hint) {
        return Some(PiiKind::Phone);
    }
    None
}

fn looks_like_email(s: &str) -> bool {
    if s.contains(' ') || s.len() > 254 {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.len() < 3 || domain.contains('@') {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty()
        && tld.len() >= 2
        && tld.len() <= 12
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
        && local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-'))
        && domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

/// Checks 13..=19 digit card numbers with standard Luhn mod-10 checksum verification.
fn looks_like_credit_card(s: &str) -> bool {
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'-' || b == b' ')
    {
        return false;
    }
    let digits: Vec<u8> = s
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    if !(13..=19).contains(&digits.len()) {
        return false;
    }
    // Reject trivial all-identical digit strings like "0000000000000000"
    if digits.iter().all(|&d| d == digits[0]) {
        return false;
    }
    luhn_valid(&digits)
}

pub fn luhn_valid(digits: &[u8]) -> bool {
    if digits.is_empty() {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for &raw in digits.iter().rev() {
        let d = if raw.is_ascii_digit() {
            raw - b'0'
        } else if raw <= 9 {
            raw
        } else {
            return false;
        };
        let mut v = u32::from(d);
        if double {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
        double = !double;
    }
    sum % 10 == 0
}

/// Checks `XXX-XX-XXXX` formatted US SSN (avoiding invalid area numbers `000`/`666`/`9xx`).
fn looks_like_ssn(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 11 || b[3] != b'-' || b[6] != b'-' {
        return false;
    }
    if !b[0..3].iter().all(u8::is_ascii_digit)
        || !b[4..6].iter().all(u8::is_ascii_digit)
        || !b[7..11].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let area = &s[0..3];
    area != "000" && area != "666" && !area.starts_with('9')
}

fn looks_like_ipv4(s: &str) -> bool {
    let mut parts = s.split('.');
    let mut count = 0usize;
    for part in &mut parts {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if part.parse::<u8>().is_err() {
            return false;
        }
        count += 1;
    }
    count == 4
}

fn looks_like_phone(s: &str, col_hint: bool) -> bool {
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b' ' | b'(' | b')' | b'.'))
    {
        return false;
    }
    let digit_count = s.bytes().filter(u8::is_ascii_digit).count();
    if !(10..=15).contains(&digit_count) {
        return false;
    }
    // Without a phone column hint, require explicit phone punctuation (`+`, `(`, `-`, or spaces)
    // so arbitrary 10-digit order IDs or timestamps aren't false-positived.
    col_hint || s.starts_with('+') || s.contains('(') || s.matches('-').count() >= 2
}

fn looks_like_api_key(s: &str) -> bool {
    if s.contains(' ') || s.len() < 16 {
        return false;
    }
    SECRET_TOKEN_PREFIXES
        .iter()
        .any(|&prefix| s.starts_with(prefix) && s.len() >= prefix.len() + 12)
}

pub fn mask_pii_value(raw: &str, kind: PiiKind) -> String {
    let s = raw.trim();
    match kind {
        PiiKind::Email => {
            if let Some((local, domain)) = s.split_once('@') {
                let first = local.chars().next().unwrap_or('*');
                format!("{first}***@{domain}")
            } else {
                kind.placeholder().to_string()
            }
        }
        PiiKind::CreditCard | PiiKind::Phone | PiiKind::Ssn => {
            let digits: String = s.chars().filter(char::is_ascii_digit).collect();
            let last4 = digits
                .get(digits.len().saturating_sub(4)..)
                .unwrap_or("****");
            match kind {
                PiiKind::CreditCard => format!("****-****-****-{last4}"),
                PiiKind::Ssn => format!("***-**-{last4}"),
                _ => format!("***-***-{last4}"),
            }
        }
        PiiKind::Ipv4 => {
            let first = s.split('.').next().unwrap_or("*");
            format!("{first}.*.*.*")
        }
        PiiKind::ApiKey => {
            let head: String = s.chars().take(6).collect();
            format!("{head}***[REDACTED]")
        }
    }
}

fn hash_pii_value(raw: &str, kind: PiiKind) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_str().as_bytes());
    hasher.update(b":");
    hasher.update(raw.trim().as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("{}_{}", kind.as_str(), &digest[..12])
}
