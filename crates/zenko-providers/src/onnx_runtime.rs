//! Shared dynamic ONNX Runtime loader, pure-Rust `.npy`/`.npz` tensor reader,
//! and English G2P utilities for Zenko's in-process local STT & TTS models.
//!
//! Zero Python, zero build-time binary downloads, zero OpenSSL.

use flate2::read::DeflateDecoder;
use half::f16;
use misaki_rs::{G2P, Language};
use ort::{
    session::{Session, builder::GraphOptimizationLevel},
    value::{DynValue, TensorElementType},
};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use zenko_core::{
    Result, VOICE_ONNX_RUNTIME_LIB_CANDIDATES, VOICE_ORT_CONFIG_INTRA_ALLOW_SPINNING,
    VOICE_ORT_CONFIG_X64_QUANT_PRECISION, ZenkoError,
};

static ORT_INIT_RESULT: OnceLock<std::result::Result<String, String>> = OnceLock::new();

/// Ensures the host's dynamic `libonnxruntime` shared library is initialized once.
pub fn ensure_onnx_runtime_loaded() -> Result<()> {
    let res = ORT_INIT_RESULT.get_or_init(|| {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(env_path) = std::env::var("ORT_DYLIB_PATH") {
            let trimmed = env_path.trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed));
            }
        }
        for &c in VOICE_ONNX_RUNTIME_LIB_CANDIDATES {
            candidates.push(PathBuf::from(c));
        }

        let mut last_err = String::new();
        for cand in &candidates {
            let exists_or_bare = !cand.to_string_lossy().contains('/') || cand.is_file();
            if !exists_or_bare {
                continue;
            }
            match ort::init_from(cand) {
                Ok(builder) => {
                    builder.commit();
                    return Ok(cand.display().to_string());
                }
                Err(e) => {
                    last_err = format!("{}: {e}", cand.display());
                }
            }
        }
        Err(format!(
            "ONNX Runtime shared library (`libonnxruntime.so`) could not be loaded (last error: {last_err}). Install `libonnxruntime` or set `ORT_DYLIB_PATH`."
        ))
    });

    match res {
        Ok(_) => Ok(()),
        Err(msg) => Err(ZenkoError::Provider(msg.clone())),
    }
}

/// Optimal bounded CPU thread count for local audio inference on laptop/desktop CPUs.
pub fn optimal_audio_cpu_threads() -> usize {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    (cores / 2).clamp(2, 6)
}

/// Controls ONNX Runtime x64 quantization precision behavior per model family.
/// - `SafeInt8Avx2`: enables `session.x64quantprecision = "1"` to avoid 16-bit `vpmaddubsw`
///   saturation on dynamic QInt8 `MatMulInteger` weights on non-VNNI AVX2 CPUs.
/// - `Standard`: disables `session.x64quantprecision` (`"0"`), required for opset-21 INT4
///   block-quantized `DequantizeLinear` graphs (e.g. Kitten-TTS-2 Mini INT4) where ORT 1.23's
///   Level3 + `x64quantprecision=1` fusion overflows fp16 block scales on AVX2 CPUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxQuantPrecision {
    SafeInt8Avx2,
    Standard,
}

impl OnnxQuantPrecision {
    const fn ort_flag(self) -> &'static str {
        match self {
            Self::SafeInt8Avx2 => "1",
            Self::Standard => "0",
        }
    }
}

/// Builds an optimized CPU `ort::session::Session` with an explicit intra-op thread count,
/// declarative quantization precision mode, and zero idle thread spinning.
pub fn build_cpu_session_configured(
    model_path: &Path,
    intra_threads: usize,
    quant_precision: OnnxQuantPrecision,
) -> Result<Session> {
    ensure_onnx_runtime_loaded()?;
    let mut builder = Session::builder()
        .map_err(|e| ZenkoError::Provider(format!("ORT session builder failed: {e}")))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| ZenkoError::Provider(format!("ORT opt level failed: {e}")))?
        .with_intra_threads(intra_threads.max(1))
        .map_err(|e| ZenkoError::Provider(format!("ORT intra_threads failed: {e}")))?
        .with_inter_threads(1)
        .map_err(|e| ZenkoError::Provider(format!("ORT inter_threads failed: {e}")))?
        .with_config_entry(VOICE_ORT_CONFIG_X64_QUANT_PRECISION, quant_precision.ort_flag())
        .map_err(|e| ZenkoError::Provider(format!("ORT x64quantprecision failed: {e}")))?
        .with_config_entry(VOICE_ORT_CONFIG_INTRA_ALLOW_SPINNING, "0")
        .map_err(|e| ZenkoError::Provider(format!("ORT allow_spinning failed: {e}")))?;
    builder.commit_from_file(model_path).map_err(|e| {
        ZenkoError::Provider(format!(
            "failed loading ONNX model `{}`: {e}",
            model_path.display()
        ))
    })
}

/// Builds an optimized CPU `ort::session::Session` with an explicit intra-op thread count,
/// overflow-free AVX2 INT8 quantization precision, and zero idle thread spinning.
pub fn build_cpu_session_with_threads(model_path: &Path, intra_threads: usize) -> Result<Session> {
    build_cpu_session_configured(model_path, intra_threads, OnnxQuantPrecision::SafeInt8Avx2)
}

/// Builds an optimized CPU `ort::session::Session` from a local `.onnx` file.
pub fn build_cpu_session(model_path: &Path) -> Result<Session> {
    build_cpu_session_configured(
        model_path,
        optimal_audio_cpu_threads(),
        OnnxQuantPrecision::SafeInt8Avx2,
    )
}

/// Extracts an `f32` flat vector from either a Float32 or Float16 ONNX output tensor.
pub fn extract_f32_vec(val: &DynValue) -> Result<(Vec<i64>, Vec<f32>)> {
    match val.dtype() {
        ort::value::ValueType::Tensor {
            ty: TensorElementType::Float16,
            ..
        } => {
            let (shape, data) = val
                .try_extract_tensor::<f16>()
                .map_err(|e| ZenkoError::Provider(format!("f16 tensor extract failed: {e}")))?;
            let dims: Vec<i64> = shape.iter().copied().collect();
            let floats: Vec<f32> = data.iter().map(|v| v.to_f32()).collect();
            Ok((dims, floats))
        }
        _ => {
            let (shape, data) = val
                .try_extract_tensor::<f32>()
                .map_err(|e| ZenkoError::Provider(format!("f32 tensor extract failed: {e}")))?;
            let dims: Vec<i64> = shape.iter().copied().collect();
            Ok((dims, data.to_vec()))
        }
    }
}

/// Reads a flat little-endian float32 binary file (used by Chotu & Kokoro ONNX voice vectors).
pub fn load_raw_f32_bin(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading `{}`: {e}", path.display())))?;
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return Err(ZenkoError::Provider(format!(
            "invalid raw f32 binary length {} in `{}`",
            bytes.len(),
            path.display()
        )));
    }
    let mut out = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(out)
}

/// Pure-Rust NumPy `.npy` (v1/v2/v3) little-endian float32 / float16 tensor parser.
pub fn parse_npy_f32(bytes: &[u8]) -> Result<(Vec<usize>, Vec<f32>)> {
    if bytes.len() < 10 || &bytes[0..6] != b"\x93NUMPY" {
        return Err(ZenkoError::Provider("invalid .npy magic header".into()));
    }
    let major = bytes[6];
    let (hdr_len, hdr_start) = match major {
        1 => (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10usize),
        2 | 3 => {
            if bytes.len() < 12 {
                return Err(ZenkoError::Provider("truncated .npy v2 header".into()));
            }
            (
                u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
                12usize,
            )
        }
        other => {
            return Err(ZenkoError::Provider(format!(
                "unsupported .npy major version {other}"
            )));
        }
    };
    let data_start = hdr_start.saturating_add(hdr_len);
    if data_start > bytes.len() {
        return Err(ZenkoError::Provider("truncated .npy header body".into()));
    }
    let header = std::str::from_utf8(&bytes[hdr_start..data_start])
        .map_err(|_| ZenkoError::Provider("non-UTF8 .npy header".into()))?;

    let is_f16 = header.contains("'<f2'") || header.contains("\"<f2\"");
    let is_f32 = header.contains("'<f4'")
        || header.contains("\"<f4\"")
        || header.contains("'f4'")
        || header.contains("\"f4\"");
    if !is_f32 && !is_f16 {
        return Err(ZenkoError::Provider(format!(
            "unsupported .npy dtype in header: {header}"
        )));
    }

    let shape_key = header
        .find("'shape'")
        .or_else(|| header.find("\"shape\""))
        .ok_or_else(|| ZenkoError::Provider("missing shape in .npy header".into()))?;
    let after_key = &header[shape_key..];
    let open_p = after_key
        .find('(')
        .ok_or_else(|| ZenkoError::Provider("missing shape '(' in .npy header".into()))?;
    let close_p = after_key[open_p..]
        .find(')')
        .ok_or_else(|| ZenkoError::Provider("missing shape ')' in .npy header".into()))?;
    let shape_inner = &after_key[open_p + 1..open_p + close_p];
    let mut dims = Vec::new();
    for part in shape_inner.split(',') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            let d = trimmed
                .parse::<usize>()
                .map_err(|_| ZenkoError::Provider(format!("invalid .npy dim `{trimmed}`")))?;
            dims.push(d);
        }
    }

    let raw = &bytes[data_start..];
    let floats = match is_f16 {
        true => raw
            .chunks_exact(2)
            .map(|c| f16::from_le_bytes([c[0], c[1]]).to_f32())
            .collect(),
        false => raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    };
    Ok((dims, floats))
}

/// Pure-Rust NumPy `.npz` (ZIP of `.npy` arrays, stored or DEFLATE-compressed) loader.
pub fn load_npz_f32_arrays(path: &Path) -> Result<HashMap<String, (Vec<usize>, Vec<f32>)>> {
    let bytes = std::fs::read(path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading `{}`: {e}", path.display())))?;
    let mut arrays = HashMap::new();
    let mut pos = 0usize;

    while pos + 46 <= bytes.len() {
        let Some(rel) = bytes[pos..].windows(4).position(|w| w == b"PK\x01\x02") else {
            break;
        };
        let cd = pos + rel;
        if cd + 46 > bytes.len() {
            break;
        }
        let method = u16::from_le_bytes([bytes[cd + 10], bytes[cd + 11]]);
        let comp_size = u32::from_le_bytes([
            bytes[cd + 20],
            bytes[cd + 21],
            bytes[cd + 22],
            bytes[cd + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[cd + 28], bytes[cd + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[cd + 30], bytes[cd + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[cd + 32], bytes[cd + 33]]) as usize;
        let local_off = u32::from_le_bytes([
            bytes[cd + 42],
            bytes[cd + 43],
            bytes[cd + 44],
            bytes[cd + 45],
        ]) as usize;

        let name_start = cd + 46;
        let name_end = name_start.saturating_add(name_len).min(bytes.len());
        let name = std::str::from_utf8(&bytes[name_start..name_end]).unwrap_or("");
        if let Some(stem) = name.strip_suffix(".npy")
            && local_off + 30 <= bytes.len()
        {
            let l_name = u16::from_le_bytes([bytes[local_off + 26], bytes[local_off + 27]]) as usize;
            let l_extra =
                u16::from_le_bytes([bytes[local_off + 28], bytes[local_off + 29]]) as usize;
            let data_start = local_off
                .saturating_add(30)
                .saturating_add(l_name)
                .saturating_add(l_extra);
            let data_end = data_start.saturating_add(comp_size);
            if data_end <= bytes.len() {
                let slice = &bytes[data_start..data_end];
                let npy_buf: Vec<u8> = match method {
                    0 => slice.to_vec(),
                    8 => {
                        let mut dec = DeflateDecoder::new(slice);
                        let mut out = Vec::new();
                        if dec.read_to_end(&mut out).is_ok() {
                            out
                        } else {
                            Vec::new()
                        }
                    }
                    _ => Vec::new(),
                };
                if !npy_buf.is_empty()
                    && let Ok(parsed) = parse_npy_f32(&npy_buf)
                {
                    arrays.insert(stem.to_ascii_lowercase(), parsed);
                }
            }
        }
        pos = name_end
            .saturating_add(extra_len)
            .saturating_add(comment_len)
            .max(cd + 4);
    }

    if arrays.is_empty() {
        return Err(ZenkoError::Provider(format!(
            "no float32 .npy voice arrays found in `{}`",
            path.display()
        )));
    }
    Ok(arrays)
}

/// Declarative longest-match English grapheme-to-IPA rules for OOV words (proper nouns,
/// identifiers, neologisms) where dictionary G2P would otherwise spell the word letter-by-letter.
/// Ordered longest-prefix first so trigraphs and digraphs match deterministically without regex.
const OOV_G2P_MULTI_RULES: &[(&str, &str)] = &[
    ("tion", "ʃən"),
    ("sion", "ʒən"),
    ("ough", "oʊ"),
    ("eigh", "eɪ"),
    ("igh", "aɪ"),
    ("tch", "tʃ"),
    ("dge", "dʒ"),
    ("sch", "sk"),
    ("ing", "ɪŋ"),
    ("ank", "æŋk"),
    ("ink", "ɪŋk"),
    ("unk", "ʌŋk"),
    ("enk", "ɛŋk"),
    ("onk", "ɑŋk"),
    ("ch", "tʃ"),
    ("sh", "ʃ"),
    ("th", "θ"),
    ("ph", "f"),
    ("wh", "w"),
    ("ck", "k"),
    ("qu", "kw"),
    ("ng", "ŋ"),
    ("nk", "ŋk"),
    ("kn", "n"),
    ("wr", "ɹ"),
    ("ee", "iː"),
    ("ea", "iː"),
    ("oo", "uː"),
    ("ou", "aʊ"),
    ("ow", "oʊ"),
    ("ai", "eɪ"),
    ("ay", "eɪ"),
    ("ei", "eɪ"),
    ("ey", "iː"),
    ("oi", "ɔɪ"),
    ("oy", "ɔɪ"),
    ("au", "ɔː"),
    ("aw", "ɔː"),
    ("oa", "oʊ"),
    ("ue", "uː"),
    ("ui", "uː"),
    ("ie", "iː"),
    ("ar", "ɑːɹ"),
    ("er", "ɜːɹ"),
    ("ir", "ɜːɹ"),
    ("or", "ɔːɹ"),
    ("ur", "ɜːɹ"),
];

const fn is_ascii_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

/// Pure-Rust deterministic rule-based English grapheme-to-IPA phonemizer for OOV words.
/// Emits Misaki/Kokoro-compatible IPA with primary stress on the first vowel nucleus.
pub fn phonemize_oov_rule_based(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len * 2 + 4);
    let mut stressed = false;
    let mut i = 0usize;

    let push_vowel = |out: &mut String, stressed: &mut bool, ipa: &str| {
        if !*stressed {
            out.push('ˈ');
            *stressed = true;
        }
        out.push_str(ipa);
    };

    while i < len {
        let rest = &lower[i..];

        // 1. Longest-prefix multi-letter grapheme table match.
        if let Some(&(pat, ipa)) = OOV_G2P_MULTI_RULES
            .iter()
            .find(|&&(pat, _)| rest.starts_with(pat))
        {
            if pat.as_bytes().first().copied().is_some_and(is_ascii_vowel) {
                push_vowel(&mut out, &mut stressed, ipa);
            } else {
                out.push_str(ipa);
            }
            i += pat.len();
            continue;
        }

        // 2. Collapse doubled identical consonants (e.g. "tt" -> "t").
        if i + 1 < len && bytes[i] == bytes[i + 1] && !is_ascii_vowel(bytes[i]) {
            i += 1;
            continue;
        }

        // 3. Single-letter contextual grapheme-to-IPA mapping.
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        let at_end = i + 1 == len;
        let followed_by_c_silent_e =
            i + 2 < len && !is_ascii_vowel(bytes[i + 1]) && bytes[i + 2] == b'e' && i + 3 == len;

        match b {
            b'a' => push_vowel(
                &mut out,
                &mut stressed,
                match (followed_by_c_silent_e, at_end) {
                    (true, _) => "eɪ",
                    (false, true) => "ə",
                    (false, false) => "æ",
                },
            ),
            b'e' => {
                // Word-final silent 'e' when an earlier vowel nucleus already exists.
                if !(at_end && stressed && len >= 3) {
                    push_vowel(
                        &mut out,
                        &mut stressed,
                        match (followed_by_c_silent_e, at_end) {
                            (true, _) | (false, true) => "iː",
                            (false, false) => "ɛ",
                        },
                    );
                }
            }
            b'i' => push_vowel(
                &mut out,
                &mut stressed,
                match (followed_by_c_silent_e, at_end) {
                    (true, _) => "aɪ",
                    (false, true) => "iː",
                    (false, false) => "ɪ",
                },
            ),
            b'o' => push_vowel(
                &mut out,
                &mut stressed,
                match (followed_by_c_silent_e, at_end) {
                    (true, _) | (false, true) => "oʊ",
                    (false, false) => "ɑ",
                },
            ),
            b'u' => push_vowel(
                &mut out,
                &mut stressed,
                match (followed_by_c_silent_e, at_end) {
                    (true, _) | (false, true) => "uː",
                    (false, false) => "ʌ",
                },
            ),
            b'y' => match i == 0 {
                true => out.push('j'),
                false => push_vowel(
                    &mut out,
                    &mut stressed,
                    match at_end {
                        true => "iː",
                        false => "ɪ",
                    },
                ),
            },
            b'b' => out.push('b'),
            b'c' => out.push(match matches!(next, Some(b'e' | b'i' | b'y')) {
                true => 's',
                false => 'k',
            }),
            b'd' => out.push('d'),
            b'f' => out.push('f'),
            b'g' => out.push_str(match matches!(next, Some(b'e' | b'i' | b'y')) {
                true => "dʒ",
                false => "ɡ",
            }),
            b'h' => out.push('h'),
            b'j' => out.push_str("dʒ"),
            b'k' => out.push('k'),
            b'l' => out.push('l'),
            b'm' => out.push('m'),
            b'n' => out.push('n'),
            b'p' => out.push('p'),
            b'q' => out.push('k'),
            b'r' => out.push('ɹ'),
            b's' => out.push('s'),
            b't' => out.push('t'),
            b'v' => out.push('v'),
            b'w' => out.push('w'),
            b'x' => out.push_str("ks"),
            b'z' => out.push('z'),
            _ => {}
        }
        i += 1;
    }
    out
}

/// Resolves a single ASCII alphabetic token through optional lexicon -> `misaki-rs` without
/// allowing letter-by-letter spelling fallback (returns `None` when `misaki-rs` spelled it out).
fn lookup_known_word_ipa(
    g2p: &mut G2P,
    lexicon: Option<&HashMap<String, String>>,
    word: &str,
) -> Option<String> {
    let lower = word.to_ascii_lowercase();
    if let Some(dict) = lexicon
        && let Some(ph) = dict.get(&lower)
    {
        return Some(ph.clone());
    }
    let (ph, _) = g2p.g2p(word).ok()?;
    let trimmed = ph.trim();
    if trimmed.is_empty() || trimmed.contains(' ') {
        return None;
    }
    Some(trimmed.to_string())
}

/// Resolves a single alphabetic word cleanly:
/// 1. Lexicon or clean `misaki-rs` hit (`!contains(' ')`).
/// 2. Preserves all-caps acronyms (`API`, `CLI`, `SQL`) via `misaki-rs` letter spelling.
/// 3. Attempts deterministic compound-word decomposition (`hard` + `coding`, `work` + `tree`)
///    where both halves are known dictionary words.
/// 4. Falls back to rule-based English G2P (`Zenko` -> `zˈɛŋkoʊ`) instead of robotic spelling.
fn phonemize_word_smart(
    g2p: &mut G2P,
    lexicon: Option<&HashMap<String, String>>,
    word: &str,
) -> String {
    if let Some(known) = lookup_known_word_ipa(g2p, lexicon, word) {
        return known;
    }

    // Keep true all-caps acronyms (e.g. API, CPU, SQL) spelled out naturally.
    let is_acronym = word.len() >= 2
        && word.len() <= 5
        && word.bytes().all(|b| b.is_ascii_uppercase());
    if is_acronym || word.len() < 3 {
        return g2p
            .g2p(word)
            .map(|(ph, _)| ph.trim().to_string())
            .unwrap_or_else(|_| phonemize_oov_rule_based(word));
    }

    // Attempt clean compound decomposition into two known dictionary words (len >= 3 each).
    if word.is_ascii() && word.len() >= 6 {
        let lower = word.to_ascii_lowercase();
        let mut best: Option<String> = None;
        for split in 3..=(lower.len() - 3) {
            let (left, right) = lower.split_at(split);
            if let (Some(l_ipa), Some(r_ipa)) = (
                lookup_known_word_ipa(g2p, lexicon, left),
                lookup_known_word_ipa(g2p, lexicon, right),
            ) {
                // Demote primary stress on the right constituent to secondary stress (`ˌ`).
                let r_demoted = r_ipa.replacen('ˈ', "ˌ", 1);
                best = Some(format!("{l_ipa}{r_demoted}"));
                break;
            }
        }
        if let Some(compound) = best {
            return compound;
        }
    }

    phonemize_oov_rule_based(word)
}

/// Converts English text to Misaki IPA phonemes using pure-Rust `misaki-rs`,
/// optionally preferring a model-shipped CMU/Misaki lexicon (`cmu_misaki_us.json`),
/// with automatic compound-word decomposition and deterministic rule-based G2P for OOV words
/// so proper nouns and technical terms are spoken naturally instead of spelled letter-by-letter.
pub fn phonemize_english(
    g2p_us: &mut Option<G2P>,
    g2p_gb: &mut Option<G2P>,
    lexicon: Option<&HashMap<String, String>>,
    text: &str,
    is_gb: bool,
) -> Result<String> {
    let g2p = match is_gb {
        true => g2p_gb.get_or_insert_with(|| G2P::new(Language::EnglishGB)),
        false => g2p_us.get_or_insert_with(|| G2P::new(Language::EnglishUS)),
    };

    let mut out = String::with_capacity(text.len() * 2);
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphabetic() || chars[i] == '\'') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push_str(&phonemize_word_smart(g2p, lexicon, &word));
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ',')
            {
                i += 1;
            }
            let num_tok: String = chars[start..i].iter().collect();
            if let Ok((ph, _)) = g2p.g2p(&num_tok) {
                out.push_str(ph.trim());
            }
        } else {
            out.push(c);
            i += 1;
        }
    }

    if !out.trim().is_empty() {
        return Ok(out);
    }

    let (phonemes, _) = g2p
        .g2p(text)
        .map_err(|e| ZenkoError::Provider(format!("English G2P failed: {e}")))?;
    Ok(phonemes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oov_english_g2p_pronounces_proper_nouns_and_splits_compounds_without_spelling() {
        let mut g2p_us = None;
        let mut g2p_gb = None;
        let ph = phonemize_english(
            &mut g2p_us,
            &mut g2p_gb,
            None,
            "Zenko builds deterministic native Rust tools with zero hardcoding.",
            false,
        )
        .expect("phonemize");
        // Neither "Zenko" nor "hardcoding" should ever collapse into double-spaced letter spelling.
        assert!(
            !ph.contains("  "),
            "OOV words must not fall back to letter-by-letter spelling: {ph}"
        );
        // "Zenko" resolves via rule-based G2P to "zˈɛŋkoʊ" (not "zˈi  ˈiː  ˈɛn...")
        assert!(
            ph.starts_with("zˈɛŋkoʊ"),
            "expected natural spoken Zenko phoneme prefix, got: {ph}"
        );
        // All-caps acronyms stay spelled out cleanly.
        let acro = phonemize_english(&mut g2p_us, &mut g2p_gb, None, "Use CLI", false)
            .expect("phonemize acronym");
        assert!(!acro.trim().is_empty());
    }
}
