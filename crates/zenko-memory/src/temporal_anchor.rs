//! Deterministic Write-Time Relative-Date Temporal Anchoring (pure Rust, zero regex, zero LLM).
//!
//! Uses Howard Hinnant's constant-time Gregorian calendar algorithm to resolve relative date
//! expressions (`"yesterday"`, `"day before yesterday"`, `"tomorrow"`, `"last Friday"`,
//! `"last weekend"`, `"3 weeks ago"`, `"last month"`, `"last year"`) against an embedded date
//! or the write timestamp, appending `[resolved_date: YYYY-MM-DD]` so FTS5 and semantic search
//! recall relative-date notes accurately when queried by exact date later.

use chrono::{DateTime, Datelike, Utc};
use std::collections::BTreeSet;
use zenko_core::TEMPORAL_ANCHOR_TAG_PREFIX;

/// Validated civil Gregorian calendar date (`year`, `month` 1..=12, `day` 1..=31).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl CalendarDate {
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        let max_d = days_in_month(year, month);
        if day < 1 || day > max_d {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub fn from_utc(dt: DateTime<Utc>) -> Self {
        Self {
            year: dt.year(),
            month: dt.month() as u8,
            day: dt.day() as u8,
        }
    }

    /// Converts Gregorian date to civil days since `1970-01-01` (Howard Hinnant algorithm).
    pub const fn to_epoch_days(self) -> i64 {
        let y = self.year as i64 - if self.month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = (y - era * 400) as u64;
        let m = self.month as u64;
        let d = self.day as u64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe.cast_signed() - 719_468
    }

    /// Converts epoch days since `1970-01-01` back to a Gregorian calendar date.
    pub const fn from_epoch_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe.cast_signed() + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
        Self {
            year,
            month: m as u8,
            day: d as u8,
        }
    }

    pub const fn add_days(self, delta_days: i64) -> Self {
        Self::from_epoch_days(self.to_epoch_days() + delta_days)
    }

    pub fn add_months(self, delta_months: i32) -> Self {
        let total = (self.year * 12 + i32::from(self.month) - 1) + delta_months;
        let year = total.div_euclid(12);
        let month = (total.rem_euclid(12) + 1) as u8;
        let day = self.day.min(days_in_month(year, month));
        Self { year, month, day }
    }

    /// Day of week: `0 = Sunday, 1 = Monday, ..., 6 = Saturday`.
    pub const fn weekday(self) -> u8 {
        (self.to_epoch_days() + 4).rem_euclid(7) as u8
    }

    pub fn to_iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn to_human(self) -> String {
        format!("{} {} {}", self.day, month_name(self.month), self.year)
    }
}

/// Extracts an explicit calendar date from text (`YYYY-MM-DD`, `YYYY/MM/DD`, `8 May 2023`, `May 8, 2023`).
pub fn extract_embedded_date(text: &str) -> Option<CalendarDate> {
    if let Some(start) = text.find('[')
        && let Some(rel_end) = text[start + 1..].find(']')
        && let Some(d) = parse_date_from_fragment(&text[start + 1..start + 1 + rel_end])
    {
        return Some(d);
    }
    parse_date_from_fragment(text)
}

/// Resolves relative temporal expressions in `text` against `anchor` into ISO-8601 date labels.
pub fn resolve_relative_dates(text: &str, anchor: CalendarDate) -> Vec<String> {
    const WEEKDAYS: [(&str, u8); 7] = [
        ("sunday", 0),
        ("monday", 1),
        ("tuesday", 2),
        ("wednesday", 3),
        ("thursday", 4),
        ("friday", 5),
        ("saturday", 6),
    ];

    let lower = text.to_ascii_lowercase();
    let mut resolved_dates: BTreeSet<CalendarDate> = BTreeSet::new();
    let mut extra_labels: BTreeSet<String> = BTreeSet::new();

    if contains_phrase(&lower, "the day before yesterday")
        || contains_phrase(&lower, "day before yesterday")
    {
        resolved_dates.insert(anchor.add_days(-2));
    } else if contains_phrase(&lower, "yesterday") {
        resolved_dates.insert(anchor.add_days(-1));
    }
    if contains_phrase(&lower, "tomorrow") {
        resolved_dates.insert(anchor.add_days(1));
    }
    if contains_phrase(&lower, "last week") {
        resolved_dates.insert(anchor.add_days(-7));
    }
    if contains_phrase(&lower, "next week") {
        resolved_dates.insert(anchor.add_days(7));
    }
    if contains_phrase(&lower, "last weekend") {
        let wd = i64::from(anchor.weekday());
        let days_back_sun = if wd == 0 { 7 } else { wd };
        resolved_dates.insert(anchor.add_days(-days_back_sun));
        resolved_dates.insert(anchor.add_days(-days_back_sun - 1));
    }
    if contains_phrase(&lower, "last month") {
        let prev_m = anchor.add_months(-1);
        extra_labels.insert(format!("{:04}-{:02}", prev_m.year, prev_m.month));
    }
    if contains_phrase(&lower, "next month") {
        let next_m = anchor.add_months(1);
        extra_labels.insert(format!("{:04}-{:02}", next_m.year, next_m.month));
    }
    if contains_phrase(&lower, "last year") {
        extra_labels.insert(format!("{}", anchor.year - 1));
    }

    for &(wname, target_wd) in &WEEKDAYS {
        let pat1 = format!("last {wname}");
        let pat2 = format!("past {wname}");
        let pat3 = format!("last {}", &wname[..3]);
        if contains_phrase(&lower, &pat1)
            || contains_phrase(&lower, &pat2)
            || contains_phrase(&lower, &pat3)
        {
            let cur_wd = i64::from(anchor.weekday());
            let mut back = (cur_wd - i64::from(target_wd)).rem_euclid(7);
            if back == 0 {
                back = 7;
            }
            resolved_dates.insert(anchor.add_days(-back));
        }
    }

    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for i in 2..words.len() {
        if words[i] == "ago"
            && let Some(n) = parse_small_number(words[i - 2])
        {
            match words[i - 1] {
                "day" | "days" => {
                    resolved_dates.insert(anchor.add_days(-i64::from(n)));
                }
                "week" | "weeks" => {
                    resolved_dates.insert(anchor.add_days(-i64::from(n) * 7));
                }
                "month" | "months" => {
                    let m = anchor.add_months(-n);
                    extra_labels.insert(format!("{:04}-{:02}", m.year, m.month));
                }
                "year" | "years" => {
                    extra_labels.insert(format!("{}", anchor.year - n));
                }
                _ => {}
            }
        }
    }

    let mut out = Vec::with_capacity(resolved_dates.len() + extra_labels.len());
    for d in resolved_dates {
        out.push(d.to_iso());
    }
    for lbl in extra_labels {
        out.push(lbl);
    }
    out
}

/// Idempotently appends ` [resolved_date: ...]` to `text` when relative temporal expressions are
/// detected. Uses any explicit date embedded in `text`, falling back to `fallback_anchor`.
pub fn append_temporal_anchor_if_needed(text: &str, fallback_anchor: CalendarDate) -> String {
    if text.contains(TEMPORAL_ANCHOR_TAG_PREFIX) {
        return text.to_string();
    }
    let anchor = extract_embedded_date(text).unwrap_or(fallback_anchor);
    let resolved = resolve_relative_dates(text, anchor);
    if resolved.is_empty() {
        return text.to_string();
    }
    format!(
        "{} {TEMPORAL_ANCHOR_TAG_PREFIX} {}]",
        text.trim_end(),
        resolved.join(", ")
    )
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => 30,
    }
}

fn month_name(month: u8) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "January",
    }
}

fn parse_month_word(w: &str) -> Option<u8> {
    match w {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

fn parse_small_number(w: &str) -> Option<i32> {
    if let Ok(n) = w.parse::<i32>()
        && (1..=365).contains(&n)
    {
        return Some(n);
    }
    match w {
        "a" | "an" | "one" => Some(1),
        "two" | "couple" => Some(2),
        "three" | "few" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        "twelve" => Some(12),
        "fourteen" => Some(14),
        _ => None,
    }
}

fn contains_phrase(haystack_lower: &str, phrase: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let p_len = phrase.len();
    let mut offset = 0usize;
    while let Some(pos) = haystack_lower[offset..].find(phrase) {
        let start = offset + pos;
        let end = start + p_len;
        let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

fn parse_date_from_fragment(fragment: &str) -> Option<CalendarDate> {
    // 1. Scan for `YYYY-MM-DD` or `YYYY/MM/DD`
    for tok in fragment.split(|c: char| !c.is_ascii_digit() && c != '-' && c != '/') {
        if tok.len() == 10 {
            let sep = tok.as_bytes()[4];
            if (sep == b'-' || sep == b'/')
                && tok.as_bytes()[7] == sep
                && let (Ok(y), Ok(m), Ok(d)) = (
                    tok[0..4].parse::<i32>(),
                    tok[5..7].parse::<u8>(),
                    tok[8..10].parse::<u8>(),
                )
                && let Some(date) = CalendarDate::new(y, m, d)
            {
                return Some(date);
            }
        }
    }

    // 2. Scan for `8 May 2023` or `May 8, 2023`
    let lower = fragment.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for i in 0..words.len() {
        if let Some(month) = parse_month_word(words[i]) {
            if i >= 1
                && i + 1 < words.len()
                && let (Ok(d), Ok(y)) = (words[i - 1].parse::<u8>(), words[i + 1].parse::<i32>())
                && let Some(date) = CalendarDate::new(y, month, d)
            {
                return Some(date);
            }
            if i + 2 < words.len()
                && let (Ok(d), Ok(y)) = (words[i + 1].parse::<u8>(), words[i + 2].parse::<i32>())
                && let Some(date) = CalendarDate::new(y, month, d)
            {
                return Some(date);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_date_handles_leap_years_and_relative_expressions() {
        let anchor = CalendarDate::new(2024, 3, 1).expect("2024-03-01");
        assert_eq!(anchor.add_days(-1).to_iso(), "2024-02-29");
        assert_eq!(anchor.add_days(-2).to_iso(), "2024-02-28");
        assert_eq!(anchor.weekday(), 5); // Friday

        let resolved = resolve_relative_dates(
            "Yesterday we migrated SQLite, and last Monday we bumped Cargo.toml (two weeks ago too).",
            anchor,
        );
        assert!(resolved.contains(&"2024-02-29".to_string()));
        assert!(resolved.contains(&"2024-02-26".to_string()));
        assert!(resolved.contains(&"2024-02-16".to_string()));

        // Idempotent suffixing
        let anchored = append_temporal_anchor_if_needed("Shipped release yesterday.", anchor);
        assert!(anchored.contains("[resolved_date: 2024-02-29]"));
        assert_eq!(append_temporal_anchor_if_needed(&anchored, anchor), anchored);
    }
}
