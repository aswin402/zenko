//! Cross-platform pure-Rust font discovery + exact TrueType/OpenType glyph metric measurement
//! (`ttf-parser` + `krilla::text::Font`). Zero hardcoded single paths; zero monospace guesses.

use crate::constants::{
    ENV_ZCRAFT_FONT_DIR, MONO_REGULAR_CANDIDATES, SANS_BOLD_CANDIDATES, SANS_ITALIC_CANDIDATES,
    SANS_REGULAR_CANDIDATES, SYSTEM_FONT_DIRS,
};
use crate::error::{ZCraftError, ZCraftResult};
use krilla::Data;
use krilla::text::Font;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ttf_parser::Face;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Regular,
    Bold,
    Italic,
    Mono,
}

#[derive(Clone)]
pub struct LoadedFont {
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
    pub krilla: Font,
}

impl LoadedFont {
    fn from_bytes(path: String, raw: Vec<u8>) -> ZCraftResult<Self> {
        // Validate face metrics before passing to krilla
        let _ = Face::parse(&raw, 0).map_err(|e| {
            ZCraftError::font(
                format!("invalid font file `{path}`: {e}"),
                "Provide a valid TrueType (.ttf) or OpenType (.otf) font file.",
            )
        })?;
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
        })
    }

    /// Measures exact horizontal advance width in PDF points using real font glyph metrics.
    pub fn measure_width_pt(&self, size_pt: f32, text: &str) -> f32 {
        let Ok(face) = Face::parse(&self.bytes, 0) else {
            return (text.chars().count() as f32) * size_pt * 0.54;
        };
        let upem = f32::from(face.units_per_em().max(1));
        let scale = size_pt / upem;
        let fallback_adv = face
            .glyph_index('n')
            .and_then(|gid| face.glyph_hor_advance(gid))
            .map_or(upem * 0.52, f32::from);

        let mut total_units = 0.0_f32;
        for ch in text.chars() {
            let adv = face
                .glyph_index(ch)
                .and_then(|gid| face.glyph_hor_advance(gid))
                .map_or(fallback_adv, f32::from);
            total_units += adv;
        }
        total_units * scale
    }

    /// Deterministically wraps `text` to `max_width_pt` without splitting UTF-8 characters.
    pub fn wrap_text(&self, size_pt: f32, text: &str, max_width_pt: f32) -> Vec<String> {
        let limit = max_width_pt.max(size_pt * 2.0);
        let mut out = Vec::new();

        for raw_line in text.split('\n') {
            let trimmed = raw_line.trim_end();
            if trimmed.is_empty() {
                out.push(String::new());
                continue;
            }
            let mut current = String::new();
            for word in trimmed.split_whitespace() {
                if current.is_empty() {
                    if self.measure_width_pt(size_pt, word) <= limit {
                        current.push_str(word);
                    } else {
                        push_broken_token(self, size_pt, word, limit, &mut current, &mut out);
                    }
                    continue;
                }
                let candidate = format!("{current} {word}");
                if self.measure_width_pt(size_pt, &candidate) <= limit {
                    current = candidate;
                } else {
                    out.push(std::mem::take(&mut current));
                    if self.measure_width_pt(size_pt, word) <= limit {
                        current.push_str(word);
                    } else {
                        push_broken_token(self, size_pt, word, limit, &mut current, &mut out);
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

    /// Wraps preformatted code preserving leading indentation and splitting long lines cleanly.
    pub fn wrap_code(&self, size_pt: f32, code: &str, max_width_pt: f32) -> Vec<String> {
        let limit = max_width_pt.max(size_pt * 4.0);
        let mut out = Vec::new();
        for raw_line in code.split('\n') {
            let clean = raw_line.replace('\t', "    ");
            if self.measure_width_pt(size_pt, &clean) <= limit {
                out.push(clean);
                continue;
            }
            let mut chunk = String::new();
            for ch in clean.chars() {
                chunk.push(ch);
                if self.measure_width_pt(size_pt, &chunk) > limit && chunk.chars().count() > 1 {
                    let popped = chunk.pop();
                    out.push(std::mem::take(&mut chunk));
                    if let Some(c) = popped {
                        chunk.push(c);
                    }
                }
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
) {
    for ch in token.chars() {
        current.push(ch);
        if font.measure_width_pt(size_pt, current) > limit && current.chars().count() > 1 {
            let popped = current.pop();
            out.push(std::mem::take(current));
            if let Some(c) = popped {
                current.push(c);
            }
        }
    }
}

#[derive(Clone)]
pub struct FontBundle {
    pub regular: LoadedFont,
    pub bold: LoadedFont,
    pub italic: LoadedFont,
    pub mono: LoadedFont,
}

impl FontBundle {
    pub fn load_system() -> ZCraftResult<Self> {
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
    for candidate in candidates {
        for dir in dirs {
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
