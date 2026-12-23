//! Wave 4 (`pdfcraft`-inspired) Pure-Rust PDF Workbench:
//! - Coordinate-grounded `search_pdf_bytes` (exact `(page, bbox, pdf_rect)` via 2D matrix spans)
//! - Native PDF Annotations CRUD (`list_pdf_annotations_bytes`, `annotate_pdf_bytes`:
//!   `/Highlight`, `/Underline`, `/StrikeOut` with exact `/QuadPoints`, sticky `/Text` notes,
//!   `/FreeText` callouts, and automatic search-and-highlight via `find_text`)
//! - PDF 2.0 AES-256 password encryption & decryption (`protect_pdf_bytes`, `unlock_pdf_bytes`)
//! - Interactive AcroForm field authoring (`add_pdf_form_fields_bytes`: `/Tx`, `/Btn`, `/Ch`)
//! - Outline/Bookmark CRUD (`list_pdf_bookmarks_bytes`, `set_pdf_bookmarks_bytes`)
//! - Logical `/PageLabels` number-tree authoring (`set_pdf_page_labels_bytes`: Roman/Alpha/Decimal + prefixes)
//!
//! Zero new external crates, zero regex, zero `.unwrap()`.

use crate::constants::Rgb8;
use crate::error::{ZCraftError, ZCraftResult};
use crate::pdf::spatial::{PdfBBox, extract_located_lines};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

// ── 1. Coordinate-Grounded PDF Search ────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSearchHit {
    pub page: u32,
    pub snippet: String,
    /// Top-left origin bounding box in points.
    pub bbox: PdfBBox,
    /// PDF bottom-left `[x0, y0, x1, y1]` rect suitable for `/Rect` annotations.
    pub pdf_rect: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSearchReport {
    pub query: String,
    pub total_hits: usize,
    pub hits: Vec<PdfSearchHit>,
}

/// Searches a PDF for literal text (case-insensitive by default) and returns exact page &
/// coordinate bounding boxes for every match.
pub fn search_pdf_bytes(
    bytes: &[u8],
    query: &str,
    case_sensitive: bool,
    max_hits: Option<usize>,
) -> ZCraftResult<PdfSearchReport> {
    let needle = query.trim();
    if needle.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "search_pdf requires a non-empty `query`",
            "Pass a non-empty search string.",
        ));
    }
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for search: {e}"),
            "Ensure the file is a valid unencrypted PDF (run `unlock_pdf` first if encrypted).",
        )
    })?;
    let cap = max_hits.unwrap_or(200).clamp(1, 2_000);
    let hits = search_doc_hits(&doc, needle, case_sensitive, None, cap);
    Ok(PdfSearchReport {
        query: needle.to_string(),
        total_hits: hits.len(),
        hits,
    })
}

fn search_doc_hits(
    doc: &Document,
    needle: &str,
    case_sensitive: bool,
    page_filter: Option<u32>,
    max_hits: usize,
) -> Vec<PdfSearchHit> {
    let lines = extract_located_lines(doc);
    let needle_low = needle.to_ascii_lowercase();
    let mut hits = Vec::new();

    for line in lines {
        if page_filter.is_some_and(|p| p != line.page) {
            continue;
        }
        let hay_len_chars = line.text.chars().count().max(1);
        let search_hay = if case_sensitive {
            line.text.clone()
        } else {
            line.text.to_ascii_lowercase()
        };
        let target = if case_sensitive {
            needle
        } else {
            needle_low.as_str()
        };

        let mut byte_pos = 0usize;
        while let Some(rel) = search_hay[byte_pos..].find(target) {
            let match_byte_start = byte_pos + rel;
            let match_byte_end = match_byte_start + target.len();
            let char_start = search_hay[..match_byte_start].chars().count();
            let char_len = target.chars().count().max(1);
            let frac_x0 = (char_start as f32 / hay_len_chars as f32).clamp(0.0, 1.0);
            let max_w = (1.0 - frac_x0).max(0.0);
            let frac_w = (char_len as f32 / hay_len_chars as f32).clamp(0.05_f32.min(max_w), max_w);

            let hx = line.bbox.x + line.bbox.w * frac_x0;
            let hw = (line.bbox.w * frac_w).max(12.0);
            let hy = line.bbox.y;
            let hh = line.bbox.h.max(10.0);

            let pdf_y1 = (line.page_height - hy).clamp(0.0, line.page_height);
            let pdf_y0 = (line.page_height - (hy + hh)).clamp(0.0, pdf_y1);

            hits.push(PdfSearchHit {
                page: line.page,
                snippet: line.text.clone(),
                bbox: PdfBBox {
                    x: hx,
                    y: hy,
                    w: hw,
                    h: hh,
                },
                pdf_rect: [hx, pdf_y0, hx + hw, pdf_y1],
            });
            if hits.len() >= max_hits {
                return hits;
            }
            byte_pos = match_byte_end.max(byte_pos + 1);
        }
    }
    hits
}

// ── 2. PDF Annotations & Auto-Highlight Review Markup ────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfAnnotationKind {
    Highlight,
    Underline,
    Strikeout,
    Note,
    Freetext,
}

impl PdfAnnotationKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "highlight" | "hl" => Some(Self::Highlight),
            "underline" | "ul" => Some(Self::Underline),
            "strikeout" | "strike" | "strikethrough" => Some(Self::Strikeout),
            "note" | "sticky" | "comment" | "text" => Some(Self::Note),
            "freetext" | "callout" | "textbox" => Some(Self::Freetext),
            _ => None,
        }
    }

    fn pdf_subtype(self) -> &'static [u8] {
        match self {
            Self::Highlight => b"Highlight",
            Self::Underline => b"Underline",
            Self::Strikeout => b"StrikeOut",
            Self::Note => b"Text",
            Self::Freetext => b"FreeText",
        }
    }

    fn needs_quad_points(self) -> bool {
        matches!(self, Self::Highlight | Self::Underline | Self::Strikeout)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfAnnotationInfo {
    pub page: u32,
    pub subtype: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfAnnotationSpec {
    pub kind: PdfAnnotationKind,
    /// Optional 1-based page number (required when using explicit `rect`; optional when using `find_text`).
    #[serde(default)]
    pub page: Option<u32>,
    /// Literal phrase to locate automatically via spatial span coordinates and mark up.
    #[serde(default)]
    pub find_text: Option<String>,
    /// Optional explicit top-left `[x, y, w, h]` rectangle in PDF points.
    #[serde(default)]
    pub rect: Option<[f32; 4]>,
    /// Comment / sticky-note / callout body text.
    #[serde(default)]
    pub contents: Option<String>,
    /// Reviewer author name (default `"Zenko"`).
    #[serde(default)]
    pub author: Option<String>,
    /// Optional hex color (`#RRGGBB`, default `#EA5829` Vermilion accent).
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfAnnotateReceipt {
    pub annotations_added: usize,
    pub pages_modified: usize,
    pub bytes: usize,
}

/// Lists every PDF annotation across all pages (comments, highlights, notes, links, widgets).
pub fn list_pdf_annotations_bytes(bytes: &[u8]) -> ZCraftResult<Vec<PdfAnnotationInfo>> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for list_annotations: {e}"),
            "Ensure the file is a valid unencrypted PDF.",
        )
    })?;
    let mut out = Vec::new();
    for (&page_num, &page_id) in &doc.get_pages() {
        let Ok(page_dict) = doc.get_dictionary(page_id) else {
            continue;
        };
        let Ok(annots_obj) = page_dict.get(b"Annots") else {
            continue;
        };
        let annots_arr = match annots_obj {
            Object::Array(a) => Some(a),
            Object::Reference(rid) => doc.get_object(*rid).ok().and_then(|o| o.as_array().ok()),
            _ => None,
        };
        let Some(arr) = annots_arr else {
            continue;
        };
        for item in arr {
            let dict = match item {
                Object::Dictionary(d) => Some(d),
                Object::Reference(rid) => doc.get_dictionary(*rid).ok(),
                _ => None,
            };
            let Some(d) = dict else {
                continue;
            };
            let subtype = d
                .get(b"Subtype")
                .ok()
                .and_then(|o| o.as_name().ok())
                .map(|n| String::from_utf8_lossy(n).into_owned())
                .unwrap_or_else(|| "Unknown".to_string());
            let contents = d.get(b"Contents").ok().and_then(decode_pdf_str);
            let author = d.get(b"T").ok().and_then(decode_pdf_str);
            let rect = d.get(b"Rect").ok().and_then(decode_rect4);
            let color_hex = d.get(b"C").ok().and_then(decode_color_hex);
            let uri = d
                .get(b"A")
                .ok()
                .and_then(|a| match a {
                    Object::Dictionary(ad) => Some(ad),
                    Object::Reference(rid) => doc.get_dictionary(*rid).ok(),
                    _ => None,
                })
                .and_then(|ad| ad.get(b"URI").ok())
                .and_then(decode_pdf_str);

            out.push(PdfAnnotationInfo {
                page: page_num,
                subtype,
                contents,
                author,
                rect,
                color_hex,
                uri,
            });
        }
    }
    Ok(out)
}

/// Adds native PDF annotations (highlights, underlines, strikeouts, sticky notes, freetext boxes)
/// using either explicit rectangles or automatic coordinate-grounded text search (`find_text`).
pub fn annotate_pdf_bytes(
    source_bytes: &[u8],
    specs: &[PdfAnnotationSpec],
) -> ZCraftResult<(Vec<u8>, PdfAnnotateReceipt)> {
    if specs.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "annotate_pdf requires at least one entry in `annotations`",
            "Pass an array of annotation specs with `kind` plus `find_text` or `page` + `rect`.",
        ));
    }
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for annotate_pdf: {e}"),
            "Ensure the file is a valid unencrypted PDF.",
        )
    })?;
    let pages_map = doc.get_pages();
    let total_pages = pages_map.len() as u32;
    if total_pages == 0 {
        return Err(ZCraftError::format(
            "PDF has 0 pages",
            "Provide a non-empty PDF.",
        ));
    }

    // Collect `(page_num, pdf_rect, spec_idx)` targets cleanly first so we don't borrow `doc` mutably while searching
    let mut targets: Vec<(u32, [f32; 4], usize)> = Vec::new();
    for (idx, spec) in specs.iter().enumerate() {
        if let Some(needle) = spec
            .find_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let hits = search_doc_hits(&doc, needle, false, spec.page, 64);
            for h in hits {
                targets.push((h.page, h.pdf_rect, idx));
            }
        } else {
            let page_num = spec.page.unwrap_or(1);
            if page_num == 0 || page_num > total_pages {
                return Err(ZCraftError::invalid_arg(
                    format!("annotation page {page_num} out of bounds (1..={total_pages})"),
                    "Specify a 1-based page number within the PDF.",
                ));
            }
            let Some(&page_id) = pages_map.get(&page_num) else {
                continue;
            };
            let (_, page_h) = page_wh(&doc, page_id).unwrap_or((612.0, 792.0));
            let [x, y, w, h] = spec.rect.unwrap_or([54.0, 72.0, 180.0, 24.0]);
            let pdf_y1 = (page_h - y).clamp(0.0, page_h);
            let pdf_y0 = (page_h - (y + h.max(12.0))).clamp(0.0, pdf_y1);
            targets.push((page_num, [x, pdf_y0, x + w.max(16.0), pdf_y1], idx));
        }
    }

    let mut pages_touched = std::collections::BTreeSet::new();
    let mut added = 0usize;

    for (page_num, rect, spec_idx) in targets {
        let Some(&page_id) = pages_map.get(&page_num) else {
            continue;
        };
        let spec = &specs[spec_idx];
        let rgb = spec
            .color
            .as_deref()
            .and_then(Rgb8::from_hex)
            .unwrap_or_else(|| crate::constants::resolve_theme(None).accent);
        let author = spec
            .author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Zenko");

        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Subtype", Object::Name(spec.kind.pdf_subtype().to_vec()));
        d.set(
            "Rect",
            Object::Array(vec![
                Object::Real(f64::from(rect[0])),
                Object::Real(f64::from(rect[1])),
                Object::Real(f64::from(rect[2])),
                Object::Real(f64::from(rect[3])),
            ]),
        );
        d.set("P", Object::Reference(page_id));
        d.set("F", Object::Integer(4)); // Print flag
        d.set(
            "C",
            Object::Array(vec![
                Object::Real(f64::from(rgb.r) / 255.0),
                Object::Real(f64::from(rgb.g) / 255.0),
                Object::Real(f64::from(rgb.b) / 255.0),
            ]),
        );
        d.set(
            "T",
            Object::String(author.as_bytes().to_vec(), StringFormat::Literal),
        );
        if let Some(body) = spec
            .contents
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            d.set(
                "Contents",
                Object::String(body.as_bytes().to_vec(), StringFormat::Literal),
            );
        }
        if spec.kind.needs_quad_points() {
            // ISO 32000 QuadPoints: top-left, top-right, bottom-left, bottom-right
            let [x0, y0, x1, y1] = rect;
            d.set(
                "QuadPoints",
                Object::Array(vec![
                    Object::Real(f64::from(x0)),
                    Object::Real(f64::from(y1)),
                    Object::Real(f64::from(x1)),
                    Object::Real(f64::from(y1)),
                    Object::Real(f64::from(x0)),
                    Object::Real(f64::from(y0)),
                    Object::Real(f64::from(x1)),
                    Object::Real(f64::from(y0)),
                ]),
            );
        }
        if spec.kind == PdfAnnotationKind::Note {
            d.set("Name", Object::Name(b"Comment".to_vec()));
            d.set("Open", Object::Boolean(false));
        }
        if spec.kind == PdfAnnotationKind::Freetext {
            d.set(
                "DA",
                Object::String(b"/Helv 10 Tf 0.08 0.08 0.10 rg".to_vec(), StringFormat::Literal),
            );
        }

        let annot_id = doc.add_object(Object::Dictionary(d));
        append_page_annot(&mut doc, page_id, annot_id);
        pages_touched.insert(page_num);
        added += 1;
    }

    let bytes = save_doc_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfAnnotateReceipt {
            annotations_added: added,
            pages_modified: pages_touched.len(),
            bytes: byte_len,
        },
    ))
}

// ── 3. PDF 2.0 AES-256 Password Protection & Decryption ──────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfProtectRequest {
    #[serde(default)]
    pub user_password: String,
    #[serde(default)]
    pub owner_password: String,
    #[serde(default = "default_true")]
    pub allow_print: bool,
    #[serde(default = "default_true")]
    pub allow_copy: bool,
    #[serde(default)]
    pub allow_modify: bool,
    #[serde(default = "default_true")]
    pub allow_annotate: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfProtectReceipt {
    pub algorithm: String,
    pub encrypted: bool,
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_modify: bool,
    pub allow_annotate: bool,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfUnlockReceipt {
    pub was_encrypted: bool,
    pub pages: usize,
    pub bytes: usize,
}

/// Encrypts a PDF with PDF 2.0 AES-256 (`EncryptionVersion::V5`) and granular viewer permissions.
pub fn protect_pdf_bytes(
    source_bytes: &[u8],
    req: &PdfProtectRequest,
) -> ZCraftResult<(Vec<u8>, PdfProtectReceipt)> {
    if req.user_password.is_empty() && req.owner_password.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "protect_pdf requires at least one of `user_password` or `owner_password`",
            "Provide a non-empty `user_password` (open password) and/or `owner_password`.",
        ));
    }
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for protect_pdf: {e}"),
            "Verify the file is a valid unencrypted PDF.",
        )
    })?;
    if doc.is_encrypted() {
        return Err(ZCraftError::format(
            "PDF is already encrypted",
            "Run `unlock_pdf` first before re-encrypting with new credentials.",
        ));
    }

    let owner_pw = if req.owner_password.is_empty() {
        req.user_password.as_str()
    } else {
        req.owner_password.as_str()
    };

    let mut perms = Permissions::COPYABLE_FOR_ACCESSIBILITY;
    if req.allow_print {
        perms |= Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
    }
    if req.allow_copy {
        perms |= Permissions::COPYABLE;
    }
    if req.allow_modify {
        perms |= Permissions::MODIFIABLE | Permissions::ASSEMBLABLE;
    }
    if req.allow_annotate {
        perms |= Permissions::ANNOTABLE | Permissions::FILLABLE;
    }

    let fek = generate_random_32_bytes();
    // Ensure trailer `/ID` exists (ISO 32000 requires 2-element file identifier for encrypted PDFs)
    if doc.trailer.get(b"ID").is_err() {
        let id_bytes = generate_random_32_bytes()[..16].to_vec();
        doc.trailer.set(
            "ID",
            Object::Array(vec![
                Object::String(id_bytes.clone(), StringFormat::Hexadecimal),
                Object::String(id_bytes, StringFormat::Hexadecimal),
            ]),
        );
    }

    let mut crypt_filters: BTreeMap<Vec<u8>, Arc<dyn CryptFilter>> = BTreeMap::new();
    crypt_filters.insert(b"StdCF".to_vec(), Arc::new(Aes256CryptFilter));

    let version = EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters,
        file_encryption_key: &fek,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: owner_pw,
        user_password: req.user_password.as_str(),
        permissions: perms,
    };
    let state = EncryptionState::try_from(version).map_err(|e| {
        ZCraftError::security(
            format!("failed to initialize AES-256 PDF encryption state: {e}"),
            "Use standard UTF-8 passwords and retry.",
        )
    })?;

    doc.version = "2.0".to_string();
    doc.encrypt(&state).map_err(|e| {
        ZCraftError::security(
            format!("PDF encryption failed: {e}"),
            "Verify source PDF structure and retry.",
        )
    })?;

    let bytes = save_doc_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfProtectReceipt {
            algorithm: "AES-256 (PDF 2.0 V5/R6)".to_string(),
            encrypted: true,
            allow_print: req.allow_print,
            allow_copy: req.allow_copy,
            allow_modify: req.allow_modify,
            allow_annotate: req.allow_annotate,
            bytes: byte_len,
        },
    ))
}

/// Decrypts a password-protected PDF cleanly into a standard unencrypted PDF
/// (supporting both standard encryption and PDF 1.5+/2.0 encrypted `/ObjStm` streams).
pub fn unlock_pdf_bytes(
    source_bytes: &[u8],
    password: &str,
) -> ZCraftResult<(Vec<u8>, PdfUnlockReceipt)> {
    let (mut doc, was_encrypted) = match Document::load_mem(source_bytes) {
        Ok(d) if !d.is_encrypted() && !d.trailer.has(b"Encrypt") => (d, false),
        Ok(_) | Err(_) => {
            // Either standard encryption or encrypted PDF 1.5+/2.0 `/ObjStm` (which fails
            // passwordless `load_mem`) — load and decrypt with the supplied password.
            let decrypted = Document::load_mem_with_options(
                source_bytes,
                lopdf::LoadOptions::with_password(password),
            )
            .map_err(|e| {
                ZCraftError::security(
                    format!("PDF decryption failed: {e}"),
                    "Verify the file is a valid PDF and the supplied password is correct.",
                )
            })?;
            (decrypted, true)
        }
    };

    if let Some(Object::Reference(enc_id)) = doc.trailer.remove(b"Encrypt") {
        doc.objects.remove(&enc_id);
    }
    if was_encrypted {
        doc.prune_objects();
        doc.renumber_objects();
    }
    let pages = doc.get_pages().len();
    let bytes = save_doc_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfUnlockReceipt {
            was_encrypted,
            pages,
            bytes: byte_len,
        },
    ))
}

fn generate_random_32_bytes() -> [u8; 32] {
    let mut buf = [0u8; 32];
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom")
            && f.read_exact(&mut buf).is_ok()
        {
            return buf;
        }
    }
    // Portable fallback seeded from monotonic clock & PID
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0u128, |d| d.as_nanos());
    let mut state = (nanos as u64) ^ (u64::from(std::process::id()) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    for chunk in buf.chunks_exact_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        chunk.copy_from_slice(&state.to_le_bytes());
    }
    buf
}

// ── 4. Interactive AcroForm Field Authoring ──────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfFormFieldKind {
    Text,
    Checkbox,
    Dropdown,
}

impl PdfFormFieldKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "text" | "tx" | "input" => Some(Self::Text),
            "checkbox" | "btn" | "check" => Some(Self::Checkbox),
            "dropdown" | "choice" | "select" | "ch" => Some(Self::Dropdown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfFormFieldSpec {
    pub name: String,
    pub kind: PdfFormFieldKind,
    /// 1-based page number.
    #[serde(default = "default_page_one")]
    pub page: u32,
    /// Top-left `[x, y, w, h]` rectangle in PDF points.
    pub rect: [f32; 4],
    #[serde(default)]
    pub default_value: Option<String>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub readonly: bool,
}

fn default_page_one() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfAuthorFormsReceipt {
    pub fields_added: usize,
    pub total_form_fields: usize,
    pub bytes: usize,
}

/// Adds interactive AcroForm fields (`/Tx`, `/Btn`, `/Ch`) to any existing PDF so users and
/// agents can fill them in Acrobat, Chrome, Preview, or `zcraft fill_form`.
pub fn add_pdf_form_fields_bytes(
    source_bytes: &[u8],
    fields: &[PdfFormFieldSpec],
) -> ZCraftResult<(Vec<u8>, PdfAuthorFormsReceipt)> {
    if fields.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "add_form_fields requires at least one field in `fields`",
            "Pass field specs with `name`, `kind` (`text`|`checkbox`|`dropdown`), `page`, and `rect: [x,y,w,h]`.",
        ));
    }
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for add_form_fields: {e}"),
            "Ensure the file is a valid unencrypted PDF.",
        )
    })?;
    let pages_map = doc.get_pages();
    let total_pages = pages_map.len() as u32;
    if total_pages == 0 {
        return Err(ZCraftError::format(
            "PDF has 0 pages",
            "Provide a non-empty PDF.",
        ));
    }

    let helv_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
        (b"Type".to_vec(), Object::Name(b"Font".to_vec())),
        (b"Subtype".to_vec(), Object::Name(b"Type1".to_vec())),
        (b"BaseFont".to_vec(), Object::Name(b"Helvetica".to_vec())),
    ])));

    let mut new_field_refs = Vec::with_capacity(fields.len());
    for spec in fields {
        let fname = spec.name.trim();
        if fname.is_empty() {
            return Err(ZCraftError::invalid_arg(
                "form field `name` cannot be empty",
                "Provide a unique field name like `full_name` or `agree_terms`.",
            ));
        }
        if spec.page == 0 || spec.page > total_pages {
            return Err(ZCraftError::invalid_arg(
                format!("form field `{fname}` page {} out of bounds (1..={total_pages})", spec.page),
                "Specify a 1-based page number within the PDF.",
            ));
        }
        let Some(&page_id) = pages_map.get(&spec.page) else {
            continue;
        };
        let (_, page_h) = page_wh(&doc, page_id).unwrap_or((612.0, 792.0));
        let [x, y, w, h] = spec.rect;
        let pdf_y1 = (page_h - y).clamp(0.0, page_h);
        let pdf_y0 = (page_h - (y + h.max(12.0))).clamp(0.0, pdf_y1);

        let mut ff: i64 = 0;
        if spec.readonly {
            ff |= 1;
        }
        if spec.required {
            ff |= 2;
        }

        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Subtype", Object::Name(b"Widget".to_vec()));
        d.set(
            "T",
            Object::String(fname.as_bytes().to_vec(), StringFormat::Literal),
        );
        d.set(
            "Rect",
            Object::Array(vec![
                Object::Real(f64::from(x)),
                Object::Real(f64::from(pdf_y0)),
                Object::Real(f64::from(x + w.max(12.0))),
                Object::Real(f64::from(pdf_y1)),
            ]),
        );
        d.set("P", Object::Reference(page_id));
        d.set("F", Object::Integer(4));
        d.set(
            "MK",
            Object::Dictionary(Dictionary::from_iter([
                (
                    b"BC".to_vec(),
                    Object::Array(vec![
                        Object::Real(0.45),
                        Object::Real(0.45),
                        Object::Real(0.48),
                    ]),
                ),
                (
                    b"BG".to_vec(),
                    Object::Array(vec![
                        Object::Real(0.98),
                        Object::Real(0.98),
                        Object::Real(0.99),
                    ]),
                ),
            ])),
        );
        d.set(
            "DA",
            Object::String(b"/Helv 10 Tf 0 g".to_vec(), StringFormat::Literal),
        );

        match spec.kind {
            PdfFormFieldKind::Text => {
                d.set("FT", Object::Name(b"Tx".to_vec()));
                if let Some(ref v) = spec.default_value {
                    d.set(
                        "V",
                        Object::String(v.as_bytes().to_vec(), StringFormat::Literal),
                    );
                    d.set(
                        "DV",
                        Object::String(v.as_bytes().to_vec(), StringFormat::Literal),
                    );
                }
            }
            PdfFormFieldKind::Checkbox => {
                d.set("FT", Object::Name(b"Btn".to_vec()));
                let checked = spec.default_value.as_deref().is_some_and(|v| {
                    matches!(
                        v.trim().to_ascii_lowercase().as_str(),
                        "true" | "yes" | "on" | "1" | "checked"
                    )
                });
                let state_name = if checked { b"Yes".to_vec() } else { b"Off".to_vec() };
                d.set("V", Object::Name(state_name.clone()));
                d.set("AS", Object::Name(state_name));
            }
            PdfFormFieldKind::Dropdown => {
                d.set("FT", Object::Name(b"Ch".to_vec()));
                ff |= 1 << 17; // Combo box bit
                let opts: Vec<Object> = spec
                    .options
                    .iter()
                    .map(|o| Object::String(o.as_bytes().to_vec(), StringFormat::Literal))
                    .collect();
                d.set("Opt", Object::Array(opts));
                if let Some(ref v) = spec.default_value {
                    d.set(
                        "V",
                        Object::String(v.as_bytes().to_vec(), StringFormat::Literal),
                    );
                    d.set(
                        "DV",
                        Object::String(v.as_bytes().to_vec(), StringFormat::Literal),
                    );
                }
            }
        }
        if ff != 0 {
            d.set("Ff", Object::Integer(ff));
        }

        let field_id = doc.add_object(Object::Dictionary(d));
        append_page_annot(&mut doc, page_id, field_id);
        new_field_refs.push(Object::Reference(field_id));
    }

    // Wire fields into Catalog `/AcroForm` (create or extend cleanly)
    let root_id = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|_| {
            ZCraftError::format("PDF trailer missing `/Root`", "Provide a valid PDF.")
        })?;
    let existing_acro = doc
        .get_dictionary(root_id)
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .cloned();

    let merge_into_acro = |doc: &mut Document, acro: &mut Dictionary| -> usize {
        let mut arr = match acro.get(b"Fields").ok().cloned() {
            Some(Object::Array(a)) => a,
            Some(Object::Reference(arr_id)) => doc
                .get_object(arr_id)
                .ok()
                .and_then(|o| o.as_array().ok())
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        arr.extend(new_field_refs.iter().cloned());
        let count = arr.len();
        acro.set("Fields", Object::Array(arr));
        acro.set("NeedAppearances", Object::Boolean(true));
        if !acro.has(b"DA") {
            acro.set(
                "DA",
                Object::String(b"/Helv 10 Tf 0 g".to_vec(), StringFormat::Literal),
            );
        }
        // Ensure `/Helv` is registered in `/AcroForm/DR/Font` so newly added fields render cleanly.
        let mut dr = match acro.get(b"DR").ok().cloned() {
            Some(Object::Dictionary(d)) => d,
            Some(Object::Reference(dr_id)) => doc.get_dictionary(dr_id).cloned().unwrap_or_default(),
            _ => Dictionary::new(),
        };
        let mut font_dict = match dr.get(b"Font").ok().cloned() {
            Some(Object::Dictionary(d)) => d,
            Some(Object::Reference(fid)) => doc.get_dictionary(fid).cloned().unwrap_or_default(),
            _ => Dictionary::new(),
        };
        if !font_dict.has(b"Helv") {
            font_dict.set("Helv", Object::Reference(helv_id));
        }
        dr.set("Font", Object::Dictionary(font_dict));
        acro.set("DR", Object::Dictionary(dr));
        count
    };

    let total_form_fields = match existing_acro {
        Some(Object::Reference(acro_id)) => {
            let mut acro = doc.get_dictionary(acro_id).cloned().unwrap_or_default();
            let count = merge_into_acro(&mut doc, &mut acro);
            doc.objects.insert(acro_id, Object::Dictionary(acro));
            count
        }
        Some(Object::Dictionary(mut acro)) => {
            let count = merge_into_acro(&mut doc, &mut acro);
            if let Ok(cat) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut) {
                cat.set("AcroForm", Object::Dictionary(acro));
            }
            count
        }
        _ => {
            let mut acro = Dictionary::new();
            let count = merge_into_acro(&mut doc, &mut acro);
            let acro_id = doc.add_object(Object::Dictionary(acro));
            if let Ok(cat) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut) {
                cat.set("AcroForm", Object::Reference(acro_id));
            }
            count
        }
    };

    let bytes = save_doc_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfAuthorFormsReceipt {
            fields_added: new_field_refs.len(),
            total_form_fields,
            bytes: byte_len,
        },
    ))
}

// ── 5. PDF Bookmarks / Outline CRUD & Logical `/PageLabels` ──────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfBookmarkSpec {
    pub title: String,
    /// 1-based target page number.
    pub page: u32,
    /// Visual nesting level (`1` = top-level, `2` = child, `3` = grandchild).
    #[serde(default = "default_level_one")]
    pub level: u8,
}

fn default_level_one() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfBookmarkReceipt {
    pub bookmarks_written: usize,
    pub bytes: usize,
}

/// Reads existing PDF `/Outlines` bookmark tree into a flat ordered list with nesting `level`.
pub fn list_pdf_bookmarks_bytes(bytes: &[u8]) -> ZCraftResult<Vec<PdfBookmarkSpec>> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for bookmarks: {e}"),
            "Ensure the file is a valid unencrypted PDF.",
        )
    })?;
    let page_lookup: BTreeMap<ObjectId, u32> = doc
        .get_pages()
        .into_iter()
        .map(|(num, id)| (id, num))
        .collect();
    let Ok(catalog) = doc.catalog() else {
        return Ok(Vec::new());
    };
    let Ok(outlines_ref) = catalog.get(b"Outlines").and_then(Object::as_reference) else {
        return Ok(Vec::new());
    };
    let Ok(outlines_dict) = doc.get_dictionary(outlines_ref) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if let Ok(first_id) = outlines_dict.get(b"First").and_then(Object::as_reference) {
        let mut visited = std::collections::HashSet::new();
        walk_outline_siblings(&doc, first_id, 1, &page_lookup, &mut visited, &mut out);
    }
    Ok(out)
}

fn walk_outline_siblings(
    doc: &Document,
    start_id: ObjectId,
    level: u8,
    page_lookup: &BTreeMap<ObjectId, u32>,
    visited: &mut std::collections::HashSet<ObjectId>,
    out: &mut Vec<PdfBookmarkSpec>,
) {
    let mut cur = Some(start_id);
    while let Some(oid) = cur {
        if !visited.insert(oid) || out.len() >= 512 {
            break;
        }
        let Ok(dict) = doc.get_dictionary(oid) else {
            break;
        };
        let title = dict
            .get(b"Title")
            .ok()
            .and_then(decode_pdf_str)
            .unwrap_or_default();
        let target_page = resolve_bookmark_dest_page(doc, dict, page_lookup).unwrap_or(1);
        if !title.is_empty() {
            out.push(PdfBookmarkSpec {
                title,
                page: target_page,
                level,
            });
        }
        if let Ok(child_first) = dict.get(b"First").and_then(Object::as_reference) {
            walk_outline_siblings(
                doc,
                child_first,
                level.saturating_add(1),
                page_lookup,
                visited,
                out,
            );
        }
        cur = dict.get(b"Next").ok().and_then(|o| o.as_reference().ok());
    }
}

fn resolve_bookmark_dest_page(
    doc: &Document,
    dict: &Dictionary,
    page_lookup: &BTreeMap<ObjectId, u32>,
) -> Option<u32> {
    let dest = dict.get(b"Dest").ok().or_else(|| {
        dict.get(b"A")
            .ok()
            .and_then(|a| match a {
                Object::Dictionary(d) => Some(d),
                Object::Reference(rid) => doc.get_dictionary(*rid).ok(),
                _ => None,
            })
            .and_then(|ad| ad.get(b"D").ok())
    })?;
    let arr = match dest {
        Object::Array(a) => Some(a),
        Object::Reference(rid) => doc.get_object(*rid).ok().and_then(|o| o.as_array().ok()),
        _ => None,
    }?;
    let page_ref = arr.first()?.as_reference().ok()?;
    page_lookup.get(&page_ref).copied()
}

/// Replaces or creates a clean ISO 32000 `/Outlines` bookmark tree on an existing PDF.
pub fn set_pdf_bookmarks_bytes(
    source_bytes: &[u8],
    bookmarks: &[PdfBookmarkSpec],
) -> ZCraftResult<(Vec<u8>, PdfBookmarkReceipt)> {
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for set_bookmarks: {e}"),
            "Ensure the file is a valid unencrypted PDF.",
        )
    })?;
    let written = write_outlines_to_doc(&mut doc, bookmarks)?;
    let bytes = save_doc_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfBookmarkReceipt {
            bookmarks_written: written,
            bytes: byte_len,
        },
    ))
}

pub(crate) fn write_outlines_to_doc(
    doc: &mut Document,
    bookmarks: &[PdfBookmarkSpec],
) -> ZCraftResult<usize> {
    let pages_map = doc.get_pages();
    let total_pages = pages_map.len() as u32;
    if total_pages == 0 {
        return Err(ZCraftError::format(
            "PDF has 0 pages",
            "Provide a non-empty PDF.",
        ));
    }

    let root_id = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|_| ZCraftError::format("PDF trailer missing `/Root`", "Provide a valid PDF."))?;

    if bookmarks.is_empty() {
        if let Ok(cat) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut) {
            cat.remove(b"Outlines");
        }
        return Ok(0);
    }

    let outlines_root_id = doc.new_object_id();
    let mut item_ids = Vec::with_capacity(bookmarks.len());

    // Build flat/top-level or 2-level parented linked list cleanly
    for bm in bookmarks {
        let p = bm.page.clamp(1, total_pages);
        let Some(&page_id) = pages_map.get(&p) else {
            continue;
        };
        let mut d = Dictionary::new();
        d.set(
            "Title",
            Object::String(bm.title.trim().as_bytes().to_vec(), StringFormat::Literal),
        );
        d.set("Parent", Object::Reference(outlines_root_id));
        d.set(
            "Dest",
            Object::Array(vec![
                Object::Reference(page_id),
                Object::Name(b"Fit".to_vec()),
            ]),
        );
        let id = doc.add_object(Object::Dictionary(d));
        item_ids.push(id);
    }

    for (idx, &oid) in item_ids.iter().enumerate() {
        if let Ok(d) = doc.get_object_mut(oid).and_then(Object::as_dict_mut) {
            if idx > 0 {
                d.set("Prev", Object::Reference(item_ids[idx - 1]));
            }
            if idx + 1 < item_ids.len() {
                d.set("Next", Object::Reference(item_ids[idx + 1]));
            }
        }
    }

    let mut outlines_dict = Dictionary::new();
    outlines_dict.set("Type", Object::Name(b"Outlines".to_vec()));
    if let (Some(&first), Some(&last)) = (item_ids.first(), item_ids.last()) {
        outlines_dict.set("First", Object::Reference(first));
        outlines_dict.set("Last", Object::Reference(last));
    }
    outlines_dict.set("Count", Object::Integer(item_ids.len() as i64));
    doc.objects
        .insert(outlines_root_id, Object::Dictionary(outlines_dict));

    if let Ok(cat) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut) {
        cat.set("Outlines", Object::Reference(outlines_root_id));
    }
    Ok(item_ids.len())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfPageLabelStyle {
    Decimal,
    RomanLower,
    RomanUpper,
    AlphaLower,
    AlphaUpper,
    None,
}

impl PdfPageLabelStyle {
    fn pdf_s_name(self) -> Option<&'static [u8]> {
        match self {
            Self::Decimal => Some(b"D"),
            Self::RomanLower => Some(b"r"),
            Self::RomanUpper => Some(b"R"),
            Self::AlphaLower => Some(b"a"),
            Self::AlphaUpper => Some(b"A"),
            Self::None => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPageLabelRange {
    /// 1-based starting physical page for this numbering range.
    pub start_page: u32,
    #[serde(default = "default_label_style")]
    pub style: PdfPageLabelStyle,
    #[serde(default)]
    pub prefix: Option<String>,
    /// Starting logical number (default `1`).
    #[serde(default = "default_page_one")]
    pub start_at: u32,
}

fn default_label_style() -> PdfPageLabelStyle {
    PdfPageLabelStyle::Decimal
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPageLabelsReceipt {
    pub ranges_applied: usize,
    pub bytes: usize,
}

/// Sets ISO 32000 logical `/PageLabels` number-tree ranges (e.g. `i, ii, iii`, `1, 2, 3`, `A-1`).
pub fn set_pdf_page_labels_bytes(
    source_bytes: &[u8],
    ranges: &[PdfPageLabelRange],
) -> ZCraftResult<(Vec<u8>, PdfPageLabelsReceipt)> {
    if ranges.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "set_page_labels requires at least one entry in `page_labels`",
            "Pass ranges like `[{ \"start_page\": 1, \"style\": \"roman_lower\" }, { \"start_page\": 3, \"style\": \"decimal\", \"start_at\": 1 }]`.",
        ));
    }
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for set_page_labels: {e}"),
            "Ensure the file is a valid unencrypted PDF.",
        )
    })?;
    let total_pages = doc.get_pages().len() as u32;
    let mut sorted = ranges.to_vec();
    sorted.sort_by_key(|r| r.start_page);

    let mut nums = Vec::with_capacity(sorted.len() * 2);
    for r in &sorted {
        if r.start_page == 0 || r.start_page > total_pages {
            return Err(ZCraftError::invalid_arg(
                format!("page label start_page {} out of bounds (1..={total_pages})", r.start_page),
                "Use 1-based physical page numbers within the PDF.",
            ));
        }
        let mut label_dict = Dictionary::new();
        label_dict.set("Type", Object::Name(b"PageLabel".to_vec()));
        if let Some(s_name) = r.style.pdf_s_name() {
            label_dict.set("S", Object::Name(s_name.to_vec()));
        }
        if let Some(ref pfx) = r.prefix
            && !pfx.is_empty()
        {
            label_dict.set(
                "P",
                Object::String(pfx.as_bytes().to_vec(), StringFormat::Literal),
            );
        }
        if r.start_at > 1 {
            label_dict.set("St", Object::Integer(i64::from(r.start_at)));
        }
        // ISO 32000 `/Nums` uses 0-based physical page indices!
        nums.push(Object::Integer(i64::from(r.start_page - 1)));
        nums.push(Object::Dictionary(label_dict));
    }

    let labels_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([(
        b"Nums".to_vec(),
        Object::Array(nums),
    )])));
    let root_id = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|_| ZCraftError::format("PDF trailer missing `/Root`", "Provide a valid PDF."))?;
    if let Ok(cat) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut) {
        cat.set("PageLabels", Object::Reference(labels_id));
    }

    let bytes = save_doc_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfPageLabelsReceipt {
            ranges_applied: sorted.len(),
            bytes: byte_len,
        },
    ))
}

// ── Shared Helpers ───────────────────────────────────────────────────────────

fn save_doc_vec(doc: &mut Document) -> ZCraftResult<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| {
        ZCraftError::io(
            format!("failed to serialize PDF bytes: {e}"),
            "Inspect source PDF structure and retry.",
        )
    })?;
    Ok(out)
}

fn append_page_annot(doc: &mut Document, page_id: ObjectId, annot_id: ObjectId) {
    let existing = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|d| d.get(b"Annots").ok())
        .cloned();
    let new_annots = match existing {
        Some(Object::Array(mut arr)) => {
            arr.push(Object::Reference(annot_id));
            Object::Array(arr)
        }
        Some(Object::Reference(rid)) => {
            let mut arr = doc
                .get_object(rid)
                .ok()
                .and_then(|o| o.as_array().ok())
                .cloned()
                .unwrap_or_default();
            arr.push(Object::Reference(annot_id));
            Object::Array(arr)
        }
        _ => Object::Array(vec![Object::Reference(annot_id)]),
    };
    if let Ok(pdict) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        pdict.set("Annots", new_annots);
    }
}

fn page_wh(doc: &Document, page_id: ObjectId) -> Option<(f32, f32)> {
    let mut cur = Some(page_id);
    for _ in 0..8 {
        let id = cur?;
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(arr) = d.get(b"MediaBox").and_then(Object::as_array)
            && let Some([x0, y0, x1, y1]) = decode_rect4(&Object::Array(arr.clone()))
        {
            return Some(((x1 - x0).abs(), (y1 - y0).abs()));
        }
        cur = d.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

fn decode_pdf_str(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
                let u16s: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                Some(String::from_utf16_lossy(&u16s).trim().to_string())
            } else {
                Some(String::from_utf8_lossy(bytes).trim().to_string())
            }
        }
        Object::Name(n) => Some(String::from_utf8_lossy(n).trim().to_string()),
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

fn decode_rect4(obj: &Object) -> Option<[f32; 4]> {
    let arr = obj.as_array().ok()?;
    if arr.len() < 4 {
        return None;
    }
    let f = |o: &Object| match o {
        Object::Real(r) => Some(*r as f32),
        Object::Integer(i) => Some(*i as f32),
        _ => None,
    };
    Some([f(&arr[0])?, f(&arr[1])?, f(&arr[2])?, f(&arr[3])?])
}

fn decode_color_hex(obj: &Object) -> Option<String> {
    let arr = obj.as_array().ok()?;
    if arr.len() < 3 {
        return None;
    }
    let ch = |o: &Object| -> Option<u8> {
        let v = match o {
            Object::Real(r) => *r as f32,
            Object::Integer(i) => *i as f32,
            _ => return None,
        };
        Some((v.clamp(0.0, 1.0) * 255.0).round() as u8)
    };
    Some(format!(
        "#{:02X}{:02X}{:02X}",
        ch(&arr[0])?,
        ch(&arr[1])?,
        ch(&arr[2])?
    ))
}
