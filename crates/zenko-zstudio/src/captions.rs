//! Word-Level Karaoke & TikTok-Style Captions + Zero-Regex `.srt` / `.vtt` Import & Export
//! (`@remotion/captions` + HyperFrames kinetic caption workflows in 100% pure Rust).

use crate::audio_dsp::DecodedMonoAudio;
use crate::timeline::CaptionCue;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Visual styling preset for burned-in timeline captions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionStyle {
    /// Clean bottom-third neutral surface pill with accent hairline border.
    #[default]
    LowerThird,
    /// Word-by-word highlighted pill where the active spoken word pops in accent color.
    KaraokePill,
    /// High-impact centered 1–3 word punchy title with spring pop on active phrase (Reels/Shorts).
    KineticSlam,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptionWord {
    pub text: String,
    pub start_sec: f32,
    pub end_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptionPage {
    pub start_sec: f32,
    pub end_sec: f32,
    pub words: Vec<CaptionWord>,
}

/// Parses an `.srt` subtitle string into timed `CaptionCue`s with zero regexes.
pub fn parse_srt(input: &str) -> Vec<CaptionCue> {
    parse_subtitle_blocks(input)
}

/// Parses a WebVTT (`.vtt`) subtitle string into timed `CaptionCue`s with zero regexes.
pub fn parse_vtt(input: &str) -> Vec<CaptionCue> {
    parse_subtitle_blocks(input)
}

fn parse_subtitle_blocks(input: &str) -> Vec<CaptionCue> {
    let cleaned = input.trim_start_matches('\u{FEFF}');
    let mut cues = Vec::new();
    let mut lines = cleaned.lines().peekable();

    while let Some(raw_line) = lines.next() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("WEBVTT") || line.starts_with("NOTE") {
            continue;
        }
        let timing_line = if line.contains("-->") {
            line
        } else if lines.peek().is_some_and(|next| next.contains("-->")) {
            lines.next().map(str::trim).unwrap_or("")
        } else {
            continue;
        };

        let Some((lhs, rhs_full)) = timing_line.split_once("-->") else {
            continue;
        };
        let rhs = rhs_full.split_whitespace().next().unwrap_or("");
        let (Some(start_sec), Some(end_sec)) = (parse_timestamp_sec(lhs), parse_timestamp_sec(rhs))
        else {
            continue;
        };

        let mut text_lines = Vec::new();
        while let Some(next_raw) = lines.next() {
            let trimmed = next_raw.trim();
            if trimmed.is_empty() {
                break;
            }
            let stripped = strip_subtitle_markup(trimmed);
            if !stripped.is_empty() {
                text_lines.push(stripped);
            }
        }
        let text = text_lines.join(" ");
        if !text.is_empty() && end_sec > start_sec {
            cues.push(CaptionCue {
                start_sec: start_sec as f32,
                end_sec: end_sec as f32,
                text,
            });
        }
    }
    cues
}

fn parse_timestamp_sec(raw: &str) -> Option<f64> {
    let clean = raw.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.as_slice() {
        [hh, mm, ss] => {
            let h: f64 = hh.parse().ok()?;
            let m: f64 = mm.parse().ok()?;
            let s: f64 = ss.parse().ok()?;
            Some((h * 3600.0 + m * 60.0 + s).max(0.0))
        }
        [mm, ss] => {
            let m: f64 = mm.parse().ok()?;
            let s: f64 = ss.parse().ok()?;
            Some((m * 60.0 + s).max(0.0))
        }
        _ => None,
    }
}

fn strip_subtitle_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// Serializes timed `CaptionCue`s back to standard SubRip (`.srt`) format.
pub fn serialize_srt(cues: &[CaptionCue]) -> String {
    let mut out = String::with_capacity(cues.len() * 64);
    for (idx, cue) in cues.iter().enumerate() {
        let _ = writeln!(out, "{}", idx + 1);
        let _ = writeln!(
            out,
            "{} --> {}",
            format_srt_timestamp(f64::from(cue.start_sec.max(0.0))),
            format_srt_timestamp(f64::from(cue.end_sec.max(cue.start_sec + 0.05)))
        );
        let _ = writeln!(out, "{}", cue.text.trim());
        out.push('\n');
    }
    out
}

fn format_srt_timestamp(sec: f64) -> String {
    let total_ms = (sec.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// Splits a `CaptionCue` into word-level `CaptionWord` timings weighted by character/syllable
/// length — optionally tightened onto real vocal energy bounds when `audio` is provided!
pub fn align_cue_to_words(cue: &CaptionCue, audio: Option<&DecodedMonoAudio>) -> Vec<CaptionWord> {
    let tokens: Vec<&str> = cue.text.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut start = f64::from(cue.start_sec.max(0.0));
    let mut end = f64::from(cue.end_sec.max(cue.start_sec + 0.1));

    // When audio is present, trim leading/trailing silence inside this cue window so word pops align tightly.
    if let Some(a) = audio
        && !a.samples.is_empty()
        && a.sample_rate > 0
    {
        let sr = f64::from(a.sample_rate);
        let s_idx = ((start * sr).floor() as usize).min(a.samples.len());
        let e_idx = ((end * sr).ceil() as usize).min(a.samples.len());
        if e_idx > s_idx + 64 {
            let mut first_voiced = None;
            let mut last_voiced = None;
            for (rel, &sample) in a.samples[s_idx..e_idx].iter().enumerate() {
                if sample.abs() > 0.025 {
                    if first_voiced.is_none() {
                        first_voiced = Some(s_idx + rel);
                    }
                    last_voiced = Some(s_idx + rel);
                }
            }
            if let (Some(fv), Some(lv)) = (first_voiced, last_voiced)
                && lv > fv + 32
            {
                start = (fv as f64) / sr;
                end = (lv as f64) / sr;
            }
        }
    }

    let span = (end - start).max(0.1);
    let weights: Vec<f64> = tokens
        .iter()
        .map(|w| {
            let base = (w.chars().count() as f64).max(2.0);
            let punct_pause = if w.ends_with(['.', '!', '?']) {
                3.5
            } else if w.ends_with([',', ';', ':']) {
                1.8
            } else {
                0.0
            };
            base + punct_pause
        })
        .collect();
    let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
    let mut cursor = start;
    let mut out = Vec::with_capacity(tokens.len());
    for (tok, w) in tokens.into_iter().zip(weights.into_iter()) {
        let dur = span * (w / total_w);
        out.push(CaptionWord {
            text: tok.to_string(),
            start_sec: cursor as f32,
            end_sec: (cursor + dur) as f32,
        });
        cursor += dur;
    }
    out
}

/// Paginates word-level timings into punchy TikTok/Reels/Shorts pages
/// (Remotion `createTikTokStyleCaptions` equivalent in pure Rust).
pub fn create_tiktok_caption_pages(
    words: &[CaptionWord],
    max_words_per_page: usize,
    max_chars_per_page: usize,
) -> Vec<CaptionPage> {
    let max_w = max_words_per_page.clamp(1, 10);
    let max_c = max_chars_per_page.clamp(8, 64);
    let mut pages = Vec::new();
    let mut cur: Vec<CaptionWord> = Vec::new();
    let mut cur_chars = 0usize;

    for w in words {
        let w_len = w.text.chars().count();
        let next_chars = cur_chars + if cur.is_empty() { w_len } else { w_len + 1 };
        let ends_sentence = cur
            .last()
            .is_some_and(|prev| prev.text.ends_with(['.', '!', '?']));
        if !cur.is_empty() && (cur.len() >= max_w || next_chars > max_c || ends_sentence) {
            let start_sec = cur.first().map_or(0.0, |x| x.start_sec);
            let end_sec = cur.last().map_or(start_sec, |x| x.end_sec);
            pages.push(CaptionPage {
                start_sec,
                end_sec,
                words: std::mem::take(&mut cur),
            });
            cur_chars = 0;
        }
        cur_chars += if cur.is_empty() { w_len } else { w_len + 1 };
        cur.push(w.clone());
    }
    if !cur.is_empty() {
        let start_sec = cur.first().map_or(0.0, |x| x.start_sec);
        let end_sec = cur.last().map_or(start_sec, |x| x.end_sec);
        pages.push(CaptionPage {
            start_sec,
            end_sec,
            words: cur,
        });
    }
    pages
}
