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

/// Acoustic forced-alignment of spoken transcript words onto real voiced speech islands
/// detected inside `audio` between `[start_sec, end_sec]` (detects 15 ms RMS speech islands
/// separated by pauses >= 65 ms and maps syllable/phoneme weights proportionally across voiced time).
pub fn align_transcript_to_forced_words(
    transcript: &str,
    audio: &DecodedMonoAudio,
    start_sec: f64,
    end_sec: f64,
) -> Vec<CaptionWord> {
    let tokens: Vec<&str> = transcript.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let s0 = start_sec.max(0.0);
    let e0 = end_sec.max(s0 + 0.1);
    if audio.samples.is_empty() || audio.sample_rate == 0 {
        return proportional_word_timings(&tokens, s0, e0);
    }

    let sr = f64::from(audio.sample_rate);
    let frame_samples = ((sr * 0.015).round() as usize).max(32); // 15 ms VAD frame
    let i_start = ((s0 * sr).floor() as usize).min(audio.samples.len());
    let i_end = ((e0 * sr).ceil() as usize).min(audio.samples.len());
    if i_end <= i_start + frame_samples * 2 {
        return proportional_word_timings(&tokens, s0, e0);
    }

    // 1. Compute 15 ms RMS energy envelope + adaptive speech threshold
    let mut rms_frames = Vec::new();
    let mut max_rms = 0.0_f32;
    let mut pos = i_start;
    while pos + frame_samples <= i_end {
        let mut sq = 0.0_f64;
        for &s in &audio.samples[pos..pos + frame_samples] {
            sq += f64::from(s) * f64::from(s);
        }
        let rms = (sq / (frame_samples as f64)).sqrt() as f32;
        if rms > max_rms {
            max_rms = rms;
        }
        rms_frames.push(rms);
        pos += frame_samples;
    }
    if max_rms < 0.012 || rms_frames.is_empty() {
        return proportional_word_timings(&tokens, s0, e0);
    }

    // 2. Extract voiced islands (bridging brief consonants/plosives < 65 ms)
    let thresh = (max_rms * 0.14).max(0.015);
    let mut voiced: Vec<bool> = rms_frames.iter().map(|&r| r >= thresh).collect();
    let bridge_frames = 4usize; // 60 ms
    let mut fi = 0usize;
    while fi < voiced.len() {
        if !voiced[fi] {
            let st = fi;
            while fi < voiced.len() && !voiced[fi] {
                fi += 1;
            }
            if st > 0 && fi < voiced.len() && (fi - st) <= bridge_frames {
                for slot in &mut voiced[st..fi] {
                    *slot = true;
                }
            }
        } else {
            fi += 1;
        }
    }

    let mut islands: Vec<(f64, f64)> = Vec::new();
    fi = 0;
    while fi < voiced.len() {
        if voiced[fi] {
            let st = fi;
            while fi < voiced.len() && voiced[fi] {
                fi += 1;
            }
            let t_a = s0 + ((st * frame_samples) as f64) / sr;
            let t_b = (s0 + ((fi * frame_samples) as f64) / sr).min(e0);
            if t_b > t_a + 0.025 {
                islands.push((t_a, t_b));
            }
        } else {
            fi += 1;
        }
    }
    if islands.is_empty() {
        return proportional_word_timings(&tokens, s0, e0);
    }

    // 3. Merge smallest inter-island gaps if there are more islands than words
    while islands.len() > tokens.len() && islands.len() > 1 {
        let mut best_gap = f64::INFINITY;
        let mut best_idx = 0usize;
        for idx in 0..islands.len() - 1 {
            let gap = islands[idx + 1].0 - islands[idx].1;
            if gap < best_gap {
                best_gap = gap;
                best_idx = idx;
            }
        }
        islands[best_idx].1 = islands[best_idx + 1].1;
        islands.remove(best_idx + 1);
    }

    // 4. Partition words across voiced islands so zero words ever straddle a silence gap
    let weights: Vec<f64> = tokens.iter().map(|w| estimate_word_phoneme_weight(w)).collect();
    let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
    let total_voiced_sec: f64 = islands.iter().map(|(a, b)| b - a).sum::<f64>().max(0.05);
    let n = tokens.len();
    let m = islands.len();

    let mut pw = vec![0.0_f64; n + 1];
    for i in 0..n {
        pw[i + 1] = pw[i] + weights[i];
    }
    let island_fracs: Vec<f64> = islands
        .iter()
        .map(|&(a, b)| (b - a) / total_voiced_sec)
        .collect();

    let mut bounds: Vec<(usize, usize)> = Vec::with_capacity(m);
    if m == 1 {
        bounds.push((0, n));
    } else if m * n * n <= 2_000_000 {
        // Exact DP minimizing squared proportion mismatch across every voiced island
        let mut dp = vec![vec![f64::INFINITY; n + 1]; m + 1];
        let mut back = vec![vec![0usize; n + 1]; m + 1];
        dp[0][0] = 0.0;
        for j in 1..=m {
            let k_min = j;
            let k_max = n - (m - j);
            let target_f = island_fracs[j - 1];
            for k in k_min..=k_max {
                let p_min = j - 1;
                let mut best_cost = f64::INFINITY;
                let mut best_prev = p_min;
                for prev in p_min..k {
                    let prev_cost = dp[j - 1][prev];
                    if !prev_cost.is_finite() {
                        continue;
                    }
                    let w_f = (pw[k] - pw[prev]) / total_w;
                    let diff = w_f - target_f;
                    let cost = prev_cost + diff * diff;
                    if cost < best_cost {
                        best_cost = cost;
                        best_prev = prev;
                    }
                }
                dp[j][k] = best_cost;
                back[j][k] = best_prev;
            }
        }
        let mut rev = Vec::with_capacity(m);
        let mut cur = n;
        for j in (1..=m).rev() {
            let prev = back[j][cur];
            rev.push((prev, cur));
            cur = prev;
        }
        rev.reverse();
        bounds = rev;
    } else {
        // O(N + M) monotonic cumulative-fraction partition for very long transcripts
        let mut cum_i = 0.0_f64;
        let mut start_w = 0usize;
        for (j, &frac) in island_fracs.iter().enumerate() {
            cum_i += frac;
            let remaining_islands = m - 1 - j;
            let end_w = if remaining_islands == 0 {
                n
            } else {
                let max_k = n - remaining_islands;
                let mut k = (start_w + 1).min(max_k);
                while k < max_k && (pw[k] / total_w) < cum_i {
                    k += 1;
                }
                k
            };
            bounds.push((start_w, end_w));
            start_w = end_w;
        }
    }

    let mut out = Vec::with_capacity(n);
    for (&(a, b), &(w_start, w_end)) in islands.iter().zip(bounds.iter()) {
        let span = (b - a).max(0.03);
        let island_w = (pw[w_end] - pw[w_start]).max(1e-6);
        let mut cursor = a;
        for i in w_start..w_end {
            let dur = span * (weights[i] / island_w);
            let we = if i + 1 == w_end { b } else { (cursor + dur).min(b) };
            out.push(CaptionWord {
                text: tokens[i].to_string(),
                start_sec: cursor as f32,
                end_sec: we.max(cursor + 0.02) as f32,
            });
            cursor = we;
        }
    }
    out
}

/// Converts aligned word timings into compact `CaptionCue` phrases suitable for `.srt` or timelines.
pub fn words_to_caption_cues(words: &[CaptionWord], max_words_per_cue: usize) -> Vec<CaptionCue> {
    let pages = create_tiktok_caption_pages(words, max_words_per_cue, 48);
    pages
        .into_iter()
        .map(|p| CaptionCue {
            start_sec: p.start_sec,
            end_sec: p.end_sec,
            text: p
                .words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect()
}

fn estimate_word_phoneme_weight(word: &str) -> f64 {
    let mut syllables = 0usize;
    let mut prev_vowel = false;
    for ch in word.chars() {
        let is_v = matches!(
            ch.to_ascii_lowercase(),
            'a' | 'e' | 'i' | 'o' | 'u' | 'y'
        );
        if is_v && !prev_vowel {
            syllables += 1;
        }
        prev_vowel = is_v;
    }
    let chars = word.chars().filter(|c| c.is_alphanumeric()).count();
    let base = ((syllables.max(1) as f64) * 2.2 + (chars as f64) * 0.45).max(1.8);
    let punct_pause = if word.ends_with(['.', '!', '?']) {
        2.4
    } else if word.ends_with([',', ';', ':']) {
        1.2
    } else {
        0.0
    };
    base + punct_pause
}

fn proportional_word_timings(tokens: &[&str], start: f64, end: f64) -> Vec<CaptionWord> {
    let span = (end - start).max(0.1);
    let weights: Vec<f64> = tokens.iter().map(|w| estimate_word_phoneme_weight(w)).collect();
    let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
    let mut cursor = start;
    let mut out = Vec::with_capacity(tokens.len());
    for (tok, w) in tokens.iter().zip(weights.into_iter()) {
        let dur = span * (w / total_w);
        out.push(CaptionWord {
            text: (*tok).to_string(),
            start_sec: cursor as f32,
            end_sec: (cursor + dur) as f32,
        });
        cursor += dur;
    }
    out
}

/// Splits a `CaptionCue` into word-level `CaptionWord` timings using acoustic forced alignment
/// onto real voiced speech islands when `audio` is provided, or phoneme-weighted fallback otherwise.
pub fn align_cue_to_words(cue: &CaptionCue, audio: Option<&DecodedMonoAudio>) -> Vec<CaptionWord> {
    let start = f64::from(cue.start_sec.max(0.0));
    let end = f64::from(cue.end_sec.max(cue.start_sec + 0.1));
    if let Some(a) = audio {
        return align_transcript_to_forced_words(&cue.text, a, start, end);
    }
    let tokens: Vec<&str> = cue.text.split_whitespace().collect();
    proportional_word_timings(&tokens, start, end)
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
