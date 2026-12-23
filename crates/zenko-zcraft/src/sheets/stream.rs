//! Streaming O(1)-RAM large-Excel (`.xlsx`) row reader built directly on `zip::ZipArchive`
//! DEFLATE streaming + a zero-regex chunked XML row FSM (zero full-sheet DOM allocations).
//!
//! Reads arbitrarily large `100,000+` row spreadsheets in bounded 64 KiB read buffers without
//! loading the entire decompressed worksheet XML or constructing a `BTreeMap<CellCoord, CellData>`.

use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::{OoxmlArchiveView, XmlEvent, decode_xml_entities, scan_xml_events};
use crate::sheets::model::{CellValue, parse_a1};
use crate::sheets::numfmt::{format_cell_value_with_numfmt, parse_styles_numfmts};
use crate::word::inspect::{extract_xml_attr, local_name};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufReader, Read};

/// Bounded DEFLATE chunk buffer (64 KiB) keeping streaming peak memory flat regardless of row count.
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
/// Hard streaming safety guard against hostile zip-bomb worksheet streams (256 MiB decompressed).
const MAX_STREAM_DECOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum rows returned in a single bounded streaming page call.
pub const MAX_STREAM_ROWS_PER_CALL: usize = 2_000;
const DEFAULT_STREAM_ROWS: usize = 100;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct XlsxStreamRequest {
    /// Target worksheet name (defaults to the first worksheet in `xl/workbook.xml`).
    #[serde(default)]
    pub sheet: Option<String>,
    /// 0-based row offset into matching rows (default `0`).
    #[serde(default)]
    pub offset_row: usize,
    /// Maximum rows to return (clamped to `1..=2000`, default `100`).
    #[serde(default)]
    pub max_rows: Option<usize>,
    /// Optional case-insensitive literal substring filter applied per row while streaming.
    #[serde(default)]
    pub filter_contains: Option<String>,
    /// Always capture row 1 as `headers` regardless of `offset_row` (default `true`).
    #[serde(default = "default_true")]
    pub include_header: bool,
    /// Continue streaming to EOF after collecting `max_rows` to report exact `total_rows_scanned`
    /// (default `false` for instant early-exit O(offset + max_rows) latency!).
    #[serde(default)]
    pub count_all_rows: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxStreamChunk {
    pub sheet: String,
    pub available_sheets: Vec<String>,
    pub offset_row: usize,
    pub rows_returned: usize,
    pub rows_scanned: usize,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset_row: Option<usize>,
    pub headers: Vec<String>,
    /// Streamed rows with Excel `numfmt` formatting applied (`row_number_1based`, `cells`).
    pub rows: Vec<StreamedXlsxRow>,
    pub bytes_decompressed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamedXlsxRow {
    pub row_number: u32,
    pub cells: Vec<String>,
}

/// Streams rows directly out of `xl/worksheets/sheetN.xml` with constant O(1) memory overhead.
pub fn stream_xlsx_rows_bytes(
    xlsx_bytes: &[u8],
    req: &XlsxStreamRequest,
) -> ZCraftResult<XlsxStreamChunk> {
    let view = OoxmlArchiveView::from_bytes_streaming(xlsx_bytes, MAX_STREAM_DECOMPRESSED_BYTES)?;
    let wb_xml = view.read_entry_utf8("xl/workbook.xml").map_err(|_| {
        ZCraftError::format(
            "invalid XLSX package: missing `xl/workbook.xml`",
            "Verify the file is a valid `.xlsx` workbook.",
        )
    })?;
    let rel_map = view
        .read_entry_utf8("xl/_rels/workbook.xml.rels")
        .ok()
        .map(|xml| parse_rels(&xml))
        .unwrap_or_default();
    let sheet_entries = parse_sheets(&wb_xml);
    if sheet_entries.is_empty() {
        return Err(ZCraftError::format(
            "workbook contains no worksheets",
            "Verify `xl/workbook.xml` defines at least one sheet.",
        ));
    }

    let available_sheets: Vec<String> = sheet_entries.iter().map(|(n, _)| n.clone()).collect();
    let chosen_idx = match req.sheet.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(want) => sheet_entries
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(want))
            .ok_or_else(|| {
                ZCraftError::invalid_arg(
                    format!("worksheet `{want}` not found"),
                    format!("Available sheets: {}", available_sheets.join(", ")),
                )
            })?,
        None => 0,
    };
    let (sheet_name, rid) = &sheet_entries[chosen_idx];
    let target_path = rel_map
        .get(rid)
        .map(|t| normalize_xl_path(t))
        .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", chosen_idx + 1));

    // Shared strings and style formats are compact metadata tables read once before streaming rows
    let shared_strings = if view.contains("xl/sharedStrings.xml")
        && let Ok(ss_xml) = view.read_entry_utf8("xl/sharedStrings.xml")
    {
        parse_shared_strings(&ss_xml)
    } else {
        Vec::new()
    };
    let style_formats = if view.contains("xl/styles.xml")
        && let Ok(st_xml) = view.read_entry_utf8("xl/styles.xml")
    {
        parse_styles_numfmts(&st_xml)
    } else {
        Vec::new()
    };

    let entry = view.open_entry_reader(&target_path)?;

    let max_rows = req
        .max_rows
        .unwrap_or(DEFAULT_STREAM_ROWS)
        .clamp(1, MAX_STREAM_ROWS_PER_CALL);
    let filter_lower = req
        .filter_contains
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let mut reader = BufReader::with_capacity(STREAM_CHUNK_BYTES, entry);
    let mut chunk_buf = [0u8; STREAM_CHUNK_BYTES];
    let mut carry = String::new();
    let mut utf8_tail: Vec<u8> = Vec::new();
    let mut bytes_decompressed: u64 = 0;

    let mut headers: Vec<String> = Vec::new();
    let mut rows: Vec<StreamedXlsxRow> = Vec::with_capacity(max_rows.min(256));
    let mut rows_scanned: usize = 0;
    let mut matched_idx: usize = 0;
    let mut has_more = false;
    let mut auto_row_num: u32 = 0;

    'stream: loop {
        let n = reader.read(&mut chunk_buf).map_err(|e| {
            ZCraftError::io(
                format!("streaming worksheet read failed: {e}"),
                "Ensure the `.xlsx` file is not corrupted.",
            )
        })?;
        if n == 0 {
            break;
        }
        bytes_decompressed = bytes_decompressed.saturating_add(n as u64);
        if bytes_decompressed > MAX_STREAM_DECOMPRESSED_BYTES {
            return Err(ZCraftError::security(
                format!(
                    "streaming worksheet `{target_path}` exceeded 256 MiB decompressed cap (zip-bomb guard)"
                ),
                "Split oversized spreadsheets or verify archive safety.",
            ));
        }

        // Handle UTF-8 codepoints split across 64 KiB read boundaries cleanly
        let slice = if utf8_tail.is_empty() {
            &chunk_buf[..n]
        } else {
            utf8_tail.extend_from_slice(&chunk_buf[..n]);
            &utf8_tail[..]
        };
        let valid_len = match std::str::from_utf8(slice) {
            Ok(s) => {
                carry.push_str(s);
                slice.len()
            }
            Err(err) => {
                let good = err.valid_up_to();
                if good > 0
                    && let Ok(s) = std::str::from_utf8(&slice[..good])
                {
                    carry.push_str(s);
                }
                if err.error_len().is_some() {
                    // Replace genuinely invalid byte and move past it
                    carry.push('\u{FFFD}');
                    good + err.error_len().unwrap_or(1)
                } else {
                    good
                }
            }
        };
        if valid_len < slice.len() {
            let leftover = slice[valid_len..].to_vec();
            utf8_tail = leftover;
        } else {
            utf8_tail.clear();
        }

        // Extract every complete `<row ...>...</row>` or `<row .../>` element from `carry`
        let mut cursor = 0usize;
        while let Some(rel_start) = find_row_start(&carry[cursor..]) {
            let start = cursor + rel_start;
            let Some(gt_rel) = carry[start..].find('>') else {
                // Incomplete opening `<row ...` — wait for next chunk
                cursor = start;
                break;
            };
            let open_end = start + gt_rel;
            let is_self_closing = carry.as_bytes().get(open_end.saturating_sub(1)) == Some(&b'/');
            let row_end = if is_self_closing {
                open_end + 1
            } else if let Some(close_rel) = carry[open_end + 1..].find("</row>") {
                open_end + 1 + close_rel + "</row>".len()
            } else {
                // Incomplete `<row>...</row>` — keep from `start` until next chunk
                cursor = start;
                break;
            };

            let row_xml = &carry[start..row_end];
            cursor = row_end;

            auto_row_num = auto_row_num.saturating_add(1);
            let (row_num, cells) =
                parse_single_streamed_row(row_xml, auto_row_num, &shared_strings, &style_formats);
            auto_row_num = row_num;
            rows_scanned += 1;

            if rows_scanned == 1 && req.include_header {
                headers = cells.clone();
            }

            if let Some(ref needle) = filter_lower {
                let hit = cells
                    .iter()
                    .any(|c| c.to_ascii_lowercase().contains(needle.as_str()));
                if !hit {
                    continue;
                }
            }

            let cur_match = matched_idx;
            matched_idx += 1;

            if cur_match < req.offset_row {
                continue;
            }
            if rows.len() < max_rows {
                rows.push(StreamedXlsxRow {
                    row_number: row_num,
                    cells,
                });
            } else {
                has_more = true;
                if !req.count_all_rows {
                    break 'stream;
                }
            }
        }

        // Compact `carry`, keeping only the unprocessed tail (or last few bytes in case `<row` is split!)
        if cursor > 0 {
            carry.drain(..cursor);
        } else if carry.len() > 8 {
            // No `<row` found yet (e.g. inside `<sheetViews>` / `<cols>` header): keep last 8 bytes for boundary safety
            let mut keep_from = carry.len() - 8;
            while keep_from < carry.len() && !carry.is_char_boundary(keep_from) {
                keep_from += 1;
            }
            carry.drain(..keep_from);
        }
    }

    let rows_returned = rows.len();
    let next_offset_row = has_more.then_some(req.offset_row.saturating_add(rows_returned));

    Ok(XlsxStreamChunk {
        sheet: sheet_name.clone(),
        available_sheets,
        offset_row: req.offset_row,
        rows_returned,
        rows_scanned,
        has_more,
        next_offset_row,
        headers,
        rows,
        bytes_decompressed,
    })
}

fn find_row_start(slice: &str) -> Option<usize> {
    let mut search = 0usize;
    while let Some(rel) = slice[search..].find("<row") {
        let abs = search + rel;
        let next = slice.as_bytes().get(abs + 4).copied();
        if matches!(next, Some(b'>' | b' ' | b'/' | b'\t' | b'\r' | b'\n')) {
            return Some(abs);
        }
        search = abs + 4;
    }
    None
}

fn parse_single_streamed_row(
    row_xml: &str,
    fallback_row_num: u32,
    shared_strings: &[String],
    style_formats: &[String],
) -> (u32, Vec<String>) {
    let mut row_num = fallback_row_num;
    let mut cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_col: usize = 0;
    let mut next_auto_col: usize = 0;
    let mut cell_type = String::new();
    let mut cell_style: Option<u32> = None;
    let mut in_v = false;
    let mut in_t = false;
    let mut val_buf = String::new();

    for ev in scan_xml_events(row_xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } => {
                match local_name(name) {
                    "row" => {
                        if let Some(r_str) = extract_xml_attr(attrs_raw, "r")
                            && let Ok(r) = r_str.parse::<u32>()
                        {
                            row_num = r;
                        }
                    }
                    "c" => {
                        in_cell = true;
                        val_buf.clear();
                        cell_type = extract_xml_attr(attrs_raw, "t").unwrap_or_default();
                        cell_style = extract_xml_attr(attrs_raw, "s")
                            .and_then(|s| s.parse::<u32>().ok());
                        if let Some(r_attr) = extract_xml_attr(attrs_raw, "r")
                            && let Ok(coord) = parse_a1(&r_attr)
                        {
                            cell_col = usize::from(coord.col);
                            next_auto_col = cell_col + 1;
                        } else {
                            cell_col = next_auto_col;
                            next_auto_col += 1;
                        }
                        if matches!(ev, XmlEvent::EmptyTag { .. }) {
                            in_cell = false;
                        }
                    }
                    "v" if in_cell => in_v = true,
                    "t" if in_cell => in_t = true,
                    _ => {}
                }
            }
            XmlEvent::Text(raw) if in_cell && (in_v || in_t) => {
                val_buf.push_str(&decode_xml_entities(raw));
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "v" => in_v = false,
                "t" => in_t = false,
                "c" if in_cell => {
                    in_cell = false;
                    let cell_val = match cell_type.as_str() {
                        "s" => val_buf
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| shared_strings.get(i))
                            .cloned()
                            .map_or(CellValue::Empty, CellValue::Text),
                        "inlineStr" | "str" => CellValue::Text(val_buf.clone()),
                        "b" => CellValue::Bool(val_buf.trim() == "1" || val_buf.trim().eq_ignore_ascii_case("true")),
                        "e" => CellValue::Error(val_buf.clone()),
                        _ => {
                            let trimmed = val_buf.trim();
                            if trimmed.is_empty() {
                                CellValue::Empty
                            } else if let Ok(n) = trimmed.parse::<f64>() {
                                CellValue::Number(n)
                            } else {
                                CellValue::Text(val_buf.clone())
                            }
                        }
                    };
                    let formatted = match cell_style.and_then(|sid| style_formats.get(sid as usize)) {
                        Some(fmt) if !fmt.is_empty() => format_cell_value_with_numfmt(&cell_val, Some(fmt)),
                        _ => cell_val.display_string(),
                    };
                    if cell_col < 1_024 {
                        if cells.len() <= cell_col {
                            cells.resize(cell_col + 1, String::new());
                        }
                        cells[cell_col] = formatted;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    (row_num, cells)
}

fn parse_rels(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for ev in scan_xml_events(xml) {
        if let XmlEvent::EmptyTag { name, attrs_raw } | XmlEvent::StartTag { name, attrs_raw } = ev
            && local_name(name) == "Relationship"
            && let (Some(id), Some(target)) = (
                extract_xml_attr(attrs_raw, "Id"),
                extract_xml_attr(attrs_raw, "Target"),
            )
        {
            map.insert(id, target);
        }
    }
    map
}

fn parse_sheets(wb_xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for ev in scan_xml_events(wb_xml) {
        if let XmlEvent::EmptyTag { name, attrs_raw } | XmlEvent::StartTag { name, attrs_raw } = ev
            && local_name(name) == "sheet"
            && let Some(sname) = extract_xml_attr(attrs_raw, "name")
        {
            let rid = extract_xml_attr(attrs_raw, "r:id")
                .or_else(|| extract_xml_attr(attrs_raw, "id"))
                .unwrap_or_default();
            out.push((sname, rid));
        }
    }
    out
}

fn normalize_xl_path(target: &str) -> String {
    let clean = target.trim().replace('\\', "/");
    let stripped = clean.trim_start_matches('/');
    if stripped.starts_with("xl/") {
        stripped.to_string()
    } else if let Some(rest) = stripped.strip_prefix("../") {
        rest.to_string()
    } else {
        format!("xl/{stripped}")
    }
}

fn parse_shared_strings(xml: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut cur = String::new();
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => match local_name(name) {
                "si" => {
                    in_si = true;
                    cur.clear();
                }
                "t" if in_si => in_t = true,
                _ => {}
            },
            XmlEvent::Text(raw) if in_si && in_t => {
                cur.push_str(&decode_xml_entities(raw));
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => in_t = false,
                "si" if in_si => {
                    in_si = false;
                    strings.push(std::mem::take(&mut cur));
                }
                _ => {}
            },
            _ => {}
        }
    }
    strings
}
