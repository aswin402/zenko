//! Zip-bomb-safe pure-Rust recursive archive digester built directly over `OoxmlArchive`.
//!
//! Safely unpacks `.zip` bundles (up to depth 3, bounded entries, bounded total uncompressed
//! bytes, 100:1 expansion cap, path-traversal guard) and automatically dispatches `.pdf`,
//! `.docx`, `.xlsx`, `.pptx`, `.csv`, and text/Markdown members through ZCraft's native
//! inspectors so an agent can digest an entire document bundle in one deterministic call.

use crate::constants::MAX_NESTED_ARCHIVES;
use crate::error::ZCraftResult;
use crate::ooxml::OoxmlArchiveView;
use crate::pdf::inspect_pdf_bytes;
use crate::sheets::{inspect_xlsx_bytes, parse_csv};
use crate::slides::inspect_pptx_bytes;
use crate::word::inspect_docx_bytes;
use serde::{Deserialize, Serialize};

pub const MAX_ARCHIVE_DEPTH: usize = 3;
pub const MAX_ARCHIVE_FILES: usize = 128;
pub const MAX_ARCHIVE_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
const PREVIEW_CHAR_CAP: usize = 320;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveMemberDigest {
    pub path: String,
    pub depth: usize,
    pub format: String,
    pub bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub preview: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveDigestReport {
    pub total_files: usize,
    pub nested_archives: usize,
    pub total_bytes: u64,
    pub max_depth_reached: usize,
    pub truncated: bool,
    pub entries: Vec<ArchiveMemberDigest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Deterministically digests a `.zip` archive (recursing into nested `.zip` archives up to
/// `max_depth`, capped at `MAX_ARCHIVE_DEPTH = 3`) with strict zip-bomb and traversal guards.
pub fn digest_zip_archive_bytes(
    bytes: &[u8],
    max_depth: Option<usize>,
) -> ZCraftResult<ArchiveDigestReport> {
    let depth_limit = max_depth.unwrap_or(MAX_ARCHIVE_DEPTH).min(MAX_ARCHIVE_DEPTH);
    let mut state = DigestState {
        depth_limit,
        total_files: 0,
        nested_archives: 0,
        total_bytes: 0,
        max_depth_reached: 0,
        truncated: false,
        entries: Vec::new(),
        warnings: Vec::new(),
    };
    digest_level(bytes, "", 0, &mut state)?;
    Ok(ArchiveDigestReport {
        total_files: state.total_files,
        nested_archives: state.nested_archives,
        total_bytes: state.total_bytes,
        max_depth_reached: state.max_depth_reached,
        truncated: state.truncated,
        entries: state.entries,
        warnings: state.warnings,
    })
}

struct DigestState {
    depth_limit: usize,
    total_files: usize,
    nested_archives: usize,
    total_bytes: u64,
    max_depth_reached: usize,
    truncated: bool,
    entries: Vec<ArchiveMemberDigest>,
    warnings: Vec<String>,
}

fn digest_level(
    zip_bytes: &[u8],
    prefix: &str,
    depth: usize,
    state: &mut DigestState,
) -> ZCraftResult<()> {
    let archive = OoxmlArchiveView::from_bytes(zip_bytes)?;
    state.max_depth_reached = state.max_depth_reached.max(depth);

    let names: Vec<String> = archive.entry_names().into_iter().map(ToOwned::to_owned).collect();
    for name in names {
        if name.ends_with('/') {
            continue;
        }
        if state.total_files >= MAX_ARCHIVE_FILES {
            state.truncated = true;
            if !state.warnings.iter().any(|w| w.contains("file limit")) {
                state.warnings.push(format!(
                    "Archive digest capped at {MAX_ARCHIVE_FILES} files for bounded memory."
                ));
            }
            break;
        }

        let member_bytes = match archive.read_entry(&name) {
            Ok(b) => b,
            Err(err) => {
                state
                    .warnings
                    .push(format!("Skipped unreadable archive member `{name}`: {err}"));
                continue;
            }
        };
        if state.total_bytes.saturating_add(member_bytes.len() as u64) > MAX_ARCHIVE_TOTAL_BYTES {
            state.truncated = true;
            state.warnings.push(format!(
                "Archive digest stopped at `{name}`: exceeded {MAX_ARCHIVE_TOTAL_BYTES} B uncompressed cap."
            ));
            break;
        }
        state.total_bytes = state.total_bytes.saturating_add(member_bytes.len() as u64);

        let full_path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}::{name}")
        };
        let ext = ext_lower_str(&name);

        if ext == "zip" {
            if state.nested_archives >= MAX_NESTED_ARCHIVES {
                state.truncated = true;
                state.warnings.push(format!(
                    "Skipped nested archive `{full_path}`: nested archive cap ({MAX_NESTED_ARCHIVES}) reached."
                ));
                continue;
            }
            state.nested_archives += 1;
            if depth < state.depth_limit {
                if let Err(err) = digest_level(&member_bytes, &full_path, depth + 1, state) {
                    state
                        .warnings
                        .push(format!("Skipped nested archive `{full_path}`: {err}"));
                }
            } else {
                state.warnings.push(format!(
                    "Skipped nested archive `{full_path}`: max recursion depth ({}) reached.",
                    state.depth_limit
                ));
            }
            continue;
        }

        state.total_files += 1;
        state
            .entries
            .push(digest_member(&full_path, &ext, depth, &member_bytes));
    }
    Ok(())
}

fn digest_member(path: &str, ext: &str, depth: usize, bytes: &[u8]) -> ArchiveMemberDigest {
    let mut warnings = Vec::new();
    match ext {
        "pdf" => match inspect_pdf_bytes(bytes, Some(path.to_string())) {
            Ok(doc) => ArchiveMemberDigest {
                path: path.to_string(),
                depth,
                format: "pdf".into(),
                bytes: bytes.len(),
                unit_count: Some(doc.metadata.page_count as usize),
                title: doc.metadata.title.clone(),
                preview: truncate_preview(&doc.plain_text()),
                warnings,
            },
            Err(e) => {
                warnings.push(e.to_string());
                fallback_member(path, "pdf", depth, bytes.len(), warnings)
            }
        },
        "docx" => match inspect_docx_bytes(bytes, Some(path.to_string())) {
            Ok(s) => ArchiveMemberDigest {
                path: path.to_string(),
                depth,
                format: "docx".into(),
                bytes: bytes.len(),
                unit_count: Some(s.paragraph_count),
                title: s.doc.metadata.title.clone(),
                preview: truncate_preview(&s.doc.plain_text()),
                warnings,
            },
            Err(e) => {
                warnings.push(e.to_string());
                fallback_member(path, "docx", depth, bytes.len(), warnings)
            }
        },
        "xlsx" => match inspect_xlsx_bytes(bytes, Some(path.to_string())) {
            Ok(s) => ArchiveMemberDigest {
                path: path.to_string(),
                depth,
                format: "xlsx".into(),
                bytes: bytes.len(),
                unit_count: Some(s.sheets.len()),
                title: s.doc.metadata.title.clone(),
                preview: truncate_preview(&s.doc.plain_text()),
                warnings,
            },
            Err(e) => {
                warnings.push(e.to_string());
                fallback_member(path, "xlsx", depth, bytes.len(), warnings)
            }
        },
        "pptx" => match inspect_pptx_bytes(bytes, Some(path.to_string())) {
            Ok(s) => ArchiveMemberDigest {
                path: path.to_string(),
                depth,
                format: "pptx".into(),
                bytes: bytes.len(),
                unit_count: Some(s.slides.len()),
                title: s.doc.metadata.title.clone(),
                preview: truncate_preview(&s.doc.plain_text()),
                warnings,
            },
            Err(e) => {
                warnings.push(e.to_string());
                fallback_member(path, "pptx", depth, bytes.len(), warnings)
            }
        },
        "csv" => {
            let text = String::from_utf8_lossy(bytes);
            let rows = parse_csv(&text);
            ArchiveMemberDigest {
                path: path.to_string(),
                depth,
                format: "csv".into(),
                bytes: bytes.len(),
                unit_count: Some(rows.len()),
                title: None,
                preview: truncate_preview(&text),
                warnings,
            }
        }
        "md" | "markdown" | "txt" | "json" | "yaml" | "yml" | "toml" | "xml" | "rs" | "ts"
        | "tsx" | "js" | "py" | "html" | "css" => {
            let text = String::from_utf8_lossy(bytes);
            ArchiveMemberDigest {
                path: path.to_string(),
                depth,
                format: if ext.is_empty() {
                    "text".into()
                } else {
                    ext.to_string()
                },
                bytes: bytes.len(),
                unit_count: Some(text.lines().count()),
                title: None,
                preview: truncate_preview(&text),
                warnings,
            }
        }
        other => ArchiveMemberDigest {
            path: path.to_string(),
            depth,
            format: if other.is_empty() {
                "binary".into()
            } else {
                other.to_string()
            },
            bytes: bytes.len(),
            unit_count: None,
            title: None,
            preview: format!("[binary asset: {} bytes]", bytes.len()),
            warnings,
        },
    }
}

fn fallback_member(
    path: &str,
    format: &str,
    depth: usize,
    bytes: usize,
    warnings: Vec<String>,
) -> ArchiveMemberDigest {
    ArchiveMemberDigest {
        path: path.to_string(),
        depth,
        format: format.to_string(),
        bytes,
        unit_count: None,
        title: None,
        preview: String::new(),
        warnings,
    }
}

fn ext_lower_str(path: &str) -> String {
    path.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

fn truncate_preview(text: &str) -> String {
    let single_line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = String::new();
    for (idx, ch) in single_line.chars().enumerate() {
        if idx >= PREVIEW_CHAR_CAP {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}
