//! Cross-platform pure-Rust font discovery + exact TrueType/OpenType glyph metric measurement
//! (`ttf-parser` + `krilla::text::Font`).
//!
//! Performance & Low-RAM design:
//! - Process-wide `OnceLock<RwLock<...>>` cache keyed by `ZENKO_ZCRAFT_FONT_DIR` eliminates
//!   repeated `/usr/share/fonts` tree walks and TTF reloads across calls.
//! - Precomputed `[f32; 128]` ASCII horizontal-advance table turns `measure_width_pt` into O(1)
//!   array lookups with zero per-word `Face::parse` calls.
//! - Linear O(N) `wrap_text` & `wrap_code` accumulate advance widths incrementally with zero
//!   intermediate `format!` allocations.

use crate::constants::{
    ENV_ZCRAFT_FONT_DIR, MONO_REGULAR_CANDIDATES, SANS_BOLD_CANDIDATES, SANS_ITALIC_CANDIDATES,
    SANS_REGULAR_CANDIDATES, SYSTEM_FONT_DIRS,
};
use crate::error::{ZCraftError, ZCraftResult};
use krilla::Data;
use krilla::text::Font;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use ttf_parser::Face;

const COMMON_TYPOGRAPHIC_CHARS: &[char] = &[
    '–', '—', '•', '…', '‘', '’', '“', '”', '€', '™', '→', '←', '↔', '≥', '≤', '≠', '≈', '∞',
    '✓', '✗', '☑', '☐', '−',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Regular,
    Bold,
    Italic,
    Mono,
}

struct FontMetrics {
    upem: f32,
    fallback_adv: f32,
    latin1_adv: [f32; 256],
    common_punct_adv: HashMap<char, f32>,
}

#[derive(Clone)]
pub struct LoadedFont {
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
    pub krilla: Font,
    metrics: Arc<FontMetrics>,
}

impl LoadedFont {
    fn from_bytes(path: String, raw: Vec<u8>) -> ZCraftResult<Self> {
        let face = Face::parse(&raw, 0).map_err(|e| {
            ZCraftError::font(
                format!("invalid font file `{path}`: {e}"),
                "Provide a valid TrueType (.ttf) or OpenType (.otf) font file.",
            )
        })?;
        let upem = f32::from(face.units_per_em().max(1));
        let fallback_adv = face
            .glyph_index('n')
            .and_then(|gid| face.glyph_hor_advance(gid))
            .map_or(upem * 0.52, f32::from);

        let mut latin1_adv = [fallback_adv; 256];
        for (code, slot) in latin1_adv.iter_mut().enumerate() {
            if code < 0x20 {
                *slot = 0.0;
                continue;
            }
            if let Some(ch) = char::from_u32(code as u32)
                && let Some(gid) = face.glyph_index(ch)
                && let Some(adv) = face.glyph_hor_advance(gid)
            {
                *slot = f32::from(adv);
            }
        }
        let mut common_punct_adv = HashMap::with_capacity(COMMON_TYPOGRAPHIC_CHARS.len());
        for &ch in COMMON_TYPOGRAPHIC_CHARS {
            let adv = face
                .glyph_index(ch)
                .and_then(|gid| face.glyph_hor_advance(gid))
                .map_or(fallback_adv, f32::from);
            common_punct_adv.insert(ch, adv);
        }

        let bytes = Arc::new(raw);
        let data: Data = bytes.clone().into();
        let krilla = Font::new(data, 0).ok_or_else(|| {
            ZCraftError::font(
                format!("krilla failed to load font `{path}`"),
                "Provide an uncompressed `.ttf` or `.otf` font face.",
            )
        })?;
        Ok(Self {
            path,
            bytes,
            krilla,
            metrics: Arc::new(FontMetrics {
                upem,
                fallback_adv,
                latin1_adv,
                common_punct_adv,
            }),
        })
    }

    #[inline]
    fn scale_for(&self, size_pt: f32) -> f32 {
        size_pt / self.metrics.upem
    }

    /// Measures exact horizontal advance width in PDF points using precomputed Latin-1 (`0..256`)
    /// and common typographic punctuation advances (`·`, `–`, `—`, `•`, `“`, `”`, `…`, `€`, etc.)
    /// in O(1) without re-parsing the TTF binary, falling back to lazy `Face::parse` only for
    /// rare uncached Unicode codepoints.
    pub fn measure_width_pt(&self, size_pt: f32, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let scale = self.scale_for(size_pt);
        let latin1 = &self.metrics.latin1_adv;
        if text.is_ascii() {
            let mut total = 0.0_f32;
            for &b in text.as_bytes() {
                total += latin1[usize::from(b)];
            }
            return total * scale;
        }

        let mut lazy_face: Option<Option<Face<'_>>> = None;
        let mut total = 0.0_f32;
        for ch in text.chars() {
            total += self.char_advance_units(ch, &mut lazy_face);
        }
        total * scale
    }

    #[inline]
    fn char_advance_units<'a>(&'a self, ch: char, lazy_face: &mut Option<Option<Face<'a>>>) -> f32 {
        let cp = ch as u32;
        if cp < 256 {
            self.metrics.latin1_adv[cp as usize]
        } else if let Some(&adv) = self.metrics.common_punct_adv.get(&ch) {
            adv
        } else {
            let face_opt = lazy_face.get_or_insert_with(|| Face::parse(&self.bytes, 0).ok());
            face_opt
                .as_ref()
                .and_then(|f| f.glyph_index(ch).and_then(|gid| f.glyph_hor_advance(gid)))
                .map_or(self.metrics.fallback_adv, f32::from)
        }
    }

    /// Deterministically wraps `text` to `max_width_pt` in linear O(N) time with zero intermediate
    /// `format!` allocations and without splitting UTF-8 characters.
    pub fn wrap_text(&self, size_pt: f32, text: &str, max_width_pt: f32) -> Vec<String> {
        let limit = max_width_pt.max(size_pt * 2.0);
        let scale = self.scale_for(size_pt);
        let space_w = self.metrics.latin1_adv[b' ' as usize] * scale;
        let mut out = Vec::new();

        for raw_line in text.split('\n') {
            let trimmed = raw_line.trim_end();
            if trimmed.is_empty() {
                out.push(String::new());
                continue;
            }
            let mut current = String::new();
            let mut cur_w = 0.0_f32;
            for word in trimmed.split_whitespace() {
                let word_w = self.measure_width_pt(size_pt, word);
                if current.is_empty() {
                    if word_w <= limit {
                        current.push_str(word);
                        cur_w = word_w;
                    } else {
                        cur_w = push_broken_token(self, size_pt, word, limit, &mut current, &mut out);
                    }
                    continue;
                }
                if cur_w + space_w + word_w <= limit {
                    current.push(' ');
                    current.push_str(word);
                    cur_w += space_w + word_w;
                } else {
                    out.push(std::mem::take(&mut current));
                    if word_w <= limit {
                        current.push_str(word);
                        cur_w = word_w;
                    } else {
                        cur_w = push_broken_token(self, size_pt, word, limit, &mut current, &mut out);
                    }
                }
            }
            if !current.is_empty() {
                out.push(current);
            }
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// Wraps preformatted code in linear O(N) time preserving leading indentation cleanly.
    pub fn wrap_code(&self, size_pt: f32, code: &str, max_width_pt: f32) -> Vec<String> {
        let limit = max_width_pt.max(size_pt * 4.0);
        let scale = self.scale_for(size_pt);
        let mut out = Vec::new();
        let mut lazy_face: Option<Option<Face<'_>>> = None;
        for raw_line in code.split('\n') {
            let clean = raw_line.replace('\t', "    ");
            if self.measure_width_pt(size_pt, &clean) <= limit {
                out.push(clean);
                continue;
            }
            let mut chunk = String::new();
            let mut chunk_w = 0.0_f32;
            for ch in clean.chars() {
                let ch_w = self.char_advance_units(ch, &mut lazy_face) * scale;
                if chunk_w + ch_w > limit && !chunk.is_empty() {
                    out.push(std::mem::take(&mut chunk));
                    chunk_w = 0.0;
                }
                chunk.push(ch);
                chunk_w += ch_w;
            }
            if !chunk.is_empty() {
                out.push(chunk);
            }
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }
}

fn push_broken_token(
    font: &LoadedFont,
    size_pt: f32,
    token: &str,
    limit: f32,
    current: &mut String,
    out: &mut Vec<String>,
) -> f32 {
    let scale = font.scale_for(size_pt);
    let mut lazy_face: Option<Option<Face<'_>>> = None;
    let mut cur_w = 0.0_f32;
    for ch in token.chars() {
        let ch_w = font.char_advance_units(ch, &mut lazy_face) * scale;
        if cur_w + ch_w > limit && !current.is_empty() {
            out.push(std::mem::take(current));
            cur_w = 0.0;
        }
        current.push(ch);
        cur_w += ch_w;
    }
    cur_w
}

#[derive(Clone)]
pub struct FontBundle {
    pub regular: LoadedFont,
    pub bold: LoadedFont,
    pub italic: LoadedFont,
    pub mono: LoadedFont,
}

static SYSTEM_FONT_CACHE: OnceLock<RwLock<Option<(Option<String>, FontBundle)>>> = OnceLock::new();

impl FontBundle {
    /// Loads (or returns the cached) system TrueType/OpenType font bundle.
    /// Automatically refreshes if `ZENKO_ZCRAFT_FONT_DIR` changes.
    pub fn load_system() -> ZCraftResult<Self> {
        let env_key = std::env::var(ENV_ZCRAFT_FONT_DIR)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let cache = SYSTEM_FONT_CACHE.get_or_init(|| RwLock::new(None));
        if let Ok(guard) = cache.read()
            && let Some((cached_key, bundle)) = guard.as_ref()
            && *cached_key == env_key
        {
            return Ok(bundle.clone());
        }

        let loaded = Self::load_system_uncached()?;
        if let Ok(mut guard) = cache.write() {
            if let Some((cached_key, bundle)) = guard.as_ref()
                && *cached_key == env_key
            {
                return Ok(bundle.clone());
            }
            *guard = Some((env_key, loaded.clone()));
        }
        Ok(loaded)
    }

    fn load_system_uncached() -> ZCraftResult<Self> {
        let search_dirs = collect_font_dirs();

        let regular = find_and_load(&search_dirs, SANS_REGULAR_CANDIDATES)
            .or_else(|| find_any_ttf_fallback(&search_dirs))
            .ok_or_else(|| {
                ZCraftError::font(
                    "no TrueType/OpenType system fonts found for PDF typography",
                    format!(
                        "Install Liberation/DejaVu/Noto fonts or set `{ENV_ZCRAFT_FONT_DIR}` to a directory containing `.ttf` fonts."
                    ),
                )
            })?;

        let bold = find_and_load(&search_dirs, SANS_BOLD_CANDIDATES).unwrap_or_else(|| regular.clone());
        let italic =
            find_and_load(&search_dirs, SANS_ITALIC_CANDIDATES).unwrap_or_else(|| regular.clone());
        let mono =
            find_and_load(&search_dirs, MONO_REGULAR_CANDIDATES).unwrap_or_else(|| regular.clone());

        Ok(Self {
            regular,
            bold,
            italic,
            mono,
        })
    }

    pub fn face(&self, role: FontRole) -> &LoadedFont {
        match role {
            FontRole::Regular => &self.regular,
            FontRole::Bold => &self.bold,
            FontRole::Italic => &self.italic,
            FontRole::Mono => &self.mono,
        }
    }

    pub fn loaded_paths(&self) -> Vec<String> {
        let mut paths = vec![self.regular.path.clone()];
        for candidate in [&self.bold.path, &self.italic.path, &self.mono.path] {
            if !paths.contains(candidate) {
                paths.push(candidate.clone());
            }
        }
        paths
    }
}

fn collect_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(custom) = std::env::var(ENV_ZCRAFT_FONT_DIR) {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for rel in [".local/share/fonts", ".fonts", "Library/Fonts"] {
            let p = PathBuf::from(&home).join(rel);
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    for dir in SYSTEM_FONT_DIRS {
        let p = PathBuf::from(dir);
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

fn find_and_load(dirs: &[PathBuf], candidates: &[&str]) -> Option<LoadedFont> {
    // Iterate directories outer so user `ZENKO_ZCRAFT_FONT_DIR` always takes priority over system fonts.
    for dir in dirs {
        for candidate in candidates {
            if let Some(found) = find_file_in_tree(dir, candidate, 3)
                && let Ok(bytes) = std::fs::read(&found)
                && let Ok(loaded) = LoadedFont::from_bytes(found.display().to_string(), bytes)
            {
                return Some(loaded);
            }
        }
    }
    None
}

fn find_file_in_tree(dir: &Path, filename: &str, depth: usize) -> Option<PathBuf> {
    let direct = dir.join(filename);
    if direct.is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(filename))
            {
                return Some(path);
            }
        } else if path.is_dir()
            && let Some(found) = find_file_in_tree(&path, filename, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

fn find_any_ttf_fallback(dirs: &[PathBuf]) -> Option<LoadedFont> {
    for dir in dirs {
        if let Some(found) = find_first_ttf(dir, 3)
            && let Ok(bytes) = std::fs::read(&found)
            && let Ok(loaded) = LoadedFont::from_bytes(found.display().to_string(), bytes)
        {
            return Some(loaded);
        }
    }
    None
}

fn find_first_ttf(dir: &Path, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let is_ttf = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ttf"));
            if is_ttf {
                return Some(path);
            }
        } else if depth > 0
            && path.is_dir()
            && let Some(found) = find_first_ttf(&path, depth - 1)
        {
            return Some(found);
        }
    }
    None
}
