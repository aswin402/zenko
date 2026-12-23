//! Pure-Rust Excel number format (`numFmt`) renderer & O(1) Excel 1900 serial calendar math
//! (inspired by `gridcraft`, zero regex, zero `.unwrap()`, zero external crates).
//!
//! Renders ECMA-376 built-in `numFmtId` codes (0..=49) and custom `xl/styles.xml` `<numFmts>`
//! such as `$#,##0.00`, `0.0%`, `#,##0`, `(#,##0.00)`, `yyyy-mm-dd`, `mm/dd/yyyy`, and `d-mmm-yy`.

use crate::ooxml::{XmlEvent, decode_xml_entities, scan_xml_events};
use crate::sheets::model::{CellValue, format_number_clean};
use crate::word::inspect::{extract_xml_attr, local_name};
use std::collections::HashMap;

/// Built-in ECMA-376 Section 18.8.30 standard Excel `numFmtId` format codes.
const BUILTIN_NUMFMTS: &[(u32, &str)] = &[
    (0, "General"),
    (1, "0"),
    (2, "0.00"),
    (3, "#,##0"),
    (4, "#,##0.00"),
    (5, "$#,##0;($#,##0)"),
    (6, "$#,##0;($#,##0)"),
    (7, "$#,##0.00;($#,##0.00)"),
    (8, "$#,##0.00;($#,##0.00)"),
    (9, "0%"),
    (10, "0.00%"),
    (11, "0.00E+00"),
    (14, "yyyy-mm-dd"),
    (15, "d-mmm-yy"),
    (16, "d-mmm"),
    (17, "mmm-yy"),
    (18, "h:mm AM/PM"),
    (19, "h:mm:ss AM/PM"),
    (20, "h:mm"),
    (21, "h:mm:ss"),
    (22, "yyyy-mm-dd hh:mm"),
    (37, "#,##0;(#,##0)"),
    (38, "#,##0;(#,##0)"),
    (39, "#,##0.00;(#,##0.00)"),
    (40, "#,##0.00;(#,##0.00)"),
    (44, "$#,##0.00;($#,##0.00)"),
    (45, "mm:ss"),
    (46, "[h]:mm:ss"),
    (47, "mm:ss.0"),
];

const MONTH_ABBR: &[&str] = &[
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const MONTH_FULL: &[&str] = &[
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Lookup a built-in ECMA-376 `numFmtId`.
pub fn builtin_numfmt_code(id: u32) -> &'static str {
    BUILTIN_NUMFMTS
        .iter()
        .find(|(k, _)| *k == id)
        .map_or("General", |(_, code)| *code)
}

/// Parses `xl/styles.xml` and returns a `Vec<String>` indexed by cell `s="..."` (`cellXfs` index),
/// mapping each style index directly to its resolved Excel format code string.
pub fn parse_styles_numfmts(styles_xml: &str) -> Vec<String> {
    let mut custom_fmts: HashMap<u32, String> = HashMap::new();
    let mut xf_formats: Vec<String> = Vec::new();
    let mut in_cell_xfs = false;

    for ev in scan_xml_events(styles_xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                "numFmt" => {
                    if let (Some(id_s), Some(code)) = (
                        extract_xml_attr(attrs_raw, "numFmtId"),
                        extract_xml_attr(attrs_raw, "formatCode"),
                    ) && let Ok(id) = id_s.parse::<u32>()
                    {
                        custom_fmts.insert(id, decode_xml_entities(&code));
                    }
                }
                "cellXfs" => in_cell_xfs = true,
                "xf" if in_cell_xfs => {
                    let id = extract_xml_attr(attrs_raw, "numFmtId")
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    let code = custom_fmts
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| builtin_numfmt_code(id).to_string());
                    xf_formats.push(code);
                }
                _ => {}
            },
            XmlEvent::EmptyTag { name, attrs_raw } => match local_name(name) {
                "numFmt" => {
                    if let (Some(id_s), Some(code)) = (
                        extract_xml_attr(attrs_raw, "numFmtId"),
                        extract_xml_attr(attrs_raw, "formatCode"),
                    ) && let Ok(id) = id_s.parse::<u32>()
                    {
                        custom_fmts.insert(id, decode_xml_entities(&code));
                    }
                }
                "xf" if in_cell_xfs => {
                    let id = extract_xml_attr(attrs_raw, "numFmtId")
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    let code = custom_fmts
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| builtin_numfmt_code(id).to_string());
                    xf_formats.push(code);
                }
                _ => {}
            },
            XmlEvent::EndTag { name } if local_name(name) == "cellXfs" => {
                in_cell_xfs = false;
            }
            _ => {}
        }
    }
    xf_formats
}

/// Formats a `CellValue` using an optional Excel format code (falls back cleanly to `display_string`).
pub fn format_cell_value_with_numfmt(val: &CellValue, format_code: Option<&str>) -> String {
    match (val, format_code) {
        (CellValue::Number(n), Some(code))
            if !code.is_empty() && !code.eq_ignore_ascii_case("General") =>
        {
            format_excel_number(*n, code)
        }
        _ => val.display_string(),
    }
}

/// Formats a finite `f64` according to an Excel `formatCode` string (e.g. `$#,##0.00`, `0.0%`,
/// `#,##0;(#,##0)`, `yyyy-mm-dd`, `mm/dd/yyyy`, `d-mmm-yy`).
pub fn format_excel_number(val: f64, format_code: &str) -> String {
    if !val.is_finite() {
        return "#NUM!".to_string();
    }
    let trimmed = format_code.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("General") || trimmed == "@" {
        return format_number_clean(val);
    }

    let sections = split_format_sections(trimmed);
    let (section, force_abs) = match sections.len() {
        0 => return format_number_clean(val),
        1 => (sections[0].as_str(), false),
        2 => match val < 0.0 {
            true => (sections[1].as_str(), true),
            false => (sections[0].as_str(), false),
        },
        _ => {
            if val < 0.0 {
                (sections[1].as_str(), true)
            } else if val == 0.0 {
                (sections[2].as_str(), true)
            } else {
                (sections[0].as_str(), false)
            }
        }
    };

    let cleaned = strip_bracket_directives(section);
    if cleaned.trim().eq_ignore_ascii_case("General") || cleaned.trim().is_empty() {
        return format_number_clean(val);
    }

    if is_date_time_format(&cleaned) {
        return format_excel_datetime(val, &cleaned);
    }

    format_excel_numeric(val, &cleaned, force_abs)
}

fn split_format_sections(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in code.chars() {
        if escaped {
            cur.push('\\');
            cur.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !in_quotes => escaped = true,
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            ';' if !in_quotes => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    out.push(cur);
    out
}

/// Strips `[Red]`, `[$-409]`, `[>=1000]` bracketed metadata while extracting currency symbols inside `[$€-407]`.
fn strip_bracket_directives(section: &str) -> String {
    let mut out = String::with_capacity(section.len());
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0usize;
    let mut in_quotes = false;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' {
            in_quotes = !in_quotes;
            out.push(ch);
            i += 1;
            continue;
        }
        if !in_quotes && ch == '[' {
            let start = i + 1;
            let mut end = start;
            while end < chars.len() && chars[end] != ']' {
                end += 1;
            }
            let inner: String = chars[start..end].iter().collect();
            if let Some(rest) = inner.strip_prefix('$') {
                let sym = rest.split('-').next().unwrap_or("");
                if !sym.is_empty() {
                    out.push('"');
                    out.push_str(sym);
                    out.push('"');
                }
            } else if inner.eq_ignore_ascii_case("h")
                || inner.eq_ignore_ascii_case("m")
                || inner.eq_ignore_ascii_case("s")
            {
                out.push_str(&inner);
            }
            i = (end + 1).min(chars.len());
            continue;
        }
        // Skip Excel `_x` padding width hints and `*x` fill repeats
        if !in_quotes && (ch == '_' || ch == '*') {
            i = (i + 2).min(chars.len());
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn is_date_time_format(cleaned: &str) -> bool {
    // Strip quoted literals and backslash-escaped chars, then inspect remaining unquoted tokens.
    // Formats containing numeric placeholders (`#` or `0`) like `#,##0 USD`, `#,##0 CAD`, `0.00 ms`
    // are numeric formats — NOT date/time — unless they contain explicit multi-char date/time tokens.
    let mut unquoted = String::with_capacity(cleaned.len());
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in cleaned.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            _ if !in_quotes => unquoted.push(ch.to_ascii_lowercase()),
            _ => {}
        }
    }
    let has_numeric_skeleton = unquoted.contains('#') || unquoted.contains('0');
    if has_numeric_skeleton {
        const EXPLICIT_DT_TOKENS: &[&str] = &["yyyy", "yy", "dd", "hh", ":mm", "mm:", ":ss", "ss."];
        return EXPLICIT_DT_TOKENS.iter().any(|tok| unquoted.contains(tok));
    }
    unquoted
        .chars()
        .any(|c| matches!(c, 'y' | 'd' | 'h' | 's' | 'm'))
}

fn format_excel_numeric(val: f64, cleaned: &str, force_abs: bool) -> String {
    // Parse prefix literals, numeric skeleton (`#`, `0`, `,`, `.`, `%`), and suffix literals
    let chars: Vec<char> = cleaned.chars().collect();
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut skeleton = String::new();
    let mut seen_digit_token = false;
    let mut in_quotes = false;
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                in_quotes = false;
            } else if !seen_digit_token {
                prefix.push(ch);
            } else {
                suffix.push(ch);
            }
            i += 1;
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            '\\' => {
                if i + 1 < chars.len() {
                    let lit = chars[i + 1];
                    match seen_digit_token {
                        false => prefix.push(lit),
                        true => suffix.push(lit),
                    }
                    i += 2;
                    continue;
                }
            }
            '0' | '#' | '?' | ',' | '.' => {
                seen_digit_token = true;
                skeleton.push(ch);
            }
            '%' => {
                skeleton.push('%');
                suffix.push('%');
            }
            'E' | 'e' if seen_digit_token && i + 1 < chars.len() && matches!(chars[i + 1], '+' | '-') => {
                return format!("{val:.2E}");
            }
            other => match seen_digit_token {
                false => prefix.push(other),
                true => suffix.push(other),
            },
        }
        i += 1;
    }

    if !seen_digit_token {
        return prefix;
    }

    let is_percent = skeleton.contains('%');
    let raw_scaled = match is_percent {
        true => val * 100.0,
        false => val,
    };
    let is_negative = raw_scaled < 0.0 && !force_abs;
    let abs_val = raw_scaled.abs();

    let skel_no_pct: String = skeleton.chars().filter(|&c| c != '%').collect();
    let (int_part_skel, frac_part_skel) = match skel_no_pct.split_once('.') {
        Some((a, b)) => (a, b),
        None => (skel_no_pct.as_str(), ""),
    };

    let use_thousands = int_part_skel.contains(',');
    // Trailing commas after the last digit in Excel divide by 1,000 per comma
    let trailing_commas = int_part_skel
        .chars()
        .rev()
        .take_while(|&c| c == ',')
        .count();
    let scaled_val = match trailing_commas {
        0 => abs_val,
        k => abs_val / 1000_f64.powi(k as i32),
    };

    let frac_digits = frac_part_skel
        .chars()
        .filter(|&c| matches!(c, '0' | '#' | '?'))
        .count();
    let min_frac_digits = frac_part_skel.chars().filter(|&c| c == '0').count();
    let min_int_digits = int_part_skel.chars().filter(|&c| c == '0').count().max(1);

    let formatted_raw = format!("{scaled_val:.frac_digits$}");
    let (mut int_str, frac_str_opt) = match formatted_raw.split_once('.') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (formatted_raw, None),
    };

    while int_str.len() < min_int_digits {
        int_str.insert(0, '0');
    }

    if use_thousands && int_str.len() > 3 {
        int_str = insert_thousands_commas(&int_str);
    }

    let frac_rendered = match frac_str_opt {
        Some(mut f) => {
            while f.len() > min_frac_digits && f.ends_with('0') {
                f.pop();
            }
            match f.is_empty() {
                true => String::new(),
                false => format!(".{f}"),
            }
        }
        None => String::new(),
    };

    let sign = match is_negative && !prefix.contains('-') && !prefix.contains('(') {
        true => "-",
        false => "",
    };
    format!("{sign}{prefix}{int_str}{frac_rendered}{suffix}")
}

fn insert_thousands_commas(digits: &str) -> String {
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(bytes.len() + bytes.len() / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (bytes.len() - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

// ── O(1) Excel 1900 Serial Date Arithmetic (Howard Hinnant Civil Calendar) ───

/// Converts `(year, month 1..=12, day 1..=31)` into an Excel 1900 serial day number
/// (1900-01-01 = 1; accounts for Excel's Lotus 1-2-3 1900-02-29 bug).
pub fn ymd_to_excel_serial(year: i32, month: u32, day: u32) -> i64 {
    let days_from_epoch = days_from_civil(year, month, day);
    let excel_epoch = days_from_civil(1899, 12, 31); // 1900-01-01 => 1
    let mut serial = days_from_epoch - excel_epoch;
    if serial >= 60 {
        serial += 1; // Excel phantom leap day 1900-02-29
    }
    serial
}

/// Converts an Excel 1900 serial day number into `(year, month 1..=12, day 1..=31)`.
pub fn excel_serial_to_ymd(serial: i64) -> (i32, u32, u32) {
    if serial == 60 {
        return (1900, 2, 29);
    }
    let adjusted = match serial > 60 {
        true => serial - 1,
        false => serial,
    };
    let excel_epoch = days_from_civil(1899, 12, 31);
    civil_from_days(excel_epoch + adjusted)
}

/// Returns day-of-week `1..=7` (`1 = Sunday`, `7 = Saturday`, matching Excel `WEEKDAY(d, 1)`).
pub fn excel_serial_weekday(serial: i64) -> u32 {
    let adjusted = match serial > 60 {
        true => serial - 1,
        false => serial,
    };
    let z = days_from_civil(1899, 12, 31) + adjusted;
    // 1970-01-01 (z = 0) was Thursday (weekday 5 in 1=Sun..7=Sat)
    let dow0 = (z + 4).rem_euclid(7) as u32;
    dow0 + 1
}

/// Days in a given calendar month (Gregorian leap-year rules).
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => match (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
            true => 29,
            false => 28,
        },
        _ => 30,
    }
}

/// Howard Hinnant's O(1) civil-to-days since 1970-01-01.
pub(crate) fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y_adj = i64::from(y) - i64::from(m <= 2);
    let era = match y_adj >= 0 {
        true => y_adj / 400,
        false => (y_adj - 399) / 400,
    };
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = match m > 2 {
        true => u64::from(m - 3),
        false => u64::from(m + 9),
    };
    let doy = (153 * m_adj + 2) / 5 + u64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Howard Hinnant's O(1) days-since-1970-01-01 to `(year, month, day)`.
pub(crate) fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = match z >= 0 {
        true => z / 146_097,
        false => (z - 146_096) / 146_097,
    };
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = match mp < 10 {
        true => mp + 3,
        false => mp - 9,
    };
    let year = (y + i64::from(m <= 2)) as i32;
    (year, m as u32, d as u32)
}

fn format_excel_datetime(serial: f64, cleaned: &str) -> String {
    let day_part = serial.floor() as i64;
    let (year, month, day) = excel_serial_to_ymd(day_part);
    let frac = (serial - serial.floor()).clamp(0.0, 0.999_999);
    let total_secs = (frac * 86_400.0).round() as u32;
    let hour24 = (total_secs / 3600) % 24;
    let minute = (total_secs / 60) % 60;
    let second = total_secs % 60;

    let has_ampm = cleaned.to_ascii_lowercase().contains("am/pm");
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    let ampm = match hour24 >= 12 {
        true => "PM",
        false => "AM",
    };

    let chars: Vec<char> = cleaned.chars().collect();
    let mut out = String::with_capacity(cleaned.len() + 8);
    let mut i = 0usize;
    let mut in_quotes = false;
    let mut last_was_hour = false;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                in_quotes = false;
            } else {
                out.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            i += 1;
            continue;
        }
        if ch == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        // Check `AM/PM`
        if i + 5 <= chars.len() {
            let slice: String = chars[i..i + 5].iter().collect();
            if slice.eq_ignore_ascii_case("am/pm") {
                out.push_str(ampm);
                i += 5;
                continue;
            }
        }
        let low = ch.to_ascii_lowercase();
        if matches!(low, 'y' | 'm' | 'd' | 'h' | 's') {
            let start = i;
            while i < chars.len() && chars[i].to_ascii_lowercase() == low {
                i += 1;
            }
            let run_len = i - start;
            match low {
                'y' => {
                    last_was_hour = false;
                    if run_len <= 2 {
                        out.push_str(&format!("{:02}", year.rem_euclid(100)));
                    } else {
                        out.push_str(&format!("{year:04}"));
                    }
                }
                'd' => {
                    last_was_hour = false;
                    if run_len == 1 {
                        out.push_str(&format!("{day}"));
                    } else {
                        out.push_str(&format!("{day:02}"));
                    }
                }
                'h' => {
                    last_was_hour = true;
                    let h = match has_ampm {
                        true => hour12,
                        false => hour24,
                    };
                    if run_len == 1 {
                        out.push_str(&format!("{h}"));
                    } else {
                        out.push_str(&format!("{h:02}"));
                    }
                }
                's' => {
                    last_was_hour = false;
                    if run_len == 1 {
                        out.push_str(&format!("{second}"));
                    } else {
                        out.push_str(&format!("{second:02}"));
                    }
                }
                'm' => {
                    let next_is_sec = chars
                        .get(i..)
                        .and_then(|rest| rest.iter().find(|c| c.is_ascii_alphabetic()))
                        .is_some_and(|c| c.eq_ignore_ascii_case(&'s'));
                    if last_was_hour || next_is_sec {
                        last_was_hour = false;
                        if run_len == 1 {
                            out.push_str(&format!("{minute}"));
                        } else {
                            out.push_str(&format!("{minute:02}"));
                        }
                    } else {
                        let m_idx = usize::try_from(month.saturating_sub(1)).unwrap_or(0).min(11);
                        match run_len {
                            1 => out.push_str(&format!("{month}")),
                            2 => out.push_str(&format!("{month:02}")),
                            3 => out.push_str(MONTH_ABBR[m_idx]),
                            _ => out.push_str(MONTH_FULL[m_idx]),
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}
