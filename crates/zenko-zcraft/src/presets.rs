//! Declarative ZCraft Professional Template Catalog & Recommender Engine (PDF, DOCX, PPTX).
//!
//! Engineering invariants:
//! - Zero hardcoded binary blobs: every template is a pure declarative blueprint compiling into
//!   `PdfCreateSpec`, `DocxCreateSpec`, or `PptxCreateSpec` and inheriting any 60/30/10 `DocumentTheme`
//!   (defaulting to Zenko's canonical `DEFAULT_PRINT_THEME_ID` / `DEFAULT_DECK_THEME_ID`).
//! - Zero `if/else` dispatch ladders: catalog lookup & execution use declarative tables and
//!   function-pointer dispatch (`TemplateBlueprint`).
//! - Zero regex, zero `.unwrap()` / `.expect()` / `panic!()`.

use crate::charts::{ChartKind, ChartSeries, ChartSpec};
use crate::constants::{
    DEFAULT_DECK_THEME_ID, DEFAULT_PRINT_THEME_ID, DOCUMENT_THEMES, ZCRAFT_TEMPLATE_FORMATS,
    resolve_theme,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{CellAlign, TaskItem, ZCraftBlock};
use crate::pdf::PdfCreateSpec;
use crate::slides::{
    PptxCreateSpec, SlideAnimationKind, SlideDiagramItem, SlideDiagramKind, SlideDiagramSpec,
    SlideLayoutKind, SlideMetric, SlideSpec, SlideTableSpec, SlideTransitionKind,
};
use crate::word::DocxCreateSpec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Target output format for declarative template compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateFormat {
    Pdf,
    Docx,
    Pptx,
}

impl TemplateFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "docx" | "doc" | "word" => Some(Self::Docx),
            "pptx" | "ppt" | "slides" | "deck" => Some(Self::Pptx),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Pptx => "pptx",
        }
    }
}

/// Declarative schema hint for one data field accepted by a template.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct TemplateFieldSpec {
    pub key: &'static str,
    pub kind: &'static str,
    pub required: bool,
    pub description: &'static str,
}

/// Shared structured document blueprint compiled cleanly into EITHER `PdfCreateSpec` OR `DocxCreateSpec`.
#[derive(Debug, Clone, Default)]
pub struct DocumentBlueprint {
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub page_size: String,
    pub cover_page: bool,
    pub toc: bool,
    pub page_numbers: bool,
    pub blocks: Vec<ZCraftBlock>,
}

type DocBuilderFn = fn(&FieldBag<'_>) -> DocumentBlueprint;
type DeckBuilderFn = fn(&FieldBag<'_>) -> PptxCreateSpec;
type SampleDataFn = fn() -> Value;

/// Function-pointer blueprint dispatch (zero `if/else` ladders!).
#[derive(Clone, Copy)]
pub enum TemplateBlueprint {
    Document(DocBuilderFn),
    Deck(DeckBuilderFn),
}

/// Single declarative entry in `ZCRAFT_TEMPLATE_CATALOG`.
pub struct ZCraftTemplateDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub formats: &'static [TemplateFormat],
    pub default_theme_id: &'static str,
    pub description: &'static str,
    pub keywords: &'static [&'static str],
    pub fields: &'static [TemplateFieldSpec],
    pub sample_data: SampleDataFn,
    pub blueprint: TemplateBlueprint,
}

/// Serializable metadata view of a built-in template exposed to Agent tools, CLI, and WebUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftTemplateInfo {
    pub id: String,
    pub label: String,
    pub category: String,
    pub formats: Vec<String>,
    pub default_theme: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub fields: Vec<TemplateFieldInfo>,
    pub sample_data: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_score: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateFieldInfo {
    pub key: String,
    pub kind: String,
    pub required: bool,
    pub description: String,
}

/// Serializable descriptor of a selectable 60/30/10 ZCraft document theme.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftThemeInfo {
    pub id: String,
    pub label: String,
    pub is_default_print: bool,
    pub is_default_deck: bool,
    pub page_bg_hex: String,
    pub surface_hex: String,
    pub ink_hex: String,
    pub accent_hex: String,
}

impl ZCraftTemplateDescriptor {
    pub fn supports(&self, fmt: TemplateFormat) -> bool {
        self.formats.contains(&fmt)
    }

    pub fn to_info(&self, score: Option<u32>) -> ZCraftTemplateInfo {
        ZCraftTemplateInfo {
            id: self.id.to_string(),
            label: self.label.to_string(),
            category: self.category.to_string(),
            formats: self.formats.iter().map(|f| f.as_str().to_string()).collect(),
            default_theme: self.default_theme_id.to_string(),
            description: self.description.to_string(),
            keywords: self.keywords.iter().map(|k| (*k).to_string()).collect(),
            fields: self
                .fields
                .iter()
                .map(|f| TemplateFieldInfo {
                    key: f.key.to_string(),
                    kind: f.kind.to_string(),
                    required: f.required,
                    description: f.description.to_string(),
                })
                .collect(),
            sample_data: (self.sample_data)(),
            match_score: score,
        }
    }
}

/// Returns all registered 60/30/10 document themes with hex previews for WebUI/CLI/Agent selection.
pub fn list_zcraft_themes() -> Vec<ZCraftThemeInfo> {
    DOCUMENT_THEMES
        .iter()
        .map(|t| ZCraftThemeInfo {
            id: t.id.to_string(),
            label: t.label.to_string(),
            is_default_print: t.id == DEFAULT_PRINT_THEME_ID,
            is_default_deck: t.id == DEFAULT_DECK_THEME_ID,
            page_bg_hex: format!("#{}", t.page_bg.to_hex()),
            surface_hex: format!("#{}", t.surface.to_hex()),
            ink_hex: format!("#{}", t.ink_primary.to_hex()),
            accent_hex: format!("#{}", t.accent.to_hex()),
        })
        .collect()
}

/// Looks up a built-in template descriptor deterministically by ID (case-insensitive, `-` / `_` normalized).
pub fn find_template(id: &str) -> Option<&'static ZCraftTemplateDescriptor> {
    let norm = normalize_template_id(id);
    ZCRAFT_TEMPLATE_CATALOG
        .iter()
        .find(|t| t.id == norm)
}

/// Lists built-in templates filtered by optional format (`pdf` | `docx` | `pptx`), optionally ranked
/// by deterministic token-intersection relevance scoring against `query` (zero regex, zero `if/else` ladders).
pub fn list_templates(
    format_filter: Option<TemplateFormat>,
    query: Option<&str>,
) -> Vec<ZCraftTemplateInfo> {
    let query_tokens = query
        .map(tokenize_ascii)
        .filter(|toks| !toks.is_empty());

    let mut scored: Vec<(u32, usize, &'static ZCraftTemplateDescriptor)> = ZCRAFT_TEMPLATE_CATALOG
        .iter()
        .enumerate()
        .filter(|(_, desc)| format_filter.is_none_or(|f| desc.supports(f)))
        .map(|(idx, desc)| {
            let score = match query_tokens.as_ref() {
                Some(q_toks) => score_template_match(desc, q_toks, format_filter),
                None => 0,
            };
            (score, idx, desc)
        })
        .collect();

    if query_tokens.is_some() {
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    }

    scored
        .into_iter()
        .map(|(score, _, desc)| desc.to_info(query_tokens.as_ref().map(|_| score)))
        .collect()
}

/// Deterministically recommends the highest-scoring built-in template(s) for an orchestrator or user query.
pub fn recommend_templates(
    query: &str,
    format_filter: Option<TemplateFormat>,
    limit: usize,
) -> Vec<ZCraftTemplateInfo> {
    list_templates(format_filter, Some(query))
        .into_iter()
        .filter(|info| info.match_score.unwrap_or(0) > 0)
        .take(limit.max(1))
        .collect()
}

/// Compiles a built-in template into a complete `PdfCreateSpec`, applying Zenko's canonical 60/30/10
/// theme by default and cleanly merging any caller overrides.
pub fn compile_pdf_from_template(
    template_id: &str,
    data: Option<&Value>,
    overrides: PdfCreateSpec,
) -> ZCraftResult<PdfCreateSpec> {
    let desc = resolve_template_for_format(template_id, TemplateFormat::Pdf)?;
    let TemplateBlueprint::Document(builder) = desc.blueprint else {
        return Err(ZCraftError::invalid_arg(
            format!("template `{template_id}` is a presentation deck, not a PDF/DOCX document"),
            "Use `create_pptx` for presentation templates or pick a PDF/DOCX template via `list_templates`.",
        ));
    };
    let sample = (desc.sample_data)();
    let bag = FieldBag::new(data, &sample);
    let bp = builder(&bag);

    let theme_id = overrides
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| resolve_theme(Some(t)).id.to_string())
        .unwrap_or_else(|| desc.default_theme_id.to_string());

    let mut blocks = bp.blocks;
    blocks.extend(overrides.blocks);

    Ok(PdfCreateSpec {
        title: overrides.title.or(Some(bp.title)),
        subtitle: overrides.subtitle.or(bp.subtitle),
        author: overrides.author.or(bp.author),
        subject: overrides.subject.or(bp.subject),
        header_text: overrides.header_text.or(bp.header_text),
        footer_text: overrides.footer_text.or(bp.footer_text),
        theme: Some(theme_id),
        page_size: overrides.page_size.or(Some(bp.page_size)),
        orientation: overrides.orientation,
        margin_pt: overrides.margin_pt,
        margins: overrides.margins,
        page_numbers: overrides.page_numbers && bp.page_numbers,
        toc: overrides.toc || bp.toc,
        cover_page: overrides.cover_page || bp.cover_page,
        watermark: overrides.watermark,
        conformance: overrides.conformance,
        markdown: overrides.markdown,
        blocks,
        variables: overrides.variables,
        embedded_media: overrides.embedded_media,
    })
}

/// Compiles a built-in template into a complete `DocxCreateSpec`, applying Zenko's canonical 60/30/10
/// theme by default and cleanly merging any caller overrides.
pub fn compile_docx_from_template(
    template_id: &str,
    data: Option<&Value>,
    overrides: DocxCreateSpec,
) -> ZCraftResult<DocxCreateSpec> {
    let desc = resolve_template_for_format(template_id, TemplateFormat::Docx)?;
    let TemplateBlueprint::Document(builder) = desc.blueprint else {
        return Err(ZCraftError::invalid_arg(
            format!("template `{template_id}` is a presentation deck, not a Word document"),
            "Use `create_pptx` for presentation templates or pick a DOCX template via `list_templates`.",
        ));
    };
    let sample = (desc.sample_data)();
    let bag = FieldBag::new(data, &sample);
    let bp = builder(&bag);

    let theme_id = overrides
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| resolve_theme(Some(t)).id.to_string())
        .unwrap_or_else(|| desc.default_theme_id.to_string());

    let mut blocks = bp.blocks;
    blocks.extend(overrides.blocks);

    Ok(DocxCreateSpec {
        title: overrides.title.or(Some(bp.title)),
        subtitle: overrides.subtitle.or(bp.subtitle),
        author: overrides.author.or(bp.author),
        subject: overrides.subject.or(bp.subject),
        header_text: overrides.header_text.or(bp.header_text),
        theme: Some(theme_id),
        page_size: overrides.page_size.or(Some(bp.page_size)),
        page_numbers: overrides.page_numbers && bp.page_numbers,
        toc: overrides.toc || bp.toc,
        markdown: overrides.markdown,
        blocks,
        variables: overrides.variables,
    })
}

/// Compiles a built-in deck template into a complete `PptxCreateSpec`, applying Zenko's canonical
/// 60/30/10 deck theme (`obsidian_vermilion`) by default and cleanly merging caller overrides.
pub fn compile_pptx_from_template(
    template_id: &str,
    data: Option<&Value>,
    overrides: PptxCreateSpec,
) -> ZCraftResult<PptxCreateSpec> {
    let desc = resolve_template_for_format(template_id, TemplateFormat::Pptx)?;
    let TemplateBlueprint::Deck(builder) = desc.blueprint else {
        return Err(ZCraftError::invalid_arg(
            format!("template `{template_id}` is a PDF/DOCX document template, not a PPTX deck"),
            "Use `create_pdf` / `create_docx` for document templates or pick a PPTX template via `list_templates`.",
        ));
    };
    let sample = (desc.sample_data)();
    let bag = FieldBag::new(data, &sample);
    let mut spec = builder(&bag);

    let theme_id = overrides
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| resolve_theme(Some(t)).id.to_string())
        .unwrap_or_else(|| desc.default_theme_id.to_string());

    spec.theme = Some(theme_id);
    if overrides.title.is_some() {
        spec.title = overrides.title;
    }
    if overrides.subtitle.is_some() {
        spec.subtitle = overrides.subtitle;
    }
    if overrides.author.is_some() {
        spec.author = overrides.author;
    }
    if overrides.aspect.is_some() {
        spec.aspect = overrides.aspect;
    }
    if overrides.default_transition.is_some() {
        spec.default_transition = overrides.default_transition;
    }
    if overrides.default_animation.is_some() {
        spec.default_animation = overrides.default_animation;
    }
    if overrides.variables.is_some() {
        spec.variables = overrides.variables;
    }
    if overrides.template_pptx.is_some() {
        spec.template_pptx = overrides.template_pptx;
    }
    spec.slide_numbers = overrides.slide_numbers;
    if !overrides.slides.is_empty() {
        spec.slides.extend(overrides.slides);
    }
    Ok(spec)
}

fn resolve_template_for_format(
    template_id: &str,
    fmt: TemplateFormat,
) -> ZCraftResult<&'static ZCraftTemplateDescriptor> {
    let desc = find_template(template_id).ok_or_else(|| {
        let valid: Vec<&str> = ZCRAFT_TEMPLATE_CATALOG
            .iter()
            .filter(|t| t.supports(fmt))
            .map(|t| t.id)
            .collect();
        ZCraftError::invalid_arg(
            format!("unknown ZCraft template `{template_id}`"),
            format!(
                "Available `{}` templates: {} (valid formats: {}).",
                fmt.as_str(),
                valid.join(", "),
                ZCRAFT_TEMPLATE_FORMATS.join(", ")
            ),
        )
    })?;
    if !desc.supports(fmt) {
        let supported: Vec<&str> = desc.formats.iter().map(|f| f.as_str()).collect();
        return Err(ZCraftError::invalid_arg(
            format!(
                "template `{}` supports [{}], not `{}`",
                desc.id,
                supported.join(", "),
                fmt.as_str()
            ),
            format!("Switch action to one of [{}].", supported.join(", ")),
        ));
    }
    Ok(desc)
}

// ── Deterministic Token-Intersection Template Scoring Algorithm ──────────────

fn normalize_template_id(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_")
}

fn tokenize_ascii(text: &str) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if cur.len() >= 2 {
            tokens.insert(std::mem::take(&mut cur));
        } else {
            cur.clear();
        }
    }
    if cur.len() >= 2 {
        tokens.insert(cur);
    }
    tokens
}

/// Pure weighted set-intersection scoring (exact ID > keyword > category/label > description prefix).
fn score_template_match(
    desc: &ZCraftTemplateDescriptor,
    query_tokens: &BTreeSet<String>,
    format_filter: Option<TemplateFormat>,
) -> u32 {
    let id_tokens = tokenize_ascii(desc.id);
    let label_tokens = tokenize_ascii(desc.label);
    let cat_tokens = tokenize_ascii(desc.category);
    let desc_tokens = tokenize_ascii(desc.description);
    let kw_tokens: BTreeSet<String> = desc
        .keywords
        .iter()
        .flat_map(|kw| tokenize_ascii(kw))
        .collect();

    let mut score = 0u32;
    for qt in query_tokens {
        if id_tokens.contains(qt) {
            score += 40;
        }
        if kw_tokens.contains(qt) {
            score += 25;
        }
        if cat_tokens.contains(qt) || label_tokens.contains(qt) {
            score += 18;
        }
        if desc_tokens.contains(qt) {
            score += 8;
        }
        // Prefix affinity for stems like `invoic`, `present`, `roadm`, `arch`
        if qt.len() >= 4
            && kw_tokens
                .iter()
                .chain(id_tokens.iter())
                .any(|t| t.starts_with(qt.as_str()) || qt.starts_with(t.as_str()))
        {
            score += 10;
        }
    }
    if score > 0 && format_filter.is_some_and(|f| desc.supports(f)) {
        score += 5;
    }
    score
}

// ── Zero-Panic Data-Driven Field Accessor (`FieldBag`) ───────────────────────

/// Safely reads typed JSON fields from caller `data`, falling back cleanly to the template's
/// canonical sample payload so templates never emit empty placeholders or panic.
pub struct FieldBag<'a> {
    primary: Option<&'a Value>,
    fallback: &'a Value,
}

impl<'a> FieldBag<'a> {
    fn new(primary: Option<&'a Value>, fallback: &'a Value) -> Self {
        Self { primary, fallback }
    }

    fn lookup(&self, key: &str) -> Option<&'a Value> {
        // Respect explicit `null` in caller data (allows omitting optional fields like `payment_url`
        // without leaking sample data), falling back only when the key is absent.
        match self.primary.and_then(|v| v.get(key)) {
            Some(Value::Null) => None,
            Some(val) => Some(val),
            None => self.fallback.get(key).filter(|v| !v.is_null()),
        }
    }

    fn str_val(&self, key: &str, default: &str) -> String {
        self.lookup(key)
            .and_then(|v| match v {
                Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                Value::Number(n) => Some(n.to_string()),
                Value::Bool(b) => Some(b.to_string()),
                _ => None,
            })
            .unwrap_or_else(|| default.to_string())
    }

    fn opt_str(&self, key: &str) -> Option<String> {
        self.lookup(key).and_then(|v| match v {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    }

    fn str_list(&self, key: &str) -> Vec<String> {
        self.lookup(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| match v {
                        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                        Value::Number(n) => Some(n.to_string()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn pairs(&self, key: &str) -> Vec<(String, String)> {
        self.lookup(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| match v {
                        Value::Array(pair) if pair.len() >= 2 => Some((
                            value_to_string(&pair[0]),
                            value_to_string(&pair[1]),
                        )),
                        Value::Object(obj) => {
                            let k = obj
                                .get("label")
                                .or_else(|| obj.get("key"))
                                .or_else(|| obj.get("name"))
                                .map(value_to_string)?;
                            let val = obj
                                .get("value")
                                .or_else(|| obj.get("detail"))
                                .map(value_to_string)
                                .unwrap_or_default();
                            Some((k, val))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn rows(&self, key: &str) -> Vec<Vec<String>> {
        self.lookup(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|row| {
                        row.as_array()
                            .map(|cells| cells.iter().map(value_to_string).collect())
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn tasks(&self, key: &str) -> Vec<TaskItem> {
        self.lookup(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| match item {
                        Value::Object(obj) => Some(TaskItem {
                            text: obj.get("text").map(value_to_string)?,
                            checked: obj
                                .get("checked")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                        }),
                        Value::String(s) if !s.trim().is_empty() => Some(TaskItem {
                            text: s.trim().to_string(),
                            checked: false,
                        }),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn metrics(&self, key: &str) -> Vec<SlideMetric> {
        self.lookup(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let obj = item.as_object()?;
                        Some(SlideMetric {
                            label: obj.get("label").map(value_to_string)?,
                            value: obj.get("value").map(value_to_string)?,
                            delta: obj
                                .get("delta")
                                .map(value_to_string)
                                .filter(|s| !s.is_empty()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn diagram_items(&self, key: &str) -> Vec<SlideDiagramItem> {
        self.lookup(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let obj = item.as_object()?;
                        Some(SlideDiagramItem {
                            title: obj.get("title").map(value_to_string)?,
                            metric: obj
                                .get("metric")
                                .map(value_to_string)
                                .filter(|s| !s.is_empty()),
                            detail: obj
                                .get("detail")
                                .map(value_to_string)
                                .filter(|s| !s.is_empty()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn chart(&self, key: &str, fallback_kind: ChartKind) -> Option<ChartSpec> {
        let obj = self.lookup(key)?.as_object()?;
        let categories = obj
            .get("categories")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(value_to_string).collect::<Vec<_>>())
            .unwrap_or_default();
        let series = obj
            .get("series")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let so = s.as_object()?;
                        let name = so.get("name").map(value_to_string)?;
                        let values = so
                            .get("values")
                            .and_then(Value::as_array)?
                            .iter()
                            .filter_map(Value::as_f64)
                            .collect();
                        Some(ChartSeries { name, values })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if categories.is_empty() || series.is_empty() {
            return None;
        }
        let kind = obj
            .get("kind")
            .cloned()
            .and_then(|v| serde_json::from_value::<ChartKind>(v).ok())
            .unwrap_or(fallback_kind);
        Some(ChartSpec {
            kind,
            title: obj
                .get("title")
                .map(value_to_string)
                .filter(|s| !s.is_empty()),
            categories,
            series,
            show_legend: true,
            show_values: true,
            ..Default::default()
        })
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

// ── Shared PDF/DOCX Document Blueprint Builders (7 Executive Presets) ────────

fn sample_invoice() -> Value {
    json!({
        "invoice_number": "INV-2026-0142",
        "company_name": "Zenko Systems Inc.",
        "company_meta": "548 Market St, San Francisco, CA · billing@zenko.dev",
        "client_name": "Acme Enterprise Corp.",
        "client_meta": "Attn: Accounts Payable · finance@acme.example",
        "issue_date": "2026-12-23",
        "due_date": "2027-01-22",
        "terms": "Net 30",
        "currency": "$",
        "items": [
            ["Zenko Platform License (Annual)", "1", "$9,600.00", "$9,600.00"],
            ["ZCraft Native Document Engine Setup", "12 hrs", "$250.00", "$3,000.00"],
            ["Priority Architecture Review", "4 hrs", "$300.00", "$1,200.00"]
        ],
        "subtotal": "$13,800.00",
        "tax": "$1,104.00",
        "total_due": "$14,904.00",
        "payment_url": "https://pay.zenko.dev/inv/INV-2026-0142",
        "notes": "Please reference invoice number INV-2026-0142 on ACH or wire transfers."
    })
}

fn build_invoice(b: &FieldBag<'_>) -> DocumentBlueprint {
    let inv_no = b.str_val("invoice_number", "INV-2026-0001");
    let company = b.str_val("company_name", "Zenko Systems");
    let total = b.str_val("total_due", "$0.00");
    let pay_url = b.opt_str("payment_url");

    let mut right_col = vec![ZCraftBlock::KeyValue {
        pairs: vec![
            ("Invoice #".into(), inv_no.clone()),
            ("Issue Date".into(), b.str_val("issue_date", "2026-12-23")),
            ("Due Date".into(), b.str_val("due_date", "2027-01-22")),
            ("Terms".into(), b.str_val("terms", "Net 30")),
            ("Amount Due".into(), total.clone()),
        ],
    }];
    if let Some(url) = pay_url {
        right_col.push(ZCraftBlock::QrCode {
            data: url,
            label: Some("Scan to Pay Online".into()),
            size_pt: Some(82.0),
        });
    }

    let blocks = vec![
        ZCraftBlock::Columns {
            columns: vec![
                vec![
                    ZCraftBlock::Card {
                        title: Some("From".into()),
                        subtitle: Some(company.clone()),
                        accent_bar: true,
                        blocks: vec![ZCraftBlock::Paragraph {
                            text: b.str_val("company_meta", ""),
                            bold: false,
                            italic: false,
                            muted: true,
                        }],
                    },
                    ZCraftBlock::Card {
                        title: Some("Bill To".into()),
                        subtitle: Some(b.str_val("client_name", "Client")),
                        accent_bar: false,
                        blocks: vec![ZCraftBlock::Paragraph {
                            text: b.str_val("client_meta", ""),
                            bold: false,
                            italic: false,
                            muted: true,
                        }],
                    },
                ],
                right_col,
            ],
            ratios: vec![1.35, 1.0],
            gap_pt: Some(16.0),
        },
        ZCraftBlock::Heading {
            level: 2,
            text: "Itemized Services".into(),
        },
        ZCraftBlock::Table {
            caption: None,
            headers: vec![
                "Description".into(),
                "Qty".into(),
                "Unit Price".into(),
                "Amount".into(),
            ],
            rows: b.rows("items"),
            alignments: vec![
                CellAlign::Left,
                CellAlign::Right,
                CellAlign::Right,
                CellAlign::Right,
            ],
        },
        ZCraftBlock::KeyValue {
            pairs: vec![
                ("Subtotal".into(), b.str_val("subtotal", &total)),
                ("Tax".into(), b.str_val("tax", "$0.00")),
                ("Total Due".into(), total),
            ],
        },
        ZCraftBlock::Callout {
            title: Some("Payment Instructions".into()),
            text: b.str_val("notes", "Thank you for your business."),
        },
    ];

    DocumentBlueprint {
        title: format!("INVOICE · {inv_no}"),
        subtitle: Some(company.clone()),
        author: Some(company.clone()),
        subject: Some(format!("Invoice {inv_no}")),
        header_text: Some(format!("{company} · {inv_no}")),
        footer_text: Some(format!("{company} · Page {{{{page}}}} / {{{{total}}}}")),
        page_size: "letter".into(),
        cover_page: false,
        toc: false,
        page_numbers: true,
        blocks,
    }
}

fn sample_resume() -> Value {
    json!({
        "name": "Jordan Rivera",
        "role": "Staff Systems & AI Infrastructure Engineer",
        "contact": [
            ["Email", "jordan@rivera.dev"],
            ["Location", "San Francisco, CA"],
            ["GitHub", "github.com/jrivera"],
            ["Web", "rivera.dev"]
        ],
        "portfolio_url": "https://rivera.dev",
        "summary": "Systems architect specializing in high-throughput Rust services, deterministic document engines, and low-latency local AI agents with 9+ years shipping production infrastructure.",
        "skills": [
            "Rust, TypeScript, Go, SQL",
            "Tokio async, LLVM, WebAssembly",
            "Distributed Storage & SQLite WAL",
            "PDF/OOXML Compilers & Tooling"
        ],
        "education": [
            "B.S. Computer Science · UC Berkeley (2017)"
        ],
        "experience": [
            ["Staff Engineer · Zenko Labs (2023–Present)", "Architected pure-Rust document & browser automation runtimes cutting memory usage 4.2x while serving 100k+ weekly runs."],
            ["Senior Engineer · Hyperion Cloud (2020–2023)", "Led query planner & zero-copy storage engine rewrite reducing p99 tail latency from 180ms to 19ms."],
            ["Systems Engineer · DataForge (2017–2020)", "Built real-time ingestion pipelines processing 1.4M events/sec with deterministic replay guarantees."]
        ],
        "highlights": [
            "Authored zero-dependency PDF/UA-1 and OOXML compiler shipped to 50k+ developers.",
            "Speaker at RustConf on zero-allocation parsers and bounded async systems."
        ]
    })
}

fn build_resume(b: &FieldBag<'_>) -> DocumentBlueprint {
    let name = b.str_val("name", "Candidate Name");
    let role = b.str_val("role", "Senior Engineer");

    let mut left_col = vec![
        ZCraftBlock::Card {
            title: Some("Contact".into()),
            subtitle: None,
            accent_bar: true,
            blocks: vec![ZCraftBlock::KeyValue {
                pairs: b.pairs("contact"),
            }],
        },
        ZCraftBlock::Heading {
            level: 3,
            text: "Core Skills".into(),
        },
        ZCraftBlock::BulletList {
            items: b.str_list("skills"),
        },
        ZCraftBlock::Heading {
            level: 3,
            text: "Education".into(),
        },
        ZCraftBlock::BulletList {
            items: b.str_list("education"),
        },
    ];
    if let Some(url) = b.opt_str("portfolio_url") {
        left_col.push(ZCraftBlock::QrCode {
            data: url,
            label: Some("Portfolio".into()),
            size_pt: Some(74.0),
        });
    }

    let mut right_col = vec![
        ZCraftBlock::Heading {
            level: 2,
            text: "Executive Profile".into(),
        },
        ZCraftBlock::Paragraph {
            text: b.str_val("summary", ""),
            bold: false,
            italic: false,
            muted: false,
        },
        ZCraftBlock::Heading {
            level: 2,
            text: "Experience".into(),
        },
    ];
    for entry in b.rows("experience") {
        let heading = entry.first().cloned().unwrap_or_default();
        let detail = entry.get(1).cloned().unwrap_or_default();
        if !heading.is_empty() {
            right_col.push(ZCraftBlock::Card {
                title: Some(heading),
                subtitle: None,
                accent_bar: false,
                blocks: vec![ZCraftBlock::Paragraph {
                    text: detail,
                    bold: false,
                    italic: false,
                    muted: false,
                }],
            });
        }
    }
    let highlights = b.str_list("highlights");
    if !highlights.is_empty() {
        right_col.push(ZCraftBlock::Heading {
            level: 2,
            text: "Selected Impact".into(),
        });
        right_col.push(ZCraftBlock::BulletList { items: highlights });
    }

    DocumentBlueprint {
        title: name.clone(),
        subtitle: Some(role),
        author: Some(name.clone()),
        subject: Some("Curriculum Vitae".into()),
        header_text: Some(name),
        footer_text: None,
        page_size: "letter".into(),
        cover_page: false,
        toc: false,
        page_numbers: true,
        blocks: vec![ZCraftBlock::Columns {
            columns: vec![left_col, right_col],
            ratios: vec![1.0, 2.05],
            gap_pt: Some(18.0),
        }],
    }
}

fn sample_executive_report() -> Value {
    json!({
        "title": "Q4 Operational & Financial Review",
        "subtitle": "Executive Performance Summary & FY2027 Outlook",
        "author": "Zenko Strategy & Analytics",
        "summary": "Revenue grew 38% YoY to $18.4M while operating margin expanded 420 bps through native Rust infrastructure consolidation.",
        "kpis": [
            ["Annual Recurring Revenue", "$18.4M (+38% YoY)"],
            ["Gross Margin", "82.4% (+420 bps)"],
            ["Net Dollar Retention", "124%"],
            ["Infrastructure Cost / Tenant", "$4.12 (-41% YoY)"]
        ],
        "key_takeaway": "Native zero-dependency execution eliminated 92% of cloud container overhead across enterprise deployments.",
        "chart": {
            "kind": "column",
            "title": "Quarterly Revenue ($M)",
            "categories": ["Q1", "Q2", "Q3", "Q4"],
            "series": [
                { "name": "Actual", "values": [3.4, 4.1, 4.9, 6.0] },
                { "name": "Target", "values": [3.2, 3.9, 4.5, 5.4] }
            ]
        },
        "table_headers": ["Division", "Q3 Revenue", "Q4 Revenue", "QoQ Growth"],
        "table_rows": [
            ["Enterprise Core", "$2.9M", "$3.6M", "+24.1%"],
            ["ZCraft Document Suite", "$1.2M", "$1.6M", "+33.3%"],
            ["Autonomous Workflows", "$0.8M", "$0.8M", "0.0%"]
        ],
        "recommendations": [
            "Expand EU enterprise distribution leveraging certified PDF/A-2b + PDF/UA-1 compliance.",
            "Roll out MCP document server integration across Fortune 500 developer teams.",
            "Maintain sub-65 MB runtime memory ceiling across all Q1 releases."
        ]
    })
}

fn build_executive_report(b: &FieldBag<'_>) -> DocumentBlueprint {
    let title = b.str_val("title", "Executive Report");
    let author = b.str_val("author", "Zenko");
    let mut blocks = vec![
        ZCraftBlock::Heading {
            level: 1,
            text: "Executive Summary".into(),
        },
        ZCraftBlock::Paragraph {
            text: b.str_val("summary", ""),
            bold: false,
            italic: false,
            muted: false,
        },
        ZCraftBlock::Card {
            title: Some("Key Performance Indicators".into()),
            subtitle: None,
            accent_bar: true,
            blocks: vec![ZCraftBlock::KeyValue {
                pairs: b.pairs("kpis"),
            }],
        },
        ZCraftBlock::Callout {
            title: Some("KEY TAKEAWAY".into()),
            text: b.str_val("key_takeaway", ""),
        },
        ZCraftBlock::Heading {
            level: 1,
            text: "Performance Breakdown".into(),
        },
    ];
    if let Some(chart) = b.chart("chart", ChartKind::Column) {
        blocks.push(ZCraftBlock::Chart { chart });
    }
    let headers = b.str_list("table_headers");
    let rows = b.rows("table_rows");
    if !headers.is_empty() {
        let mut aligns = vec![CellAlign::Right; headers.len()];
        if let Some(first) = aligns.first_mut() {
            *first = CellAlign::Left;
        }
        blocks.push(ZCraftBlock::Table {
            caption: Some("Segment Performance".into()),
            headers,
            rows,
            alignments: aligns,
        });
    }
    blocks.push(ZCraftBlock::Heading {
        level: 1,
        text: "Strategic Recommendations".into(),
    });
    blocks.push(ZCraftBlock::OrderedList {
        items: b.str_list("recommendations"),
    });

    DocumentBlueprint {
        title: title.clone(),
        subtitle: b.opt_str("subtitle"),
        author: Some(author),
        subject: Some("Executive Report".into()),
        header_text: Some(title),
        footer_text: None,
        page_size: "a4".into(),
        cover_page: true,
        toc: true,
        page_numbers: true,
        blocks,
    }
}

fn sample_proposal() -> Value {
    json!({
        "title": "Enterprise Document Automation Proposal",
        "client": "Northstar Financial Group",
        "prepared_by": "Zenko Solutions Architecture",
        "overview": "Deploy a 100% local, zero-cloud-egress pure-Rust document generation and auditing pipeline covering PDF/A compliance, Word redlining, and automated Excel reporting.",
        "objectives": [
            "Reduce manual contract turnaround from 4 days to under 15 minutes.",
            "Eliminate third-party cloud document APIs and Python/LibreOffice containers.",
            "Guarantee deterministic formula validation and visual regression checks."
        ],
        "deliverables": [
            ["Phase 1 · Discovery & Templates", "Weeks 1–2", "Custom DOCX/PPTX templates & security review", "$12,000"],
            ["Phase 2 · Core Automation", "Weeks 3–5", "Automated PDF/UA-1 invoicing & Excel rollups", "$24,000"],
            ["Phase 3 · Launch & Training", "Week 6", "MCP integration, QA benchmarks & handoff", "$8,000"]
        ],
        "investment_total": "$44,000 (Fixed Fee)",
        "validity": "Valid for 30 days from issue date."
    })
}

fn build_proposal(b: &FieldBag<'_>) -> DocumentBlueprint {
    let title = b.str_val("title", "Client Proposal");
    let client = b.str_val("client", "Client");
    let prep = b.str_val("prepared_by", "Zenko");

    let blocks = vec![
        ZCraftBlock::Card {
            title: Some(format!("Prepared for {client}")),
            subtitle: Some(format!("By {prep}")),
            accent_bar: true,
            blocks: vec![ZCraftBlock::Paragraph {
                text: b.str_val("overview", ""),
                bold: false,
                italic: false,
                muted: false,
            }],
        },
        ZCraftBlock::Heading {
            level: 1,
            text: "Core Objectives".into(),
        },
        ZCraftBlock::BulletList {
            items: b.str_list("objectives"),
        },
        ZCraftBlock::Heading {
            level: 1,
            text: "Scope, Timeline & Investment".into(),
        },
        ZCraftBlock::Table {
            caption: None,
            headers: vec![
                "Phase".into(),
                "Timeline".into(),
                "Deliverables".into(),
                "Fee".into(),
            ],
            rows: b.rows("deliverables"),
            alignments: vec![
                CellAlign::Left,
                CellAlign::Left,
                CellAlign::Left,
                CellAlign::Right,
            ],
        },
        ZCraftBlock::KeyValue {
            pairs: vec![
                ("Total Investment".into(), b.str_val("investment_total", "")),
                ("Proposal Validity".into(), b.str_val("validity", "30 days")),
            ],
        },
        ZCraftBlock::Divider,
        ZCraftBlock::Columns {
            columns: vec![
                vec![ZCraftBlock::Card {
                    title: Some(format!("Accepted By · {client}")),
                    subtitle: Some("Authorized Signature & Date".into()),
                    accent_bar: false,
                    blocks: vec![ZCraftBlock::Paragraph {
                        text: "Signature: ________________________   Date: ________".into(),
                        bold: false,
                        italic: false,
                        muted: true,
                    }],
                }],
                vec![ZCraftBlock::Card {
                    title: Some(format!("Provider · {prep}")),
                    subtitle: Some("Authorized Signature & Date".into()),
                    accent_bar: false,
                    blocks: vec![ZCraftBlock::Paragraph {
                        text: "Signature: ________________________   Date: ________".into(),
                        bold: false,
                        italic: false,
                        muted: true,
                    }],
                }],
            ],
            ratios: vec![1.0, 1.0],
            gap_pt: Some(16.0),
        },
    ];

    DocumentBlueprint {
        title: title.clone(),
        subtitle: Some(format!("Prepared for {client}")),
        author: Some(prep),
        subject: Some("Commercial Proposal".into()),
        header_text: Some(title),
        footer_text: None,
        page_size: "letter".into(),
        cover_page: false,
        toc: false,
        page_numbers: true,
        blocks,
    }
}

fn sample_contract_nda() -> Value {
    json!({
        "title": "Mutual Non-Disclosure Agreement",
        "effective_date": "2026-12-23",
        "party_a": "Zenko Systems Inc.",
        "party_a_address": "548 Market St, San Francisco, CA 94104",
        "party_b": "Partner Technologies LLC",
        "party_b_address": "100 Main Ave, Austin, TX 78701",
        "governing_law": "State of Delaware",
        "term_years": "3 years",
        "clauses": [
            ["1. Definition of Confidential Information", "Confidential Information includes all non-public technical architecture, source code, pricing, roadmaps, and customer data disclosed in written, electronic, or oral form."],
            ["2. Obligations of Confidentiality", "Each Receiving Party shall protect Confidential Information using at least the same degree of care used for its own proprietary information and shall not disclose it to third parties without prior written consent."],
            ["3. Term & Survival", "This Agreement remains in effect for 3 years from the Effective Date; confidentiality obligations survive termination for an additional 2 years."],
            ["4. Governing Law", "This Agreement is governed by and construed under the laws of the State of Delaware without regard to conflict-of-law principles."]
        ]
    })
}

fn build_contract_nda(b: &FieldBag<'_>) -> DocumentBlueprint {
    let title = b.str_val("title", "Mutual Non-Disclosure Agreement");
    let party_a = b.str_val("party_a", "Disclosing Party");
    let party_b = b.str_val("party_b", "Receiving Party");
    let eff = b.str_val("effective_date", "2026-12-23");

    let mut blocks = vec![
        ZCraftBlock::Paragraph {
            text: format!(
                "This Agreement is entered into as of **{eff}** by and between **{party_a}** and **{party_b}**."
            ),
            bold: false,
            italic: false,
            muted: false,
        },
        ZCraftBlock::Columns {
            columns: vec![
                vec![ZCraftBlock::Card {
                    title: Some("Party A".into()),
                    subtitle: Some(party_a.clone()),
                    accent_bar: true,
                    blocks: vec![ZCraftBlock::Paragraph {
                        text: b.str_val("party_a_address", ""),
                        bold: false,
                        italic: false,
                        muted: true,
                    }],
                }],
                vec![ZCraftBlock::Card {
                    title: Some("Party B".into()),
                    subtitle: Some(party_b.clone()),
                    accent_bar: false,
                    blocks: vec![ZCraftBlock::Paragraph {
                        text: b.str_val("party_b_address", ""),
                        bold: false,
                        italic: false,
                        muted: true,
                    }],
                }],
            ],
            ratios: vec![1.0, 1.0],
            gap_pt: Some(16.0),
        },
        ZCraftBlock::KeyValue {
            pairs: vec![
                ("Effective Date".into(), eff),
                ("Term".into(), b.str_val("term_years", "3 years")),
                (
                    "Governing Law".into(),
                    b.str_val("governing_law", "State of Delaware"),
                ),
            ],
        },
    ];

    for clause in b.rows("clauses") {
        let heading = clause.first().cloned().unwrap_or_default();
        let body = clause.get(1).cloned().unwrap_or_default();
        if !heading.is_empty() {
            blocks.push(ZCraftBlock::Heading {
                level: 2,
                text: heading,
            });
            blocks.push(ZCraftBlock::Paragraph {
                text: body,
                bold: false,
                italic: false,
                muted: false,
            });
        }
    }

    blocks.push(ZCraftBlock::Divider);
    blocks.push(ZCraftBlock::Columns {
        columns: vec![
            vec![ZCraftBlock::Paragraph {
                text: format!("**{party_a}**\nBy: ________________________\nTitle: ______________________\nDate: ______________________"),
                bold: false,
                italic: false,
                muted: false,
            }],
            vec![ZCraftBlock::Paragraph {
                text: format!("**{party_b}**\nBy: ________________________\nTitle: ______________________\nDate: ______________________"),
                bold: false,
                italic: false,
                muted: false,
            }],
        ],
        ratios: vec![1.0, 1.0],
        gap_pt: Some(20.0),
    });

    DocumentBlueprint {
        title: title.clone(),
        subtitle: Some(format!("{party_a} · {party_b}")),
        author: Some(party_a),
        subject: Some("Legal Agreement".into()),
        header_text: Some(title),
        footer_text: None,
        page_size: "letter".into(),
        cover_page: false,
        toc: false,
        page_numbers: true,
        blocks,
    }
}

fn sample_technical_spec() -> Value {
    json!({
        "title": "RFC-042: Zero-Copy Streaming OOXML Pipeline",
        "subtitle": "Architecture & Performance Specification",
        "author": "Zenko Core Engineering",
        "metadata": [
            ["Status", "Accepted"],
            ["Owner", "ZCraft Team"],
            ["Target Latency", "< 50 ms p95"],
            ["Memory Budget", "< 64 MB Peak RSS"]
        ],
        "problem": "Parsing 100,000-row Excel workbooks into full in-memory DOM maps causes multi-hundred-megabyte memory spikes on constrained edge hosts.",
        "architecture": "Stream compressed worksheet members directly from borrowed ZIP slices via 64 KiB DEFLATE read buffers through a deterministic zero-regex XML row FSM.",
        "equation": r"\text{Peak RAM} = O(B_{\text{chunk}} + R_{\text{window}}) \ll O(N_{\text{total}})",
        "code_language": "rust",
        "code": "let chunk = stream_xlsx_rows_bytes(&bytes, &XlsxStreamRequest {\n    offset_row: 0,\n    max_rows: Some(100),\n    ..Default::default()\n})?;",
        "checklist": [
            { "text": "Zero production `.unwrap()` or regex in hot path", "checked": true },
            { "text": "256 MiB decompressed zip-bomb stream guard", "checked": true },
            { "text": "Early-exit scan verified on 10,000-row benchmark", "checked": true },
            { "text": "Expose via `zenko zcraft mcp` stdio server", "checked": false }
        ]
    })
}

fn build_technical_spec(b: &FieldBag<'_>) -> DocumentBlueprint {
    let title = b.str_val("title", "Technical Specification");
    let author = b.str_val("author", "Engineering");
    let mut blocks = vec![
        ZCraftBlock::KeyValue {
            pairs: b.pairs("metadata"),
        },
        ZCraftBlock::Heading {
            level: 1,
            text: "1. Problem Statement".into(),
        },
        ZCraftBlock::Paragraph {
            text: b.str_val("problem", ""),
            bold: false,
            italic: false,
            muted: false,
        },
        ZCraftBlock::Heading {
            level: 1,
            text: "2. Proposed Architecture".into(),
        },
        ZCraftBlock::Callout {
            title: Some("DESIGN INVARIANT".into()),
            text: b.str_val("architecture", ""),
        },
    ];
    if let Some(eq) = b.opt_str("equation") {
        blocks.push(ZCraftBlock::Equation {
            latex: eq,
            label: Some("1".into()),
        });
    }
    if let Some(code) = b.opt_str("code") {
        blocks.push(ZCraftBlock::Heading {
            level: 2,
            text: "Reference Interface".into(),
        });
        blocks.push(ZCraftBlock::CodeBlock {
            language: b.opt_str("code_language"),
            code,
        });
    }
    let tasks = b.tasks("checklist");
    if !tasks.is_empty() {
        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: "3. Verification Checklist".into(),
        });
        blocks.push(ZCraftBlock::TaskList { items: tasks });
    }

    DocumentBlueprint {
        title: title.clone(),
        subtitle: b.opt_str("subtitle"),
        author: Some(author),
        subject: Some("Technical Specification".into()),
        header_text: Some(title),
        footer_text: None,
        page_size: "a4".into(),
        cover_page: false,
        toc: false,
        page_numbers: true,
        blocks,
    }
}

fn sample_meeting_brief() -> Value {
    json!({
        "title": "Weekly Engineering & Product Sync",
        "date": "2026-12-23",
        "facilitator": "Alex Chen",
        "attendees": "Alex Chen, Priya Nair, Sam Park, Jordan Rivera",
        "decisions": [
            "Ship declarative 60/30/10 ZCraft template catalog as default for all agent-generated documents.",
            "Adopt `vermilion_print` for PDF/DOCX and `obsidian_vermilion` for PPTX decks by default."
        ],
        "discussion": [
            "Reviewed v0.1.260 stripped release benchmark: 40 tests in 0.79s and 60.6 MB peak RSS.",
            "Confirmed custom user `.docx`/`.pptx` templates in `hub:zcraft/templates/` auto-discover cleanly."
        ],
        "action_items": [
            { "text": "Publish WebUI template picker inside Zenko Hub (Owner: Priya)", "checked": true },
            { "text": "Add CLI `zenko zcraft templates` command & docs (Owner: Sam)", "checked": false },
            { "text": "Run enterprise accessibility audit on PDF/UA-1 invoices (Owner: Alex)", "checked": false }
        ]
    })
}

fn build_meeting_brief(b: &FieldBag<'_>) -> DocumentBlueprint {
    let title = b.str_val("title", "Meeting Brief");
    let date = b.str_val("date", "2026-12-23");
    let facilitator = b.str_val("facilitator", "Zenko");

    let blocks = vec![
        ZCraftBlock::KeyValue {
            pairs: vec![
                ("Date".into(), date.clone()),
                ("Facilitator".into(), facilitator.clone()),
                ("Attendees".into(), b.str_val("attendees", "")),
            ],
        },
        ZCraftBlock::Card {
            title: Some("Key Decisions".into()),
            subtitle: None,
            accent_bar: true,
            blocks: vec![ZCraftBlock::BulletList {
                items: b.str_list("decisions"),
            }],
        },
        ZCraftBlock::Heading {
            level: 2,
            text: "Discussion Notes".into(),
        },
        ZCraftBlock::BulletList {
            items: b.str_list("discussion"),
        },
        ZCraftBlock::Heading {
            level: 2,
            text: "Action Items".into(),
        },
        ZCraftBlock::TaskList {
            items: b.tasks("action_items"),
        },
    ];

    DocumentBlueprint {
        title: title.clone(),
        subtitle: Some(format!("Meeting Brief · {date}")),
        author: Some(facilitator),
        subject: Some("Meeting Brief".into()),
        header_text: Some(title),
        footer_text: None,
        page_size: "letter".into(),
        cover_page: false,
        toc: false,
        page_numbers: true,
        blocks,
    }
}

// ── Executive PPTX Presentation Blueprint Builders (5 Curated Decks) ─────────

fn sample_pitch_deck() -> Value {
    json!({
        "company": "Zenko AI",
        "tagline": "Autonomous Local-First Engineering & Native Document Intelligence",
        "author": "Founding Team · Seed / Series A",
        "problem_points": [
            "Enterprise AI document pipelines glue brittle Python, headless Chrome, and LibreOffice containers.",
            "Sensitive contracts and financial models leak to third-party SaaS document APIs.",
            "LLM-generated slides suffer from text overflow, overlapping shapes, and broken themes."
        ],
        "solution_points": [
            "100% native pure-Rust PDF, Word, Excel, and PowerPoint engine in one stripped binary.",
            "Strict 60/30/10 visual craft with TrueType font-metric overflow fitting and zero-overlap audits.",
            "Runs 100% locally in ~60 MB RAM with built-in MCP server for every AI host."
        ],
        "metrics": [
            { "label": "Full 40-Op Suite", "value": "0.79s", "delta": "Pure Rust Release" },
            { "label": "Peak Memory", "value": "60.6 MB", "delta": "10x lighter than LibreOffice" },
            { "label": "Formats Supported", "value": "18+", "delta": "Zero External Binaries" }
        ],
        "chart": {
            "kind": "column",
            "title": "ARR Trajectory ($M)",
            "categories": ["2025", "2026", "2027E", "2028E"],
            "series": [{ "name": "ARR", "values": [1.2, 4.8, 14.5, 36.0] }]
        },
        "roadmap": [
            { "title": "Core Engine", "metric": "Done", "detail": "PDF/UA-1, DOCX, XLSX, PPTX" },
            { "title": "Visual QA", "metric": "Done", "detail": "Hayro PNG + Pixel Diff" },
            { "title": "Enterprise Hub", "metric": "Q1", "detail": "Template Catalog & MCP" },
            { "title": "Global Scale", "metric": "Q3", "detail": "SOC2 & Fleet Orchestration" }
        ],
        "ask_headline": "Raising $8M Series A to own local-first autonomous office infrastructure.",
        "ask_points": [
            "55% Core Rust Systems & AI Engineering",
            "30% Enterprise Go-To-Market & Security Certification",
            "15% Developer Ecosystem & Open Standards"
        ]
    })
}

fn build_pitch_deck(b: &FieldBag<'_>) -> PptxCreateSpec {
    let company = b.str_val("company", "Zenko");
    PptxCreateSpec {
        title: Some(format!("{company} — Pitch Deck")),
        subtitle: b.opt_str("tagline"),
        author: b.opt_str("author"),
        theme: Some(DEFAULT_DECK_THEME_ID.to_string()),
        aspect: Some("16:9".into()),
        slide_numbers: true,
        default_transition: Some(SlideTransitionKind::Fade),
        default_animation: Some(SlideAnimationKind::Fade),
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                kicker: Some("INVESTOR PRESENTATION".into()),
                title: company.clone(),
                subtitle: b.opt_str("tagline"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::TwoColumn),
                kicker: Some("THE SHIFT".into()),
                title: "Why Legacy Document Pipelines Fail AI Agents".into(),
                left_title: Some("The Problem".into()),
                left_items: b.str_list("problem_points"),
                right_title: Some("The Zenko Solution".into()),
                right_items: b.str_list("solution_points"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Metrics),
                kicker: Some("TRACTION & PROOF".into()),
                title: "Verified Production Performance".into(),
                metrics: b.metrics("metrics"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Chart),
                kicker: Some("GROWTH".into()),
                title: "Revenue & Adoption Trajectory".into(),
                chart: b.chart("chart", ChartKind::Column),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Diagram),
                kicker: Some("EXECUTION".into()),
                title: "Product Roadmap".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Timeline,
                    items: b.diagram_items("roadmap"),
                }),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Bullets),
                kicker: Some("THE ASK".into()),
                title: b.str_val("ask_headline", "Partner With Us"),
                bullets: b.str_list("ask_points"),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn sample_quarterly_review() -> Value {
    json!({
        "title": "Q4 Executive Business Review",
        "subtitle": "Key Metrics, Segment Performance & Next-Quarter Plan",
        "author": "Executive Operations",
        "metrics": [
            { "label": "Quarterly Revenue", "value": "$6.0M", "delta": "+22.4% QoQ" },
            { "label": "Gross Margin", "value": "82.4%", "delta": "+180 bps" },
            { "label": "Enterprise Accounts", "value": "148", "delta": "+26 net new" },
            { "label": "SLA Uptime", "value": "99.98%", "delta": "Zero Sev-1" }
        ],
        "chart": {
            "kind": "line",
            "title": "Quarterly Revenue vs Plan ($M)",
            "categories": ["Q1", "Q2", "Q3", "Q4"],
            "series": [
                { "name": "Actual", "values": [3.4, 4.1, 4.9, 6.0] },
                { "name": "Plan", "values": [3.2, 3.9, 4.5, 5.4] }
            ]
        },
        "wins": [
            "Closed 4 multi-year regulated financial deployments.",
            "Shipped PDF/UA-1 accessibility and pure-Rust visual pixel diffing.",
            "Cut CI release verification latency by 64%."
        ],
        "risks": [
            "Enterprise procurement cycles lengthening by ~2 weeks in EMEA.",
            "Need dedicated onboarding templates for legal & consulting verticals."
        ],
        "next_steps": [
            { "title": "Standardize", "metric": "Jan", "detail": "Roll out 60/30/10 template library" },
            { "title": "Expand", "metric": "Feb", "detail": "Launch EMEA compliance bundle" },
            { "title": "Scale", "metric": "Mar", "detail": "Target $7.4M Q1 revenue" }
        ]
    })
}

fn build_quarterly_review(b: &FieldBag<'_>) -> PptxCreateSpec {
    let title = b.str_val("title", "Quarterly Business Review");
    PptxCreateSpec {
        title: Some(title.clone()),
        subtitle: b.opt_str("subtitle"),
        author: b.opt_str("author"),
        theme: Some(DEFAULT_DECK_THEME_ID.to_string()),
        aspect: Some("16:9".into()),
        slide_numbers: true,
        default_transition: Some(SlideTransitionKind::Fade),
        default_animation: Some(SlideAnimationKind::Fade),
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                kicker: Some("QUARTERLY REVIEW".into()),
                title,
                subtitle: b.opt_str("subtitle"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Metrics),
                kicker: Some("SCORECARD".into()),
                title: "Headline KPIs".into(),
                metrics: b.metrics("metrics"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Chart),
                kicker: Some("TRAJECTORY".into()),
                title: "Financial Trend vs Plan".into(),
                chart: b.chart("chart", ChartKind::Line),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::TwoColumn),
                kicker: Some("EXECUTION REVIEW".into()),
                title: "Key Wins & Active Risks".into(),
                left_title: Some("Wins".into()),
                left_items: b.str_list("wins"),
                right_title: Some("Risks & Mitigations".into()),
                right_items: b.str_list("risks"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Diagram),
                kicker: Some("NEXT QUARTER".into()),
                title: "90-Day Execution Plan".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Process,
                    items: b.diagram_items("next_steps"),
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn sample_architecture_deck() -> Value {
    json!({
        "title": "Zenko ZCraft Pure-Rust Architecture",
        "subtitle": "Zero-Dependency Document Compiler, Streaming Reader & Visual QA",
        "author": "Systems Architecture",
        "pipeline": [
            { "title": "Ingest", "metric": "18 Formats", "detail": "Zero-regex XML & XY-Cut PDF" },
            { "title": "Compile", "metric": "60/30/10", "detail": "Krilla PDF & ECMA-376 OOXML" },
            { "title": "Verify", "metric": "0-100 QA", "detail": "Arlington + OPC + Pixel Diff" },
            { "title": "Deliver", "metric": "MCP / WebUI", "detail": "Vault + Stdio JSON-RPC" }
        ],
        "metrics": [
            { "label": "Panic Audit", "value": "0 Hits", "delta": "55 Production Files" },
            { "label": "PDF/A + UA-1", "value": "31 ms", "delta": "Native Krilla" },
            { "label": "Excel Stream", "value": "O(1) RAM", "delta": "64 KiB Chunks" }
        ],
        "code": "let spec = compile_pdf_from_template(\"invoice\", Some(&data), PdfCreateSpec::default())?;\nlet (pdf_bytes, receipt) = build_pdf_bytes(&spec)?;",
        "code_notes": [
            "Single declarative registry shared across CLI, Tool, MCP, and WebUI.",
            "Every output inherits Zenko's active 60/30/10 theme cleanly."
        ],
        "matrix": [
            { "title": "Quick Wins", "metric": "High ROI", "detail": "Font cache & zero-copy archive view" },
            { "title": "Core Differentiators", "metric": "Strategic", "detail": "LaTeX↔OMML math & visual diff" },
            { "title": "Ecosystem Polish", "metric": "Steady", "detail": "Declarative template gallery" },
            { "title": "Non-Goals", "metric": "Out of Scope", "detail": "Heavy Python/LibreOffice wrappers" }
        ]
    })
}

fn build_architecture_deck(b: &FieldBag<'_>) -> PptxCreateSpec {
    let title = b.str_val("title", "Architecture Review");
    PptxCreateSpec {
        title: Some(title.clone()),
        subtitle: b.opt_str("subtitle"),
        author: b.opt_str("author"),
        theme: Some(DEFAULT_DECK_THEME_ID.to_string()),
        aspect: Some("16:9".into()),
        slide_numbers: true,
        default_transition: Some(SlideTransitionKind::Push),
        default_animation: Some(SlideAnimationKind::Fade),
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                kicker: Some("TECHNICAL ARCHITECTURE".into()),
                title,
                subtitle: b.opt_str("subtitle"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Diagram),
                kicker: Some("DATA FLOW".into()),
                title: "End-to-End Processing Pipeline".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Process,
                    items: b.diagram_items("pipeline"),
                }),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Metrics),
                kicker: Some("BENCHMARKS".into()),
                title: "System Guarantees & Latencies".into(),
                metrics: b.metrics("metrics"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Code),
                kicker: Some("INTERFACE".into()),
                title: "Declarative Compilation Contract".into(),
                code: b.opt_str("code"),
                code_language: Some("rust".into()),
                bullets: b.str_list("code_notes"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Diagram),
                kicker: Some("PRIORITIZATION".into()),
                title: "Engineering Trade-Off Matrix".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Matrix2x2,
                    items: b.diagram_items("matrix"),
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn sample_project_roadmap() -> Value {
    json!({
        "title": "FY2027 Product & Engineering Roadmap",
        "subtitle": "Milestones, Owners & Delivery Gates",
        "author": "Product Management",
        "goals": [
            "Deliver zero-configuration professional document templates across PDF, Word, and PowerPoint.",
            "Keep full binary footprint and memory usage flat while expanding format capabilities.",
            "Enable seamless external IDE & agent workflows over `zenko zcraft mcp`."
        ],
        "milestones": [
            { "title": "Foundation", "metric": "M1 · Jan", "detail": "Declarative 60/30/10 presets" },
            { "title": "Collaboration", "metric": "M2 · Feb", "detail": "Custom vault templates & redlines" },
            { "title": "Analytics", "metric": "M3 · Apr", "detail": "100k-row Excel streaming & pivots" },
            { "title": "GA Release", "metric": "M4 · Jun", "detail": "Enterprise compliance & MCP fleet" }
        ],
        "deliverables": [
            ["Template Registry", "Core Team", "M1", "On Track"],
            ["WebUI Template Studio", "Frontend", "M1", "In Progress"],
            ["Enterprise Audit Pack", "Security", "M2", "Planned"],
            ["MCP Partner SDK", "Platform", "M4", "Planned"]
        ],
        "risks": [
            "Scope creep in template variants — mitigated by strict declarative schema & 60/30/10 tokens.",
            "Legacy font fallback differences on minimal Linux hosts — mitigated by font discovery warnings."
        ]
    })
}

fn build_project_roadmap(b: &FieldBag<'_>) -> PptxCreateSpec {
    let title = b.str_val("title", "Project Roadmap");
    PptxCreateSpec {
        title: Some(title.clone()),
        subtitle: b.opt_str("subtitle"),
        author: b.opt_str("author"),
        theme: Some(DEFAULT_DECK_THEME_ID.to_string()),
        aspect: Some("16:9".into()),
        slide_numbers: true,
        default_transition: Some(SlideTransitionKind::Fade),
        default_animation: Some(SlideAnimationKind::Fade),
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                kicker: Some("DELIVERY ROADMAP".into()),
                title,
                subtitle: b.opt_str("subtitle"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Bullets),
                kicker: Some("OBJECTIVES".into()),
                title: "Strategic Goals".into(),
                bullets: b.str_list("goals"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Diagram),
                kicker: Some("TIMELINE".into()),
                title: "Key Milestones".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Timeline,
                    items: b.diagram_items("milestones"),
                }),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Table),
                kicker: Some("DELIVERABLES".into()),
                title: "Ownership & Target Gates".into(),
                table: Some(SlideTableSpec {
                    headers: vec![
                        "Workstream".into(),
                        "Owner".into(),
                        "Milestone".into(),
                        "Status".into(),
                    ],
                    rows: b.rows("deliverables"),
                }),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Bullets),
                kicker: Some("GOVERNANCE".into()),
                title: "Key Risks & Mitigations".into(),
                bullets: b.str_list("risks"),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn sample_sales_deck() -> Value {
    json!({
        "title": "Zenko ZCraft for Enterprise Teams",
        "subtitle": "Faster, Private, Audit-Ready Document Workflows",
        "author": "Enterprise Solutions",
        "pain_points": [
            "Hours spent manually formatting proposals, invoices, and board decks every week.",
            "Compliance teams blocking cloud document generation tools over data residency.",
            "Broken formulas and layout overflows discovered only after sending to clients."
        ],
        "value_props": [
            "Generate publication-grade PDF, DOCX, XLSX, and PPTX locally in milliseconds.",
            "Built-in PDF/A-2b + PDF/UA-1 archival tagging, AES-256 encryption, and redaction.",
            "Automated QA scoring, formula auditing, and visual diff heatmaps before every send."
        ],
        "pricing_rows": [
            ["Team", "Up to 25 seats", "All 12 templates + WebUI Hub", "$490 / mo"],
            ["Business", "Up to 150 seats", "Custom corporate templates + MCP", "$1,800 / mo"],
            ["Enterprise", "Unlimited", "Air-gapped binary + SLA + SSO", "Custom"]
        ],
        "funnel": [
            { "title": "Discovery Call", "metric": "Day 1", "detail": "Map document workflows & compliance needs" },
            { "title": "Template Pilot", "metric": "Week 1", "detail": "Import corporate DOCX/PPTX masters" },
            { "title": "Security Sign-Off", "metric": "Week 2", "detail": "Zero-egress local binary verification" },
            { "title": "Team Rollout", "metric": "Week 3", "detail": "Full agent + MCP production launch" }
        ],
        "quote": "Zenko replaced three separate document services and cut our weekly reporting prep by 80%.",
        "quote_author": "VP of Operations · Enterprise Design Partner"
    })
}

fn build_sales_deck(b: &FieldBag<'_>) -> PptxCreateSpec {
    let title = b.str_val("title", "Enterprise Solutions Overview");
    PptxCreateSpec {
        title: Some(title.clone()),
        subtitle: b.opt_str("subtitle"),
        author: b.opt_str("author"),
        theme: Some(DEFAULT_DECK_THEME_ID.to_string()),
        aspect: Some("16:9".into()),
        slide_numbers: true,
        default_transition: Some(SlideTransitionKind::Fade),
        default_animation: Some(SlideAnimationKind::Fade),
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                kicker: Some("SOLUTION BRIEF".into()),
                title,
                subtitle: b.opt_str("subtitle"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::TwoColumn),
                kicker: Some("VALUE PROPOSITION".into()),
                title: "From Manual Bottlenecks to Native Precision".into(),
                left_title: Some("Current Friction".into()),
                left_items: b.str_list("pain_points"),
                right_title: Some("With Zenko ZCraft".into()),
                right_items: b.str_list("value_props"),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Table),
                kicker: Some("PLANS & ROI".into()),
                title: "Transparent Enterprise Licensing".into(),
                table: Some(SlideTableSpec {
                    headers: vec![
                        "Tier".into(),
                        "Capacity".into(),
                        "Included Capabilities".into(),
                        "Investment".into(),
                    ],
                    rows: b.rows("pricing_rows"),
                }),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Diagram),
                kicker: Some("ONBOARDING".into()),
                title: "3-Week Path to Production".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Funnel,
                    items: b.diagram_items("funnel"),
                }),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Quote),
                title: "Customer Proof".into(),
                quote: b.opt_str("quote"),
                quote_author: b.opt_str("quote_author"),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

// ── Single Source of Truth: Declarative 12-Template Catalog ──────────────────

const PDF_AND_DOCX: &[TemplateFormat] = &[TemplateFormat::Pdf, TemplateFormat::Docx];
const PPTX_ONLY: &[TemplateFormat] = &[TemplateFormat::Pptx];

pub const ZCRAFT_TEMPLATE_CATALOG: &[ZCraftTemplateDescriptor] = &[
    ZCraftTemplateDescriptor {
        id: "invoice",
        label: "Invoice & Payment Receipt",
        category: "finance",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "2-column billing header, itemized services table, totals summary, and scannable payment QR code.",
        keywords: &["invoice", "billing", "receipt", "payment", "quote", "finance", "tax", "due"],
        fields: &[
            TemplateFieldSpec { key: "invoice_number", kind: "string", required: false, description: "Invoice identifier (e.g. INV-2026-0142)" },
            TemplateFieldSpec { key: "company_name", kind: "string", required: false, description: "Issuing company name" },
            TemplateFieldSpec { key: "client_name", kind: "string", required: false, description: "Billed client name" },
            TemplateFieldSpec { key: "items", kind: "string[][]", required: false, description: "Line items: [[description, qty, unit_price, amount]]" },
            TemplateFieldSpec { key: "total_due", kind: "string", required: false, description: "Formatted total amount due" },
            TemplateFieldSpec { key: "payment_url", kind: "string", required: false, description: "Optional payment link rendered as QR code" },
        ],
        sample_data: sample_invoice,
        blueprint: TemplateBlueprint::Document(build_invoice),
    },
    ZCraftTemplateDescriptor {
        id: "resume",
        label: "Executive Resume / CV",
        category: "career",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "Modern 2-column executive CV with contact/skills sidebar, portfolio QR code, and structured experience cards.",
        keywords: &["resume", "cv", "curriculum", "vitae", "career", "hiring", "portfolio", "job"],
        fields: &[
            TemplateFieldSpec { key: "name", kind: "string", required: false, description: "Candidate full name" },
            TemplateFieldSpec { key: "role", kind: "string", required: false, description: "Target title or headline" },
            TemplateFieldSpec { key: "summary", kind: "string", required: false, description: "Executive profile summary" },
            TemplateFieldSpec { key: "skills", kind: "string[]", required: false, description: "Core technical or leadership skills" },
            TemplateFieldSpec { key: "experience", kind: "string[][]", required: false, description: "Roles: [[Role · Company (Dates), Impact summary]]" },
            TemplateFieldSpec { key: "portfolio_url", kind: "string", required: false, description: "Optional portfolio URL encoded as QR code" },
        ],
        sample_data: sample_resume,
        blueprint: TemplateBlueprint::Document(build_resume),
    },
    ZCraftTemplateDescriptor {
        id: "executive_report",
        label: "Executive Report (Cover + TOC + Chart)",
        category: "executive",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "Publication-grade report with dedicated cover page, 2-pass clickable Table of Contents, KPI card, native vector chart, and recommendations.",
        keywords: &["report", "executive", "annual", "quarterly", "whitepaper", "analysis", "audit", "findings"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Report title" },
            TemplateFieldSpec { key: "subtitle", kind: "string", required: false, description: "Report subtitle" },
            TemplateFieldSpec { key: "summary", kind: "string", required: false, description: "Executive summary narrative" },
            TemplateFieldSpec { key: "kpis", kind: "pair[]", required: false, description: "KPI rows: [[metric, value]]" },
            TemplateFieldSpec { key: "chart", kind: "object", required: false, description: "Optional chart spec ({ kind, title, categories, series })" },
            TemplateFieldSpec { key: "recommendations", kind: "string[]", required: false, description: "Ordered strategic recommendations" },
        ],
        sample_data: sample_executive_report,
        blueprint: TemplateBlueprint::Document(build_executive_report),
    },
    ZCraftTemplateDescriptor {
        id: "proposal",
        label: "Client Project Proposal",
        category: "sales",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "Commercial proposal with executive scope card, phased deliverables & pricing table, and dual sign-off blocks.",
        keywords: &["proposal", "sow", "statement", "work", "bid", "client", "scope", "pricing"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Proposal title" },
            TemplateFieldSpec { key: "client", kind: "string", required: false, description: "Client organization name" },
            TemplateFieldSpec { key: "overview", kind: "string", required: false, description: "Executive scope overview" },
            TemplateFieldSpec { key: "objectives", kind: "string[]", required: false, description: "Key project objectives" },
            TemplateFieldSpec { key: "deliverables", kind: "string[][]", required: false, description: "Table rows: [[phase, timeline, deliverables, fee]]" },
            TemplateFieldSpec { key: "investment_total", kind: "string", required: false, description: "Total project investment" },
        ],
        sample_data: sample_proposal,
        blueprint: TemplateBlueprint::Document(build_proposal),
    },
    ZCraftTemplateDescriptor {
        id: "contract_nda",
        label: "Mutual NDA / Legal Agreement",
        category: "legal",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "Structured bilateral agreement with party cards, key legal terms, numbered clauses, and signature blocks (redline-ready).",
        keywords: &["contract", "nda", "agreement", "legal", "confidential", "msa", "terms", "clause"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Agreement title" },
            TemplateFieldSpec { key: "effective_date", kind: "string", required: false, description: "Effective date" },
            TemplateFieldSpec { key: "party_a", kind: "string", required: false, description: "First party legal name" },
            TemplateFieldSpec { key: "party_b", kind: "string", required: false, description: "Second party legal name" },
            TemplateFieldSpec { key: "clauses", kind: "string[][]", required: false, description: "Clauses: [[clause_heading, clause_text]]" },
        ],
        sample_data: sample_contract_nda,
        blueprint: TemplateBlueprint::Document(build_contract_nda),
    },
    ZCraftTemplateDescriptor {
        id: "technical_spec",
        label: "Technical RFC / Architecture Spec",
        category: "engineering",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "Engineering RFC / PRD with metadata table, design callout, native LaTeX↔OMML equation, syntax code block, and verification checklist.",
        keywords: &["spec", "rfc", "prd", "architecture", "design", "engineering", "technical", "api"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "RFC or specification title" },
            TemplateFieldSpec { key: "metadata", kind: "pair[]", required: false, description: "Spec metadata pairs: [[key, value]]" },
            TemplateFieldSpec { key: "problem", kind: "string", required: false, description: "Problem statement" },
            TemplateFieldSpec { key: "architecture", kind: "string", required: false, description: "Proposed design invariant" },
            TemplateFieldSpec { key: "equation", kind: "string", required: false, description: "Optional LaTeX formula" },
            TemplateFieldSpec { key: "code", kind: "string", required: false, description: "Optional interface code snippet" },
            TemplateFieldSpec { key: "checklist", kind: "task[]", required: false, description: "Verification items: [{ text, checked }]" },
        ],
        sample_data: sample_technical_spec,
        blueprint: TemplateBlueprint::Document(build_technical_spec),
    },
    ZCraftTemplateDescriptor {
        id: "meeting_brief",
        label: "Executive Meeting Brief",
        category: "operations",
        formats: PDF_AND_DOCX,
        default_theme_id: DEFAULT_PRINT_THEME_ID,
        description: "Crisp 1-page sync brief capturing attendees, accented key decisions card, discussion summary, and owner-tagged action checklist.",
        keywords: &["meeting", "minutes", "brief", "notes", "sync", "agenda", "standup", "decisions"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Meeting title" },
            TemplateFieldSpec { key: "date", kind: "string", required: false, description: "Meeting date" },
            TemplateFieldSpec { key: "attendees", kind: "string", required: false, description: "Participant names" },
            TemplateFieldSpec { key: "decisions", kind: "string[]", required: false, description: "Key decisions made" },
            TemplateFieldSpec { key: "action_items", kind: "task[]", required: false, description: "Action items: [{ text, checked }]" },
        ],
        sample_data: sample_meeting_brief,
        blueprint: TemplateBlueprint::Document(build_meeting_brief),
    },
    ZCraftTemplateDescriptor {
        id: "pitch_deck",
        label: "Startup / Investor Pitch Deck",
        category: "executive",
        formats: PPTX_ONLY,
        default_theme_id: DEFAULT_DECK_THEME_ID,
        description: "6-slide investor deck: Hero Cover → Problem/Solution → Traction KPIs → Growth Chart → Timeline Roadmap → The Ask.",
        keywords: &["pitch", "investor", "fundraising", "startup", "seed", "series", "deck", "slides"],
        fields: &[
            TemplateFieldSpec { key: "company", kind: "string", required: false, description: "Company name" },
            TemplateFieldSpec { key: "tagline", kind: "string", required: false, description: "One-line positioning statement" },
            TemplateFieldSpec { key: "problem_points", kind: "string[]", required: false, description: "Left-column problem bullets" },
            TemplateFieldSpec { key: "solution_points", kind: "string[]", required: false, description: "Right-column solution bullets" },
            TemplateFieldSpec { key: "metrics", kind: "metric[]", required: false, description: "KPI cards: [{ label, value, delta? }]" },
            TemplateFieldSpec { key: "roadmap", kind: "diagram_item[]", required: false, description: "Timeline milestones: [{ title, metric?, detail? }]" },
        ],
        sample_data: sample_pitch_deck,
        blueprint: TemplateBlueprint::Deck(build_pitch_deck),
    },
    ZCraftTemplateDescriptor {
        id: "quarterly_review",
        label: "Quarterly Business Review (QBR)",
        category: "executive",
        formats: PPTX_ONLY,
        default_theme_id: DEFAULT_DECK_THEME_ID,
        description: "5-slide executive QBR: Cover → Headline KPIs → Financial Trend Chart → Wins & Risks → 90-Day Process Plan.",
        keywords: &["qbr", "quarterly", "board", "review", "kpi", "metrics", "business", "financial"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Review title (e.g. Q4 Executive Review)" },
            TemplateFieldSpec { key: "metrics", kind: "metric[]", required: false, description: "Headline KPI cards" },
            TemplateFieldSpec { key: "chart", kind: "object", required: false, description: "Trend line/column chart spec" },
            TemplateFieldSpec { key: "wins", kind: "string[]", required: false, description: "Quarterly wins" },
            TemplateFieldSpec { key: "risks", kind: "string[]", required: false, description: "Active risks & mitigations" },
            TemplateFieldSpec { key: "next_steps", kind: "diagram_item[]", required: false, description: "Next-quarter process stages" },
        ],
        sample_data: sample_quarterly_review,
        blueprint: TemplateBlueprint::Deck(build_quarterly_review),
    },
    ZCraftTemplateDescriptor {
        id: "architecture_deck",
        label: "System Architecture Review Deck",
        category: "engineering",
        formats: PPTX_ONLY,
        default_theme_id: DEFAULT_DECK_THEME_ID,
        description: "5-slide technical deck: Cover → Process Pipeline Diagram → Benchmarks → Code Interface → 2x2 Trade-Off Matrix.",
        keywords: &["architecture", "system", "technical", "engineering", "design", "pipeline", "review", "code"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "System title" },
            TemplateFieldSpec { key: "pipeline", kind: "diagram_item[]", required: false, description: "Process flow stages" },
            TemplateFieldSpec { key: "metrics", kind: "metric[]", required: false, description: "Latency/memory guarantees" },
            TemplateFieldSpec { key: "code", kind: "string", required: false, description: "Key interface code snippet" },
            TemplateFieldSpec { key: "matrix", kind: "diagram_item[]", required: false, description: "2x2 priority/trade-off quadrants" },
        ],
        sample_data: sample_architecture_deck,
        blueprint: TemplateBlueprint::Deck(build_architecture_deck),
    },
    ZCraftTemplateDescriptor {
        id: "project_roadmap",
        label: "Product & Delivery Roadmap Deck",
        category: "operations",
        formats: PPTX_ONLY,
        default_theme_id: DEFAULT_DECK_THEME_ID,
        description: "5-slide roadmap deck: Cover → Strategic Goals → Milestone Timeline → Deliverables Ownership Table → Risks.",
        keywords: &["roadmap", "timeline", "milestones", "planning", "project", "schedule", "launch", "delivery"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Roadmap title" },
            TemplateFieldSpec { key: "goals", kind: "string[]", required: false, description: "Top-level goals" },
            TemplateFieldSpec { key: "milestones", kind: "diagram_item[]", required: false, description: "Timeline phases" },
            TemplateFieldSpec { key: "deliverables", kind: "string[][]", required: false, description: "Ownership table: [[workstream, owner, milestone, status]]" },
            TemplateFieldSpec { key: "risks", kind: "string[]", required: false, description: "Risks & mitigations" },
        ],
        sample_data: sample_project_roadmap,
        blueprint: TemplateBlueprint::Deck(build_project_roadmap),
    },
    ZCraftTemplateDescriptor {
        id: "sales_deck",
        label: "Enterprise Sales & Proposal Deck",
        category: "sales",
        formats: PPTX_ONLY,
        default_theme_id: DEFAULT_DECK_THEME_ID,
        description: "5-slide sales deck: Cover → Friction vs Value → Pricing Tiers Table → Onboarding Funnel Diagram → Customer Proof Quote.",
        keywords: &["sales", "commercial", "demo", "pricing", "enterprise", "onboarding", "funnel", "gtm"],
        fields: &[
            TemplateFieldSpec { key: "title", kind: "string", required: false, description: "Deck headline" },
            TemplateFieldSpec { key: "pain_points", kind: "string[]", required: false, description: "Customer friction points" },
            TemplateFieldSpec { key: "value_props", kind: "string[]", required: false, description: "Solution value propositions" },
            TemplateFieldSpec { key: "pricing_rows", kind: "string[][]", required: false, description: "Pricing table: [[tier, capacity, capabilities, investment]]" },
            TemplateFieldSpec { key: "funnel", kind: "diagram_item[]", required: false, description: "Onboarding funnel stages" },
            TemplateFieldSpec { key: "quote", kind: "string", required: false, description: "Customer testimonial quote" },
        ],
        sample_data: sample_sales_deck,
        blueprint: TemplateBlueprint::Deck(build_sales_deck),
    },
];
