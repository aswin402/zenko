//! Pure-Rust Group-32 Symmetric 4-Bit (`Q4_0`) `Model2Vec` Local Neural Embedding Engine
//! & Cached 4-Bit Token-Level `ColBERT MaxSim` Reranker (zero Python, zero ONNX, zero `.unwrap()`).
//!
//! Runs distilled `MinishLab` static embedding models (`potion-base-2M`, `potion-base-4M`,
//! `potion-base-8M`, `potion-retrieval-32M`) locally on CPU at `< 20 µs/query` in `~4.5 MB` RAM:
//! - Streams HuggingFace `model.safetensors` (`F32` / `F16` / `BF16`) directly into 4-bit RAM
//!   (`~6.4×` smaller than FP32, `> 0.995` cosine fidelity) without holding the FP32 matrix.
//! - Supports compact single-file `.m2v4` binary cache persistence for `< 5 ms` cold startup.
//! - Gracefully absent when no local model directory is installed (falls back to lexical `TurboQuant`).

use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use zenko_core::{
    MODEL2VEC_DEFAULT_SUBDIR, MODEL2VEC_ENV_PATH, MODEL2VEC_M2V4_CACHE_FILE, MODEL2VEC_M2V4_MAGIC,
    MODEL2VEC_MAXSIM_DOC_WORDS, MODEL2VEC_MAXSIM_NOISE_FLOOR, MODEL2VEC_MAXSIM_QUERY_WORDS,
    MODEL2VEC_Q4_GROUP_SIZE, Result, ZenkoError,
};

static GLOBAL_MODEL2VEC: OnceLock<Option<Arc<Model2VecModel>>> = OnceLock::new();

/// Lazily loads and caches a process-wide local `Model2Vec-Q4` model if configured via
/// `ZENKO_MODEL2VEC_PATH` or present under `~/.zenko/models/model2vec/`.
pub fn global_model2vec() -> Option<Arc<Model2VecModel>> {
    GLOBAL_MODEL2VEC
        .get_or_init(|| discover_local_model2vec(None).map(Arc::new))
        .clone()
}

/// Attempts to load a local `Model2Vec-Q4` model from `explicit_path`, `ZENKO_MODEL2VEC_PATH`,
/// or `<data_dir>/models/model2vec/`. Returns `None` cleanly when no model is installed.
pub fn discover_local_model2vec(explicit_path: Option<&Path>) -> Option<Model2VecModel> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = explicit_path {
        candidates.push(p.to_path_buf());
    }
    if let Ok(env_p) = std::env::var(MODEL2VEC_ENV_PATH) {
        let trimmed = env_p.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
    {
        candidates.push(home.join(".zenko").join(MODEL2VEC_DEFAULT_SUBDIR));
    }

    for path in candidates {
        if path.is_file() {
            if let Ok(m) = Model2VecModel::load_q4(&path) {
                return Some(m);
            }
        } else if path.is_dir() {
            let cache_file = path.join(MODEL2VEC_M2V4_CACHE_FILE);
            if cache_file.is_file()
                && let Ok(m) = Model2VecModel::load_q4(&cache_file)
            {
                return Some(m);
            }
            if path.join("model.safetensors").is_file()
                && path.join("tokenizer.json").is_file()
                && let Ok(m) = Model2VecModel::load_dir(&path)
            {
                let _ = m.save_q4(&cache_file);
                return Some(m);
            }
        }
    }
    None
}

/// Group-32 symmetric 4-bit quantized static neural embedding model (`Model2Vec` compatible).
#[derive(Debug, Clone)]
pub struct Model2VecModel {
    vocab_size: usize,
    dim: usize,
    packed_row_bytes: usize,
    blocks_per_row: usize,
    packed_weights: Vec<u8>,
    block_scales: Vec<f32>,
    vocab: HashMap<String, usize>,
    continuing_prefix: String,
    lowercase: bool,
    normalize: bool,
    ignored_ids: Vec<usize>,
    model_name: String,
}

impl Model2VecModel {
    /// Loads a HuggingFace `Model2Vec` directory (`tokenizer.json`, `model.safetensors`, optional
    /// `config.json`), streaming weights directly into Group-32 4-bit RAM.
    pub fn load_dir(dir: &Path) -> Result<Self> {
        let tok_path = dir.join("tokenizer.json");
        let st_path = dir.join("model.safetensors");
        let cfg_path = dir.join("config.json");

        let normalize = match cfg_path.is_file() {
            true => fs::read_to_string(&cfg_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("normalize").and_then(Value::as_bool))
                .unwrap_or(true),
            false => true,
        };

        let tok_raw = fs::read_to_string(&tok_path).map_err(|e| {
            ZenkoError::Storage(format!("failed reading {}: {e}", tok_path.display()))
        })?;
        let tok_json: Value = serde_json::from_str(&tok_raw).map_err(|e| {
            ZenkoError::Storage(format!("invalid tokenizer.json in {}: {e}", dir.display()))
        })?;
        let (vocab, continuing_prefix, lowercase, ignored_ids) = parse_hf_tokenizer(&tok_json)?;

        let (vocab_size, dim, packed_row_bytes, blocks_per_row, packed_weights, block_scales) =
            load_safetensors_as_q4(&st_path)?;

        let model_name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("model2vec")
            .to_string();

        Ok(Self {
            vocab_size,
            dim,
            packed_row_bytes,
            blocks_per_row,
            packed_weights,
            block_scales,
            vocab,
            continuing_prefix,
            lowercase,
            normalize,
            ignored_ids,
            model_name,
        })
    }

    /// Builds a 4-bit quantized [`Model2VecModel`] directly from in-memory `f32` rows.
    pub fn from_vocab_and_f32(
        model_name: impl Into<String>,
        vocab_entries: Vec<(String, Vec<f32>)>,
        normalize: bool,
    ) -> Result<Self> {
        let vocab_size = vocab_entries.len();
        let dim = vocab_entries.first().map_or(0, |(_, v)| v.len());
        if vocab_size == 0 || dim == 0 {
            return Err(ZenkoError::Storage(
                "Model2Vec requires non-empty vocabulary and dimension".into(),
            ));
        }

        let packed_row_bytes = dim.div_ceil(2);
        let blocks_per_row = dim.div_ceil(MODEL2VEC_Q4_GROUP_SIZE);
        let mut packed_weights = vec![0u8; vocab_size * packed_row_bytes];
        let mut block_scales = vec![0.0f32; vocab_size * blocks_per_row];
        let mut vocab = HashMap::with_capacity(vocab_size);

        for (row_idx, (tok, vec_f32)) in vocab_entries.into_iter().enumerate() {
            if vec_f32.len() != dim {
                return Err(ZenkoError::Storage(format!(
                    "Model2Vec row {row_idx} dim mismatch: {} != {dim}",
                    vec_f32.len()
                )));
            }
            vocab.insert(tok, row_idx);
            let w_off = row_idx * packed_row_bytes;
            let s_off = row_idx * blocks_per_row;
            quantize_row_q4(
                &vec_f32,
                &mut packed_weights[w_off..w_off + packed_row_bytes],
                &mut block_scales[s_off..s_off + blocks_per_row],
            );
        }

        Ok(Self {
            vocab_size,
            dim,
            packed_row_bytes,
            blocks_per_row,
            packed_weights,
            block_scales,
            vocab,
            continuing_prefix: "##".into(),
            lowercase: true,
            normalize,
            ignored_ids: Vec::new(),
            model_name: model_name.into(),
        })
    }

    /// Persists the pre-quantized 4-bit model to a single compact `.m2v4` binary file.
    pub fn save_q4(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let mut w = BufWriter::new(File::create(path)?);
        w.write_all(MODEL2VEC_M2V4_MAGIC)?;
        w.write_all(&(self.vocab_size as u32).to_le_bytes())?;
        w.write_all(&(self.dim as u32).to_le_bytes())?;
        let flags: u8 = u8::from(self.lowercase) | (u8::from(self.normalize) << 1);
        w.write_all(&[flags])?;
        write_str_u16(&mut w, &self.model_name)?;
        write_str_u16(&mut w, &self.continuing_prefix)?;

        w.write_all(&(self.ignored_ids.len() as u32).to_le_bytes())?;
        for &id in &self.ignored_ids {
            w.write_all(&(id as u32).to_le_bytes())?;
        }

        let mut pairs: Vec<(usize, &str)> =
            self.vocab.iter().map(|(k, &v)| (v, k.as_str())).collect();
        pairs.sort_unstable_by_key(|&(id, _)| id);
        w.write_all(&(pairs.len() as u32).to_le_bytes())?;
        for (id, tok) in pairs {
            w.write_all(&(id as u32).to_le_bytes())?;
            write_str_u16(&mut w, tok)?;
        }

        w.write_all(&self.packed_weights)?;
        for &s in &self.block_scales {
            w.write_all(&s.to_le_bytes())?;
        }
        w.flush()?;
        Ok(())
    }

    /// Loads a compact `.m2v4` binary cache file in milliseconds.
    pub fn load_q4(path: &Path) -> Result<Self> {
        let mut r = BufReader::new(File::open(path)?);
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if &magic != MODEL2VEC_M2V4_MAGIC {
            return Err(ZenkoError::Storage("invalid .m2v4 magic header".into()));
        }
        let vocab_size = read_u32_le(&mut r)? as usize;
        let dim = read_u32_le(&mut r)? as usize;
        if vocab_size == 0 || dim == 0 || vocab_size > 2_000_000 || dim > 4_096 {
            return Err(ZenkoError::Storage(format!(
                "invalid .m2v4 dimensions: vocab={vocab_size}, dim={dim}"
            )));
        }
        let mut flag_buf = [0u8; 1];
        r.read_exact(&mut flag_buf)?;
        let lowercase = (flag_buf[0] & 1) != 0;
        let normalize = (flag_buf[0] & 2) != 0;

        let model_name = read_str_u16(&mut r)?;
        let continuing_prefix = read_str_u16(&mut r)?;
        let ignored_len = (read_u32_le(&mut r)? as usize).min(1_024);
        let mut ignored_ids = Vec::with_capacity(ignored_len);
        for _ in 0..ignored_len {
            ignored_ids.push(read_u32_le(&mut r)? as usize);
        }

        let vocab_entries = (read_u32_le(&mut r)? as usize).min(2_000_000);
        let mut vocab = HashMap::with_capacity(vocab_entries);
        for _ in 0..vocab_entries {
            let id = read_u32_le(&mut r)? as usize;
            let tok = read_str_u16(&mut r)?;
            vocab.insert(tok, id);
        }

        let packed_row_bytes = dim.div_ceil(2);
        let blocks_per_row = dim.div_ceil(MODEL2VEC_Q4_GROUP_SIZE);
        let mut packed_weights = vec![0u8; vocab_size * packed_row_bytes];
        r.read_exact(&mut packed_weights)?;

        let scales_len = vocab_size * blocks_per_row;
        let mut raw_scales = vec![0u8; scales_len * 4];
        r.read_exact(&mut raw_scales)?;
        let mut block_scales = Vec::with_capacity(scales_len);
        for chunk in raw_scales.chunks_exact(4) {
            block_scales.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }

        Ok(Self {
            vocab_size,
            dim,
            packed_row_bytes,
            blocks_per_row,
            packed_weights,
            block_scales,
            vocab,
            continuing_prefix,
            lowercase,
            normalize,
            ignored_ids,
            model_name,
        })
    }

    pub fn model_name(&self) -> &str {
        &self.model_name
    }

    pub const fn vocab_size(&self) -> usize {
        self.vocab_size
    }

    pub const fn dim(&self) -> usize {
        self.dim
    }

    pub const fn weight_bytes(&self) -> usize {
        self.packed_weights.len() + self.block_scales.len() * 4
    }

    /// BERT-compatible WordPiece tokenization skipping pure punctuation tokens so brackets/colons
    /// never dilute short-utterance static embeddings.
    pub fn tokenize_ids(&self, text: &str) -> Vec<usize> {
        let mut ids = Vec::with_capacity(32);
        for word in bert_pre_tokenize(text, self.lowercase) {
            if word.chars().all(|c| c.is_ascii_punctuation()) {
                continue;
            }
            if let Some(&id) = self.vocab.get(&word) {
                if !self.ignored_ids.contains(&id) {
                    ids.push(id);
                }
                continue;
            }
            let chars: Vec<char> = word.chars().collect();
            let mut start = 0usize;
            let mut word_ids = Vec::new();
            let mut matched = true;
            let mut probe = String::with_capacity(word.len() + self.continuing_prefix.len());
            while start < chars.len() {
                let mut end = chars.len();
                let mut found = None;
                while end > start {
                    probe.clear();
                    if start > 0 {
                        probe.push_str(&self.continuing_prefix);
                    }
                    for &ch in &chars[start..end] {
                        probe.push(ch);
                    }
                    if let Some(&id) = self.vocab.get(&probe) {
                        found = Some(id);
                        break;
                    }
                    end -= 1;
                }
                if let Some(id) = found {
                    word_ids.push(id);
                    start = end;
                } else {
                    matched = false;
                    break;
                }
            }
            if matched {
                for id in word_ids {
                    if !self.ignored_ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        ids
    }

    /// Embeds `text` into a mean-pooled L2-normalized `f32` semantic vector (`None` if OOV/empty).
    pub fn embed_f32(&self, text: &str) -> Option<Vec<f32>> {
        let ids = self.tokenize_ids(text);
        if ids.is_empty() || self.dim == 0 {
            return None;
        }
        let mut acc = vec![0.0f32; self.dim];
        let mut count = 0usize;
        for id in ids {
            if id < self.vocab_size {
                self.add_row_q4(id, &mut acc);
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let inv = 1.0f32 / (count as f32);
        for v in &mut acc {
            *v *= inv;
        }
        if self.normalize {
            l2_normalize_in_place(&mut acc);
        }
        match acc.iter().any(|&x| x.abs() > 1e-8) {
            true => Some(acc),
            false => None,
        }
    }

    /// Embeds a single content word (exact or WordPiece-split) into an L2-normalized vector.
    fn embed_word_q4(&self, word: &str) -> Option<Vec<f32>> {
        if self.dim == 0 || word.is_empty() {
            return None;
        }
        let mut acc = vec![0.0f32; self.dim];
        let mut count = 0usize;
        if let Some(&id) = self.vocab.get(word) {
            if !self.ignored_ids.contains(&id) && id < self.vocab_size {
                self.add_row_q4(id, &mut acc);
                count = 1;
            }
        } else {
            let chars: Vec<char> = word.chars().collect();
            let mut start = 0usize;
            let mut probe = String::with_capacity(word.len() + self.continuing_prefix.len());
            while start < chars.len() {
                let mut end = chars.len();
                let mut found = None;
                while end > start {
                    probe.clear();
                    if start > 0 {
                        probe.push_str(&self.continuing_prefix);
                    }
                    for &ch in &chars[start..end] {
                        probe.push(ch);
                    }
                    if let Some(&id) = self.vocab.get(&probe) {
                        found = Some(id);
                        break;
                    }
                    end -= 1;
                }
                if let Some(id) = found {
                    if !self.ignored_ids.contains(&id) && id < self.vocab_size {
                        self.add_row_q4(id, &mut acc);
                        count += 1;
                    }
                    start = end;
                } else {
                    break;
                }
            }
        }
        if count == 0 {
            return None;
        }
        l2_normalize_in_place(&mut acc);
        match acc.iter().any(|&x| x.abs() > 1e-8) {
            true => Some(acc),
            false => None,
        }
    }

    /// Cached 4-bit token-level `ColBERT MaxSim` late-interaction reranking over a candidate batch.
    /// Each unique document content word is unpacked and dotted against query terms once (`< 120 µs`).
    pub fn maxsim_scores(&self, query: &str, docs: &[&str]) -> Vec<f64> {
        if docs.is_empty() || self.dim == 0 {
            return vec![0.0; docs.len()];
        }
        let q_words = extract_content_words(query, self.lowercase, MODEL2VEC_MAXSIM_QUERY_WORDS);
        let q_vecs: Vec<Vec<f32>> = q_words
            .iter()
            .filter_map(|qw| self.embed_word_q4(qw))
            .collect();
        if q_vecs.is_empty() {
            return vec![0.0; docs.len()];
        }
        let q_len = q_vecs.len();
        let mut word_sim_cache: HashMap<String, Option<Vec<f32>>> = HashMap::with_capacity(256);
        let mut out = Vec::with_capacity(docs.len());
        let mut best = vec![0.0f32; q_len];
        let floor = MODEL2VEC_MAXSIM_NOISE_FLOOR;
        let denom = (1.0 - floor).max(0.01);

        for doc in docs {
            best.fill(0.0);
            let d_words = extract_content_words(doc, self.lowercase, MODEL2VEC_MAXSIM_DOC_WORDS);
            if d_words.is_empty() {
                out.push(0.0);
                continue;
            }
            for dw in d_words {
                let sims_opt = word_sim_cache.entry(dw).or_insert_with_key(|word| {
                    let dv = self.embed_word_q4(word)?;
                    let mut row = Vec::with_capacity(q_len);
                    for qv in &q_vecs {
                        let dot: f32 = qv.iter().zip(dv.iter()).map(|(a, b)| a * b).sum();
                        row.push(dot);
                    }
                    Some(row)
                });
                if let Some(sims) = sims_opt {
                    for (b, &s) in best.iter_mut().zip(sims.iter()) {
                        if s > *b {
                            *b = s;
                        }
                    }
                }
            }
            let sum: f64 = best
                .iter()
                .map(|&s| ((f64::from(s) - floor) / denom).clamp(0.0, 1.0))
                .sum();
            out.push((sum / (q_len as f64)).clamp(0.0, 1.0));
        }
        out
    }

    #[inline]
    fn add_row_q4(&self, row_idx: usize, acc: &mut [f32]) {
        let w_base = row_idx * self.packed_row_bytes;
        let s_base = row_idx * self.blocks_per_row;
        let packed = &self.packed_weights[w_base..w_base + self.packed_row_bytes];
        let scales = &self.block_scales[s_base..s_base + self.blocks_per_row];

        let mut d = 0usize;
        let mut b_idx = 0usize;
        for (blk_idx, &scale) in scales.iter().enumerate() {
            let end_d = ((blk_idx + 1) * MODEL2VEC_Q4_GROUP_SIZE).min(self.dim);
            while d + 1 < end_d {
                let byte = packed[b_idx];
                b_idx += 1;
                let lo = f32::from((byte & 0x0F) as i8 - 8);
                let hi = f32::from(((byte >> 4) & 0x0F) as i8 - 8);
                acc[d] += lo * scale;
                acc[d + 1] += hi * scale;
                d += 2;
            }
            if d < end_d {
                let byte = packed[b_idx];
                b_idx += 1;
                let lo = f32::from((byte & 0x0F) as i8 - 8);
                acc[d] += lo * scale;
                d += 1;
            }
        }
    }
}

fn quantize_row_q4(row: &[f32], packed_out: &mut [u8], scales_out: &mut [f32]) {
    let dim = row.len();
    let mut b_idx = 0usize;
    for (blk_idx, scale_slot) in scales_out.iter_mut().enumerate() {
        let start = blk_idx * MODEL2VEC_Q4_GROUP_SIZE;
        let end = (start + MODEL2VEC_Q4_GROUP_SIZE).min(dim);
        let mut max_abs = 0.0f32;
        for &v in &row[start..end] {
            let a = v.abs();
            if a > max_abs {
                max_abs = a;
            }
        }
        let scale = if max_abs > 1e-12 { max_abs / 7.0 } else { 0.0 };
        *scale_slot = scale;
        let inv = if scale > 1e-12 { 1.0 / scale } else { 0.0 };

        let mut i = start;
        while i + 1 < end {
            let q0 = ((row[i] * inv).round().clamp(-7.0, 7.0) as i8 + 8) as u8;
            let q1 = ((row[i + 1] * inv).round().clamp(-7.0, 7.0) as i8 + 8) as u8;
            packed_out[b_idx] = (q0 & 0x0F) | ((q1 & 0x0F) << 4);
            b_idx += 1;
            i += 2;
        }
        if i < end {
            let q0 = ((row[i] * inv).round().clamp(-7.0, 7.0) as i8 + 8) as u8;
            packed_out[b_idx] = (q0 & 0x0F) | (8u8 << 4);
            b_idx += 1;
        }
    }
}

fn l2_normalize_in_place(v: &mut [f32]) {
    let norm = v.iter().map(|&x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        let inv = 1.0 / norm;
        for x in v {
            *x *= inv;
        }
    }
}

fn bert_pre_tokenize(text: &str, lowercase: bool) -> Vec<String> {
    let mut out = Vec::with_capacity(24);
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else if ch.is_ascii_punctuation() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(ch.to_string());
        } else if lowercase {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn extract_content_words(text: &str, lowercase: bool, max_words: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(max_words.min(32));
    let mut cur = String::with_capacity(24);
    let push_word = |buf: &mut String, out: &mut Vec<String>| -> bool {
        if buf.len() >= 3 && !crate::algorithms::is_stopword(buf) && !out.contains(buf) {
            out.push(buf.clone());
        }
        buf.clear();
        out.len() >= max_words
    };
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if lowercase {
                for lc in ch.to_lowercase() {
                    cur.push(lc);
                }
            } else {
                cur.push(ch);
            }
        } else if !cur.is_empty() && push_word(&mut cur, &mut out) {
            return out;
        }
    }
    if !cur.is_empty() {
        let _ = push_word(&mut cur, &mut out);
    }
    out
}

type TokenizerMeta = (HashMap<String, usize>, String, bool, Vec<usize>);

fn parse_hf_tokenizer(root: &Value) -> Result<TokenizerMeta> {
    let lowercase = root
        .get("normalizer")
        .and_then(|n| n.get("lowercase"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let model = root
        .get("model")
        .ok_or_else(|| ZenkoError::Storage("tokenizer.json missing `model`".into()))?;
    let prefix = model
        .get("continuing_subword_prefix")
        .and_then(Value::as_str)
        .unwrap_or("##")
        .to_string();

    let mut vocab = HashMap::new();
    match model.get("vocab") {
        Some(Value::Object(map)) => {
            vocab.reserve(map.len());
            for (k, v) in map {
                if let Some(id) = v.as_u64() {
                    vocab.insert(k.clone(), id as usize);
                }
            }
        }
        Some(Value::Array(arr)) => {
            vocab.reserve(arr.len());
            for (idx, item) in arr.iter().enumerate() {
                if let Some(tok) = item
                    .as_array()
                    .and_then(|sub| sub.first())
                    .and_then(Value::as_str)
                    .or_else(|| item.as_str())
                {
                    vocab.insert(tok.to_string(), idx);
                }
            }
        }
        _ => {
            return Err(ZenkoError::Storage(
                "tokenizer.json missing `model.vocab`".into(),
            ));
        }
    }

    let mut ignored = Vec::new();
    for special in [
        "[PAD]", "[UNK]", "[CLS]", "[SEP]", "[MASK]", "<pad>", "<unk>",
    ] {
        if let Some(&id) = vocab.get(special)
            && !ignored.contains(&id)
        {
            ignored.push(id);
        }
    }
    if let Some(unk) = model.get("unk_token").and_then(Value::as_str)
        && let Some(&id) = vocab.get(unk)
        && !ignored.contains(&id)
    {
        ignored.push(id);
    }
    Ok((vocab, prefix, lowercase, ignored))
}

#[inline]
fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let frac = u32::from(bits & 0x03FF);
    if exp == 0 {
        if frac == 0 {
            return f32::from_bits(sign);
        }
        let mut f = frac;
        let mut e = 127 - 14;
        while (f & 0x0400) == 0 {
            f <<= 1;
            e -= 1;
        }
        f &= 0x03FF;
        return f32::from_bits(sign | (e << 23) | (f << 13));
    }
    if exp == 31 {
        return f32::from_bits(sign | (0xFF << 23) | (frac << 13));
    }
    f32::from_bits(sign | ((exp + (127 - 15)) << 23) | (frac << 13))
}

#[inline]
fn bf16_to_f32(bits: u16) -> f32 {
    f32::from_bits(u32::from(bits) << 16)
}

type LoadedQ4Tensor = (usize, usize, usize, usize, Vec<u8>, Vec<f32>);

fn load_safetensors_as_q4(path: &Path) -> Result<LoadedQ4Tensor> {
    let mut file = BufReader::new(File::open(path)?);
    let mut len_bytes = [0u8; 8];
    file.read_exact(&mut len_bytes)?;
    let header_len = u64::from_le_bytes(len_bytes) as usize;
    if header_len == 0 || header_len > 32 * 1024 * 1024 {
        return Err(ZenkoError::Storage(format!(
            "invalid safetensors header length: {header_len}"
        )));
    }
    let mut header_buf = vec![0u8; header_len];
    file.read_exact(&mut header_buf)?;
    let header: Value = serde_json::from_slice(&header_buf).map_err(|e| {
        ZenkoError::Storage(format!("invalid safetensors JSON header: {e}"))
    })?;
    let entries = header
        .as_object()
        .ok_or_else(|| ZenkoError::Storage("safetensors header is not an object".into()))?;

    let tensor_meta = entries
        .get("embeddings")
        .or_else(|| {
            entries
                .iter()
                .find(|(k, v)| {
                    k.as_str() != "__metadata__"
                        && v.get("shape")
                            .and_then(Value::as_array)
                            .is_some_and(|a| a.len() == 2)
                })
                .map(|(_, v)| v)
        })
        .ok_or_else(|| ZenkoError::Storage("no 2D embedding tensor in safetensors".into()))?;

    let dtype = tensor_meta
        .get("dtype")
        .and_then(Value::as_str)
        .unwrap_or("F32");
    let shape = tensor_meta
        .get("shape")
        .and_then(Value::as_array)
        .ok_or_else(|| ZenkoError::Storage("safetensors tensor missing shape".into()))?;
    let vocab_size = shape
        .first()
        .and_then(Value::as_u64)
        .ok_or_else(|| ZenkoError::Storage("invalid tensor vocab dim".into()))?
        as usize;
    let dim = shape
        .get(1)
        .and_then(Value::as_u64)
        .ok_or_else(|| ZenkoError::Storage("invalid tensor embed dim".into()))?
        as usize;
    let offsets = tensor_meta
        .get("data_offsets")
        .and_then(Value::as_array)
        .ok_or_else(|| ZenkoError::Storage("missing data_offsets".into()))?;
    let start_off = offsets.first().and_then(Value::as_u64).unwrap_or(0);

    if start_off > 0 {
        let mut skip = start_off as usize;
        let mut sink = [0u8; 4096];
        while skip > 0 {
            let chunk = skip.min(sink.len());
            file.read_exact(&mut sink[..chunk])?;
            skip -= chunk;
        }
    }

    let elem_bytes = match dtype {
        "F32" => 4usize,
        "F16" | "BF16" => 2usize,
        other => {
            return Err(ZenkoError::Storage(format!(
                "unsupported safetensors dtype `{other}` (expected F32/F16/BF16)"
            )));
        }
    };

    let packed_row_bytes = dim.div_ceil(2);
    let blocks_per_row = dim.div_ceil(MODEL2VEC_Q4_GROUP_SIZE);
    let mut packed_weights = vec![0u8; vocab_size * packed_row_bytes];
    let mut block_scales = vec![0.0f32; vocab_size * blocks_per_row];
    let mut raw_row = vec![0u8; dim * elem_bytes];
    let mut f32_row = vec![0.0f32; dim];

    for row_idx in 0..vocab_size {
        file.read_exact(&mut raw_row)?;
        match dtype {
            "F32" => {
                for (dst, chunk) in f32_row.iter_mut().zip(raw_row.chunks_exact(4)) {
                    *dst = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                }
            }
            "F16" => {
                for (dst, chunk) in f32_row.iter_mut().zip(raw_row.chunks_exact(2)) {
                    *dst = f16_to_f32(u16::from_le_bytes([chunk[0], chunk[1]]));
                }
            }
            "BF16" => {
                for (dst, chunk) in f32_row.iter_mut().zip(raw_row.chunks_exact(2)) {
                    *dst = bf16_to_f32(u16::from_le_bytes([chunk[0], chunk[1]]));
                }
            }
            _ => {}
        }
        let w_off = row_idx * packed_row_bytes;
        let s_off = row_idx * blocks_per_row;
        quantize_row_q4(
            &f32_row,
            &mut packed_weights[w_off..w_off + packed_row_bytes],
            &mut block_scales[s_off..s_off + blocks_per_row],
        );
    }

    Ok((
        vocab_size,
        dim,
        packed_row_bytes,
        blocks_per_row,
        packed_weights,
        block_scales,
    ))
}

fn write_str_u16<W: Write>(w: &mut W, s: &str) -> Result<()> {
    let b = s.as_bytes();
    let len = b.len().min(u16::MAX as usize) as u16;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&b[..len as usize])?;
    Ok(())
}

fn read_u32_le<R: Read>(r: &mut R) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_str_u16<R: Read>(r: &mut R) -> Result<String> {
    let mut lb = [0u8; 2];
    r.read_exact(&mut lb)?;
    let len = u16::from_le_bytes(lb) as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    String::from_utf8(buf)
        .map_err(|_| ZenkoError::Storage("non-UTF8 string in .m2v4 cache".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_vec(dim: usize, hot: &[usize]) -> Vec<f32> {
        let mut v = vec![0.0f32; dim];
        for &i in hot {
            v[i % dim] = 1.0;
        }
        l2_normalize_in_place(&mut v);
        v
    }

    #[test]
    fn model2vec_q4_preserves_synonym_cosine_maxsim_and_m2v4_roundtrip() {
        let dim = 64;
        let auth_v = unit_vec(dim, &[0, 1, 2, 3]);
        let login_v = unit_vec(dim, &[0, 1, 2, 4]); // high semantic overlap, zero lexical overlap
        let css_v = unit_vec(dim, &[20, 21, 22, 23]);

        let model = Model2VecModel::from_vocab_and_f32(
            "test-q4",
            vec![
                ("authentication".into(), auth_v.clone()),
                ("login".into(), login_v),
                ("oauth".into(), unit_vec(dim, &[0, 1, 3, 5])),
                ("stylesheet".into(), css_v),
            ],
            true,
        )
        .expect("build q4 model");

        // Quantized vector fidelity > 0.99 against FP32 reference
        let emb_auth = model.embed_f32("authentication").expect("embed auth");
        let dot_self: f32 = emb_auth.iter().zip(auth_v.iter()).map(|(a, b)| a * b).sum();
        assert!(dot_self > 0.99, "Q4 fidelity too low: {dot_self}");

        // Zero-overlap synonym query ("login") beats unrelated doc ("stylesheet") in MaxSim
        let scores = model.maxsim_scores(
            "login issue",
            &[
                "authentication oauth failure on startup",
                "stylesheet theme colors and border radius",
            ],
        );
        assert!(
            scores[0] > scores[1] + 0.35,
            "MaxSim should strongly rank synonym doc above unrelated doc: {scores:?}"
        );

        // Compact .m2v4 binary cache round-trip
        let tmp = std::env::temp_dir().join(format!("zenko_m2v_{}.m2v4", zenko_core::new_id()));
        model.save_q4(&tmp).expect("save .m2v4");
        let reloaded = Model2VecModel::load_q4(&tmp).expect("load .m2v4");
        let _ = fs::remove_file(&tmp);

        assert_eq!(reloaded.vocab_size(), 4);
        assert_eq!(reloaded.dim(), dim);
        let emb_reloaded = reloaded.embed_f32("authentication").expect("reloaded emb");
        let cos_rt: f32 = emb_auth
            .iter()
            .zip(emb_reloaded.iter())
            .map(|(a, b)| a * b)
            .sum();
        assert!(cos_rt > 0.9999);
    }

    #[test]
    fn f16_and_bf16_decoders_match_ieee754_values() {
        assert!((f16_to_f32(0x3C00) - 1.0).abs() < 1e-6);
        assert!((f16_to_f32(0xBC00) + 1.0).abs() < 1e-6);
        assert!((f16_to_f32(0x3800) - 0.5).abs() < 1e-6);
        assert!((bf16_to_f32(0x3F80) - 1.0).abs() < 1e-6);
        assert!((bf16_to_f32(0xBF00) + 0.5).abs() < 1e-6);
    }
}
