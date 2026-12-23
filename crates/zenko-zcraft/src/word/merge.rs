//! Pure-Rust Bulk CSV/JSON Mail Merge Engine (inspired by `wordcraft`, zero new crates).
//!
//! Combines a single `.docx` template (with `{{var}}`, `{{#if}}`, `{{#each}}`) and a JSON array
//! (or CSV table) of recipient records into:
//! - `merged_pdf`: 1 combined multi-letter PDF via pure-Rust `docx_to_pdf_bytes` + `merge_pdf_bytes`
//! - `zip_docx`: 1 `.zip` bundle containing N individually named `.docx` files
//! - `zip_pdf`: 1 `.zip` bundle containing N individually named `.pdf` files

use crate::constants::MAIL_MERGE_OUTPUT_MODES;
use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::OoxmlArchive;
use crate::pdf::merge_pdf_bytes;
use crate::sheets::parse_csv;
use crate::word::surgical::{docx_to_pdf_bytes, fill_docx_template_bytes};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

pub const MAX_MAIL_MERGE_RECORDS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailMergeOutputMode {
    MergedPdf,
    ZipDocx,
    ZipPdf,
}

impl MailMergeOutputMode {
    pub fn parse(raw: &str) -> ZCraftResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "merged_pdf" | "pdf" | "combined_pdf" => Ok(Self::MergedPdf),
            "zip_docx" | "docx_zip" | "docx" => Ok(Self::ZipDocx),
            "zip_pdf" | "pdf_zip" => Ok(Self::ZipPdf),
            other => Err(ZCraftError::invalid_arg(
                format!("unsupported mail_merge output_mode `{other}`"),
                format!("Valid modes: {}", MAIL_MERGE_OUTPUT_MODES.join(", ")),
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::MergedPdf => "merged_pdf",
            Self::ZipDocx => "zip_docx",
            Self::ZipPdf => "zip_pdf",
        }
    }

    pub fn default_extension(self) -> &'static str {
        match self {
            Self::MergedPdf => "pdf",
            Self::ZipDocx | Self::ZipPdf => "zip",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MailMergeRequest {
    #[serde(default)]
    pub records: Vec<Value>,
    /// Output format: `merged_pdf` | `zip_docx` | `zip_pdf` (default: `zip_docx`)
    #[serde(default = "default_zip_docx")]
    pub output_mode: String,
    /// Optional record field used to name generated files inside ZIP bundles (e.g. `"client_name"` or `"id"`)
    #[serde(default)]
    pub filename_field: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub page_size: Option<String>,
}

fn default_zip_docx() -> String {
    "zip_docx".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMergeReceipt {
    pub bytes: usize,
    pub output_mode: String,
    pub records_processed: usize,
    pub files_generated: usize,
    pub total_substitutions: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_keys: Vec<String>,
    pub filenames: Vec<String>,
}

/// Parses RFC-4180 CSV text (header row + data rows) into JSON record objects for `mail_merge`.
pub fn csv_to_merge_records(csv_text: &str) -> ZCraftResult<Vec<Value>> {
    let rows = parse_csv(csv_text);
    let Some((headers, body)) = rows.split_first() else {
        return Err(ZCraftError::invalid_arg(
            "CSV data for mail_merge is empty",
            "Provide a CSV file with a header row and at least 1 data row.",
        ));
    };
    let clean_headers: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let t = h.trim();
            match t.is_empty() {
                true => format!("col_{}", i + 1),
                false => t.to_string(),
            }
        })
        .collect();
    let mut records = Vec::with_capacity(body.len());
    for row in body {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let mut obj = Map::new();
        for (i, h) in clean_headers.iter().enumerate() {
            let val = row.get(i).cloned().unwrap_or_default();
            obj.insert(h.clone(), Value::String(val));
        }
        records.push(Value::Object(obj));
    }
    Ok(records)
}

/// Runs pure-Rust bulk mail merge over a `.docx` template and N recipient records.
pub fn mail_merge_docx_bytes(
    template_docx: &[u8],
    req: &MailMergeRequest,
) -> ZCraftResult<(Vec<u8>, MailMergeReceipt)> {
    let mode = MailMergeOutputMode::parse(&req.output_mode)?;
    if req.records.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "mail_merge requires at least 1 record",
            "Provide `records: [{...}, ...]` or `records_csv` path.",
        ));
    }
    if req.records.len() > MAX_MAIL_MERGE_RECORDS {
        return Err(ZCraftError::invalid_arg(
            format!(
                "mail_merge record count {} exceeds cap ({MAX_MAIL_MERGE_RECORDS})",
                req.records.len()
            ),
            "Split batches to at most 100 records per call.",
        ));
    }

    let mut total_subs = 0usize;
    let mut unresolved: Vec<String> = Vec::new();
    let mut filenames: Vec<String> = Vec::with_capacity(req.records.len());
    let mut used_names: HashSet<String> = HashSet::new();

    let mut zip_out = OoxmlArchive::new();
    let mut pdf_buffers: Vec<Vec<u8>> = Vec::new();

    for (idx, record) in req.records.iter().enumerate() {
        let (filled_docx, tpl_rcpt) = fill_docx_template_bytes(template_docx, record)?;
        total_subs += tpl_rcpt.substitutions;
        for k in tpl_rcpt.unresolved_keys {
            if !unresolved.contains(&k) {
                unresolved.push(k);
            }
        }

        let base = derive_record_stem(record, req.filename_field.as_deref(), idx + 1);
        let unique_stem = deduplicate_stem(&base, &mut used_names);

        match mode {
            MailMergeOutputMode::ZipDocx => {
                let fname = format!("{unique_stem}.docx");
                zip_out.write_entry(&fname, &filled_docx)?;
                filenames.push(fname);
            }
            MailMergeOutputMode::ZipPdf => {
                let (pdf_bytes, _) = docx_to_pdf_bytes(
                    &filled_docx,
                    req.theme.as_deref(),
                    req.page_size.as_deref(),
                )?;
                let fname = format!("{unique_stem}.pdf");
                zip_out.write_entry(&fname, &pdf_bytes)?;
                filenames.push(fname);
            }
            MailMergeOutputMode::MergedPdf => {
                let (pdf_bytes, _) = docx_to_pdf_bytes(
                    &filled_docx,
                    req.theme.as_deref(),
                    req.page_size.as_deref(),
                )?;
                filenames.push(format!("{unique_stem}.pdf"));
                pdf_buffers.push(pdf_bytes);
            }
        }
    }

    let (out_bytes, files_generated) = match mode {
        MailMergeOutputMode::ZipDocx | MailMergeOutputMode::ZipPdf => {
            let b = zip_out.to_bytes()?;
            (b, filenames.len())
        }
        MailMergeOutputMode::MergedPdf => {
            let merged = merge_pdf_buffers_chunked(pdf_buffers)?;
            (merged, 1)
        }
    };

    let byte_len = out_bytes.len();
    Ok((
        out_bytes,
        MailMergeReceipt {
            bytes: byte_len,
            output_mode: mode.as_str().to_string(),
            records_processed: req.records.len(),
            files_generated,
            total_substitutions: total_subs,
            unresolved_keys: unresolved,
            filenames,
        },
    ))
}

/// Hierarchically merges up to `MAX_MAIL_MERGE_RECORDS` PDF buffers in bounded chunks of
/// `MAX_MERGE_INPUTS` (32) so 33–100 record mail merges never trip `merge_pdf_bytes`'s per-call cap.
fn merge_pdf_buffers_chunked(mut buffers: Vec<Vec<u8>>) -> ZCraftResult<Vec<u8>> {
    if buffers.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "no PDF records produced for merged_pdf mail merge",
            "Supply at least one record.",
        ));
    }
    let chunk_cap = crate::constants::MAX_MERGE_INPUTS.max(2);
    while buffers.len() > 1 {
        let mut next_round = Vec::with_capacity(buffers.len().div_ceil(chunk_cap));
        let mut iter = buffers.into_iter();
        loop {
            let chunk: Vec<Vec<u8>> = iter.by_ref().take(chunk_cap).collect();
            if chunk.is_empty() {
                break;
            }
            if chunk.len() == 1 {
                if let Some(single) = chunk.into_iter().next() {
                    next_round.push(single);
                }
            } else {
                let slices: Vec<&[u8]> = chunk.iter().map(Vec::as_slice).collect();
                let (merged, _) = merge_pdf_bytes(&slices)?;
                next_round.push(merged);
            }
        }
        buffers = next_round;
    }
    buffers.into_iter().next().ok_or_else(|| {
        ZCraftError::io(
            "failed to finalize merged PDF output",
            "Retry mail_merge.",
        )
    })
}

fn derive_record_stem(record: &Value, field: Option<&str>, one_based: usize) -> String {
    let raw = field
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|f| record.get(f))
        .and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| format!("record_{one_based:03}"));

    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !slug.is_empty() {
            slug.push('_');
            prev_sep = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let clean = slug.trim_matches('_');
    match clean.is_empty() {
        true => format!("record_{one_based:03}"),
        false => clean.to_string(),
    }
}

fn deduplicate_stem(base: &str, used: &mut HashSet<String>) -> String {
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    for n in 2..=10_000 {
        let cand = format!("{base}_{n}");
        if used.insert(cand.clone()) {
            return cand;
        }
    }
    format!("{base}_dup")
}
