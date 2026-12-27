//! Pure-Rust Data-Oblivious TurboQuant Vector Quantization Engine
//! (inspired by Google Research / ICLR 2026 TurboQuant, `turbovec`, and `turboquant-pytorch`).
//!
//! Pipeline (zero training, zero external ML deps, zero regex, zero `.unwrap()`):
//! 1. L2-normalize input vector onto the unit hypersphere (storing `norm: f32`).
//! 2. Apply randomized orthogonal rotation via deterministic Rademacher sign flips +
//!    in-place Fast Walsh-Hadamard Transform (`O(d log d)` butterfly arithmetic) so
//!    coordinates distribute as universal `N(0, 1/d)`.
//! 3. Quantize each rotated coordinate via `const` Gaussian Lloyd-Max thresholds & centroids
//!    (`partition_point` lookup, zero `if/else` chains) into packed 4-bit (8x smaller) or
//!    2-bit (16x smaller) integer codes.
//! 4. Optional 1-bit QJL (Quantized Johnson-Lindenstrauss) residual sign sketch for
//!    mathematically unbiased inner-product estimation.
//! 5. Asymmetric compressed scoring directly on packed bytes without decompressing `f32` slices.

use crate::algorithms::{is_stopword, tokenize_terms};
use std::collections::HashSet;
use zenko_core::{
    CHOLESKY_LEVERAGE_ALPHA, CHOLESKY_LEVERAGE_MAX_DIM, CHOLESKY_LEVERAGE_STRUCT_BETA,
    TURBOQUANT_BIGRAM_WEIGHT, TURBOQUANT_CHAR_NGRAM_MAX, TURBOQUANT_CHAR_NGRAM_MIN,
    TURBOQUANT_CHAR_NGRAM_WEIGHT, TURBOQUANT_DEFAULT_DIM, TURBOQUANT_FLAG_QJL,
    TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS, TURBOQUANT_LLOYD_MAX_2BIT_THRESHOLDS,
    TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS, TURBOQUANT_LLOYD_MAX_4BIT_THRESHOLDS, TURBOQUANT_MAGIC,
    TURBOQUANT_MAX_DIM, TURBOQUANT_MIN_DIM, TURBOQUANT_SEED_MAIN, TURBOQUANT_SEED_QJL,
    TURBOQUANT_TOKEN_WEIGHT, TurboQuantBits,
};

#[inline]
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn fnv1a_64_tagged(tag: u8, bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ (tag as u64);
    hash = hash.wrapping_mul(0x0100_0000_01b3);
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Normalizes any requested dimension up to the nearest power-of-two within
/// `[TURBOQUANT_MIN_DIM, TURBOQUANT_MAX_DIM]`.
#[inline]
pub fn normalize_turboquant_dim(dim: usize) -> usize {
    dim.clamp(TURBOQUANT_MIN_DIM, TURBOQUANT_MAX_DIM)
        .next_power_of_two()
        .min(TURBOQUANT_MAX_DIM)
}

fn build_rademacher_signs(dim: usize, seed: u64) -> Vec<f32> {
    let mut state = seed ^ (dim as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    let mut signs = Vec::with_capacity(dim);
    let mut word = 0u64;
    for i in 0..dim {
        if (i & 63) == 0 {
            word = splitmix64(&mut state);
        }
        let s = match (word >> (i & 63)) & 1 == 1 {
            true => 1.0f32,
            false => -1.0f32,
        };
        signs.push(s);
    }
    signs
}

/// Orthonormal in-place Fast Walsh-Hadamard Transform (`O(d log d)`).
/// Requires `buf.len()` to be a non-zero power of two.
pub fn fwht_inplace(buf: &mut [f32]) {
    let len = buf.len();
    if len <= 1 || !len.is_power_of_two() {
        return;
    }
    let mut h = 1usize;
    while h < len {
        let step = h << 1;
        let mut i = 0usize;
        while i < len {
            for j in i..(i + h) {
                let x = buf[j];
                let y = buf[j + h];
                buf[j] = x + y;
                buf[j + h] = x - y;
            }
            i += step;
        }
        h = step;
    }
    let inv_sqrt = 1.0f32 / (len as f32).sqrt();
    for v in buf.iter_mut() {
        *v *= inv_sqrt;
    }
}

#[inline]
fn l2_norm(v: &[f32]) -> f32 {
    v.iter().map(|&x| x * x).sum::<f32>().sqrt()
}

/// Compact bit-packed TurboQuant vector suitable for SQLite BLOB storage and direct
/// compressed asymmetric inner-product scoring.
#[derive(Debug, Clone, PartialEq)]
pub struct TurboQuantVector {
    pub dim: u16,
    pub bits: TurboQuantBits,
    pub norm: f32,
    pub packed_codes: Vec<u8>,
    pub qjl_norm: f32,
    pub qjl_signs: Vec<u8>,
}

impl TurboQuantVector {
    pub fn has_qjl(&self) -> bool {
        !self.qjl_signs.is_empty()
    }

    pub fn byte_len(&self) -> usize {
        self.packed_codes.len() + self.qjl_signs.len() + 12 + usize::from(self.has_qjl()) * 4
    }

    /// Deterministic little-endian binary serialization (`ZTQ1` header + packed codes + optional QJL).
    pub fn to_bytes(&self) -> Vec<u8> {
        let has_qjl = self.has_qjl();
        let flags = match has_qjl {
            true => TURBOQUANT_FLAG_QJL,
            false => 0u8,
        };
        let mut out = Vec::with_capacity(self.byte_len());
        out.extend_from_slice(&TURBOQUANT_MAGIC);
        out.extend_from_slice(&self.dim.to_le_bytes());
        out.push(self.bits.bits_per_coord());
        out.push(flags);
        out.extend_from_slice(&self.norm.to_le_bytes());
        if has_qjl {
            out.extend_from_slice(&self.qjl_norm.to_le_bytes());
            out.extend_from_slice(&self.qjl_signs);
        }
        out.extend_from_slice(&self.packed_codes);
        out
    }

    /// Strict zero-panic binary deserialization validating magic, power-of-two dim, and byte lengths.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 12 || bytes[..4] != TURBOQUANT_MAGIC {
            return None;
        }
        let dim = u16::from_le_bytes([bytes[4], bytes[5]]);
        let dim_usize = dim as usize;
        if !(TURBOQUANT_MIN_DIM..=TURBOQUANT_MAX_DIM).contains(&dim_usize)
            || !dim_usize.is_power_of_two()
        {
            return None;
        }
        let bits = TurboQuantBits::from_u8(bytes[6])?;
        let flags = bytes[7];
        let norm = f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if !norm.is_finite() || norm < 0.0 {
            return None;
        }
        let has_qjl = (flags & TURBOQUANT_FLAG_QJL) != 0;
        let expected_codes = dim_usize / bits.coords_per_byte();
        let expected_qjl = match has_qjl {
            true => dim_usize / 8,
            false => 0,
        };
        let mut cursor = 12usize;
        let (qjl_norm, qjl_signs) = match has_qjl {
            true => {
                if bytes.len() < cursor + 4 + expected_qjl + expected_codes {
                    return None;
                }
                let qn = f32::from_le_bytes([
                    bytes[cursor],
                    bytes[cursor + 1],
                    bytes[cursor + 2],
                    bytes[cursor + 3],
                ]);
                cursor += 4;
                if !qn.is_finite() || qn < 0.0 {
                    return None;
                }
                let qs = bytes[cursor..cursor + expected_qjl].to_vec();
                cursor += expected_qjl;
                (qn, qs)
            }
            false => {
                if bytes.len() < cursor + expected_codes {
                    return None;
                }
                (0.0, Vec::new())
            }
        };
        if bytes.len() != cursor + expected_codes {
            return None;
        }
        let packed_codes = bytes[cursor..cursor + expected_codes].to_vec();
        Some(Self {
            dim,
            bits,
            norm,
            packed_codes,
            qjl_norm,
            qjl_signs,
        })
    }
}

/// Pre-rotated query vector enabling zero-allocation asymmetric dot-product & cosine scoring
/// across arbitrary batches of compressed `TurboQuantVector`s.
#[derive(Debug, Clone)]
pub struct PreparedTurboQuery {
    dim: usize,
    norm: f32,
    rotated_scaled: Vec<f32>,
    qjl_rotated: Option<Vec<f32>>,
}

impl PreparedTurboQuery {
    pub fn dim(&self) -> usize {
        self.dim
    }

    pub fn is_zero(&self) -> bool {
        self.norm <= f32::EPSILON
    }

    /// Estimates cosine similarity `cos(query, doc)` in `[-1.0, 1.0]` directly from packed bytes.
    pub fn cosine(&self, doc: &TurboQuantVector) -> f32 {
        if self.is_zero() || doc.norm <= f32::EPSILON || (doc.dim as usize) != self.dim {
            return 0.0;
        }
        let base_dot = match doc.bits {
            TurboQuantBits::Bits4 => dot_4bit(&self.rotated_scaled, &doc.packed_codes),
            TurboQuantBits::Bits2 => dot_2bit(&self.rotated_scaled, &doc.packed_codes),
        };
        let qjl_corr = match (&self.qjl_rotated, doc.has_qjl()) {
            (Some(q_qjl), true) if doc.qjl_norm > f32::EPSILON => {
                let signed_sum = dot_1bit_signs(q_qjl, &doc.qjl_signs);
                let factor = (std::f32::consts::FRAC_PI_2 / (self.dim as f32)).sqrt();
                factor * doc.qjl_norm * signed_sum
            }
            _ => 0.0,
        };
        (base_dot + qjl_corr).clamp(-1.0, 1.0)
    }

    /// Estimates raw inner product `<query, doc>` using stored vector norms.
    pub fn inner_product(&self, doc: &TurboQuantVector) -> f32 {
        self.cosine(doc) * self.norm * doc.norm
    }

    /// Precomputes a `(dim/2) * 256`-entry Byte-Chunk Lookup Table for 4-bit codes so bulk
    /// slab scanning performs pure table lookups + additions with zero per-coordinate shifts.
    pub fn build_4bit_byte_lut(&self) -> Vec<f32> {
        let pairs = self.dim / 2;
        let mut lut = vec![0.0f32; pairs * 256];
        for pair_idx in 0..pairs {
            let q0 = self.rotated_scaled[pair_idx << 1];
            let q1 = self.rotated_scaled[(pair_idx << 1) + 1];
            let base = pair_idx * 256;
            for byte in 0..256usize {
                let c0 = byte & 0x0F;
                let c1 = byte >> 4;
                lut[base + byte] = q0 * TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[c0]
                    + q1 * TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[c1];
            }
        }
        lut
    }

    /// Precomputes a `(dim/4) * 256`-entry Byte-Chunk Lookup Table for packed 2-bit cold-tier
    /// codes so cold slab scans run as pure table lookups with zero per-coordinate shifts.
    pub fn build_2bit_byte_lut(&self) -> Vec<f32> {
        let quads = self.dim / 4;
        let mut lut = vec![0.0f32; quads * 256];
        for quad_idx in 0..quads {
            let base_q = quad_idx << 2;
            let q0 = self.rotated_scaled[base_q];
            let q1 = self.rotated_scaled[base_q + 1];
            let q2 = self.rotated_scaled[base_q + 2];
            let q3 = self.rotated_scaled[base_q + 3];
            let base = quad_idx * 256;
            for byte in 0..256usize {
                let c0 = byte & 0x03;
                let c1 = (byte >> 2) & 0x03;
                let c2 = (byte >> 4) & 0x03;
                let c3 = (byte >> 6) & 0x03;
                lut[base + byte] = q0 * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c0]
                    + q1 * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c1]
                    + q2 * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c2]
                    + q3 * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c3];
            }
        }
        lut
    }

    #[inline]
    pub fn score_2bit_lut_slice(&self, lut: &[f32], packed: &[u8]) -> f32 {
        let mut acc = 0.0f32;
        for (quad_idx, &byte) in packed.iter().enumerate() {
            acc += lut[(quad_idx << 8) + (byte as usize)];
        }
        acc
    }

    #[inline]
    pub fn score_4bit_lut_slice(&self, lut: &[f32], packed: &[u8]) -> f32 {
        let mut acc = 0.0f32;
        for (pair_idx, &byte) in packed.iter().enumerate() {
            acc += lut[(pair_idx << 8) + (byte as usize)];
        }
        acc
    }

    #[inline]
    pub fn qjl_correction_slice(&self, qjl_norm: f32, qjl_signs: &[u8]) -> f32 {
        match &self.qjl_rotated {
            Some(q_qjl) if qjl_norm > f32::EPSILON && qjl_signs.len() == self.dim / 8 => {
                let signed_sum = dot_1bit_signs(q_qjl, qjl_signs);
                let factor = (std::f32::consts::FRAC_PI_2 / (self.dim as f32)).sqrt();
                factor * qjl_norm * signed_sum
            }
            _ => 0.0,
        }
    }
}

/// Compile-time exact centroid mapping from 4-bit Gaussian Lloyd-Max codes (`0..16`) down to
/// 2-bit Lloyd-Max codes (`0..4`) for zero-FWHT `b4 -> b2` cold-tier slab compaction.
const fn build_4bit_to_2bit_lut() -> [u8; 16] {
    let mut lut = [0u8; 16];
    let mut c4 = 0usize;
    while c4 < 16 {
        let val = TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[c4];
        let mut code2 = 0u8;
        let mut t_idx = 0usize;
        while t_idx < 3 {
            if val >= TURBOQUANT_LLOYD_MAX_2BIT_THRESHOLDS[t_idx] {
                code2 += 1;
            }
            t_idx += 1;
        }
        lut[c4] = code2;
        c4 += 1;
    }
    lut
}

const TURBOQUANT_4BIT_TO_2BIT_LUT: [u8; 16] = build_4bit_to_2bit_lut();

/// Repacks a 4-bit packed TurboQuant vector (`dim/2` bytes) directly into 2-bit packed form
/// (`dim/4` bytes, 2x smaller than 4-bit and 16x smaller than `f32`) with zero decompression.
pub fn repack_4bit_to_2bit(packed_4bit: &[u8]) -> Vec<u8> {
    let out_len = packed_4bit.len() / 2;
    let mut out = Vec::with_capacity(out_len);
    for pair in packed_4bit.chunks_exact(2) {
        let c0 = TURBOQUANT_4BIT_TO_2BIT_LUT[(pair[0] & 0x0F) as usize];
        let c1 = TURBOQUANT_4BIT_TO_2BIT_LUT[(pair[0] >> 4) as usize];
        let c2 = TURBOQUANT_4BIT_TO_2BIT_LUT[(pair[1] & 0x0F) as usize];
        let c3 = TURBOQUANT_4BIT_TO_2BIT_LUT[(pair[1] >> 4) as usize];
        out.push((c0 & 0x03) | ((c1 & 0x03) << 2) | ((c2 & 0x03) << 4) | ((c3 & 0x03) << 6));
    }
    out
}

/// Contiguous dual-tier in-memory slab of TurboQuant vectors:
/// - **Hot tier (`b4` + 1-bit QJL):** newest/active vectors scored with 4-bit Byte-LUT + QJL.
/// - **Cold tier (`b2` compacted):** older vectors repacked via `compact_cold_tier` from `b4 -> b2`
///   with zero QJL overhead (2.5x lower RAM than hot tier, 16x smaller than `f32`).
#[derive(Debug, Clone)]
pub struct TurboQuantSlab {
    pub revision: u64,
    pub model_tag: String,
    pub dim: usize,
    code_stride: usize,
    cold_code_stride: usize,
    qjl_stride: usize,
    ids: Vec<String>,
    scopes: Vec<String>,
    codes_slab: Vec<u8>,
    qjl_norms: Vec<f32>,
    qjl_signs_slab: Vec<u8>,
    has_qjl: Vec<bool>,
    cold_ids: Vec<String>,
    cold_scopes: Vec<String>,
    cold_codes_slab: Vec<u8>,
    tombstones: HashSet<String>,
}

impl TurboQuantSlab {
    pub fn new(revision: u64, model_tag: String, dim: usize, capacity: usize) -> Self {
        let code_stride = dim / 2;
        let cold_code_stride = dim / 4;
        let qjl_stride = dim / 8;
        Self {
            revision,
            model_tag,
            dim,
            code_stride,
            cold_code_stride,
            qjl_stride,
            ids: Vec::with_capacity(capacity),
            scopes: Vec::with_capacity(capacity),
            codes_slab: Vec::with_capacity(capacity.saturating_mul(code_stride)),
            qjl_norms: Vec::with_capacity(capacity),
            qjl_signs_slab: Vec::with_capacity(capacity.saturating_mul(qjl_stride)),
            has_qjl: Vec::with_capacity(capacity),
            cold_ids: Vec::new(),
            cold_scopes: Vec::new(),
            cold_codes_slab: Vec::new(),
            tombstones: HashSet::new(),
        }
    }

    /// Incrementally updates or inserts a single vector in-place without wiping the full slab.
    pub fn upsert_incremental(
        &mut self,
        next_revision: u64,
        id: String,
        scope: String,
        vec: &TurboQuantVector,
    ) -> bool {
        if (vec.dim as usize) != self.dim || vec.norm <= f32::EPSILON {
            return false;
        }
        self.tombstones.remove(&id);
        if let Some(pos) = self.ids.iter().position(|existing| existing == &id)
            && vec.bits == TurboQuantBits::Bits4
            && vec.packed_codes.len() == self.code_stride
        {
            self.scopes[pos] = scope;
            let c_start = pos * self.code_stride;
            self.codes_slab[c_start..c_start + self.code_stride]
                .copy_from_slice(&vec.packed_codes);
            let q_start = pos * self.qjl_stride;
            if vec.has_qjl() && vec.qjl_signs.len() == self.qjl_stride {
                self.qjl_norms[pos] = vec.qjl_norm;
                self.qjl_signs_slab[q_start..q_start + self.qjl_stride]
                    .copy_from_slice(&vec.qjl_signs);
                self.has_qjl[pos] = true;
            } else {
                self.qjl_norms[pos] = 0.0;
                self.qjl_signs_slab[q_start..q_start + self.qjl_stride].fill(0);
                self.has_qjl[pos] = false;
            }
            self.revision = next_revision;
            return true;
        }
        // If id lived in cold tier, mark cold slot dead via tombstone? No: remove cold duplicate cleanly
        if let Some(cpos) = self.cold_ids.iter().position(|existing| existing == &id) {
            let last = self.cold_ids.len() - 1;
            self.cold_ids.swap(cpos, last);
            self.cold_scopes.swap(cpos, last);
            if cpos != last {
                let dst = cpos * self.cold_code_stride;
                let src = last * self.cold_code_stride;
                let tmp = self.cold_codes_slab[src..src + self.cold_code_stride].to_vec();
                self.cold_codes_slab[dst..dst + self.cold_code_stride].copy_from_slice(&tmp);
            }
            self.cold_ids.pop();
            self.cold_scopes.pop();
            self.cold_codes_slab
                .truncate(self.cold_ids.len().saturating_mul(self.cold_code_stride));
        }
        self.push(id, scope, vec);
        self.revision = next_revision;
        true
    }

    /// Marks `id` deleted in O(1) without triggering a full SQLite vector slab rebuild.
    pub fn tombstone(&mut self, next_revision: u64, id: &str) {
        self.tombstones.insert(id.to_string());
        self.revision = next_revision;
    }

    pub fn tombstone_count(&self) -> usize {
        self.tombstones.len()
    }

    pub fn push(&mut self, id: String, scope: String, vec: &TurboQuantVector) {
        if (vec.dim as usize) != self.dim || vec.norm <= f32::EPSILON {
            return;
        }
        match vec.bits {
            TurboQuantBits::Bits4 if vec.packed_codes.len() == self.code_stride => {
                self.ids.push(id);
                self.scopes.push(scope);
                self.codes_slab.extend_from_slice(&vec.packed_codes);
                if vec.has_qjl() && vec.qjl_signs.len() == self.qjl_stride {
                    self.qjl_norms.push(vec.qjl_norm);
                    self.qjl_signs_slab.extend_from_slice(&vec.qjl_signs);
                    self.has_qjl.push(true);
                } else {
                    self.qjl_norms.push(0.0);
                    self.qjl_signs_slab
                        .resize(self.qjl_signs_slab.len() + self.qjl_stride, 0);
                    self.has_qjl.push(false);
                }
            }
            TurboQuantBits::Bits2 if vec.packed_codes.len() == self.cold_code_stride => {
                self.cold_ids.push(id);
                self.cold_scopes.push(scope);
                self.cold_codes_slab.extend_from_slice(&vec.packed_codes);
            }
            _ => {}
        }
    }

    /// Compacts hot-tier tail entries beyond `keep_hot` from `b4 + QJL` down to `b2` cold tier,
    /// reclaiming RAM while preserving every entry for unified 2-tier search. Returns bytes saved.
    pub fn compact_cold_tier(&mut self, keep_hot: usize) -> usize {
        if self.ids.len() <= keep_hot {
            return 0;
        }
        let before_bytes = self.slab_memory_bytes();
        let tail_count = self.ids.len() - keep_hot;
        self.cold_ids.reserve(tail_count);
        self.cold_scopes.reserve(tail_count);
        self.cold_codes_slab
            .reserve(tail_count.saturating_mul(self.cold_code_stride));

        for idx in keep_hot..self.ids.len() {
            let c_start = idx * self.code_stride;
            let repacked = repack_4bit_to_2bit(&self.codes_slab[c_start..c_start + self.code_stride]);
            self.cold_codes_slab.extend_from_slice(&repacked);
        }
        self.cold_ids.extend(self.ids.drain(keep_hot..));
        self.cold_scopes.extend(self.scopes.drain(keep_hot..));
        self.codes_slab.truncate(keep_hot.saturating_mul(self.code_stride));
        self.codes_slab.shrink_to_fit();
        self.qjl_norms.truncate(keep_hot);
        self.qjl_norms.shrink_to_fit();
        self.qjl_signs_slab.truncate(keep_hot.saturating_mul(self.qjl_stride));
        self.qjl_signs_slab.shrink_to_fit();
        self.has_qjl.truncate(keep_hot);
        self.has_qjl.shrink_to_fit();

        before_bytes.saturating_sub(self.slab_memory_bytes())
    }

    /// MemKernel Rate-Distortion Cholesky Leave-One-Out Semantic Leverage compaction:
    /// computes exact `Delta_sem(i) = -0.5 * log2(max(1e-4, 1 - h_i))` via a single batched
    /// Cholesky factorization over dequantized 64-dim sketches of hot `b4` vectors, keeping the
    /// `keep_hot` highest-leverage unique memories in `b4 + QJL` hot tier and demoting redundant
    /// near-duplicates to `b2` cold tier. Returns bytes reclaimed.
    pub fn compact_cold_tier_by_leverage(
        &mut self,
        keep_hot: usize,
        structural_scores: &[f64],
    ) -> usize {
        let n = self.ids.len();
        if n <= keep_hot {
            return 0;
        }
        let d = self.dim.min(CHOLESKY_LEVERAGE_MAX_DIM);
        let bytes_per_sketch = d / 2;
        let sketches: Vec<Vec<f64>> = (0..n)
            .map(|idx| {
                let c_start = idx * self.code_stride;
                let slice = &self.codes_slab[c_start..c_start + bytes_per_sketch];
                let mut v = Vec::with_capacity(d);
                let mut norm_sq = 0.0f64;
                for &byte in slice {
                    let c0 = f64::from(TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[(byte & 0x0f) as usize]);
                    let c1 =
                        f64::from(TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[((byte >> 4) & 0x0f) as usize]);
                    v.push(c0);
                    v.push(c1);
                    norm_sq += c0 * c0 + c1 * c1;
                }
                let inv = match norm_sq > 1e-12 {
                    true => 1.0 / norm_sq.sqrt(),
                    false => 0.0,
                };
                for x in &mut v {
                    *x *= inv;
                }
                v
            })
            .collect();

        let weights = vec![1.0f64; n];
        let sem_bits = compute_cholesky_leverage_scores(&sketches, &weights, CHOLESKY_LEVERAGE_ALPHA);

        let mut ranked: Vec<(usize, f64)> = (0..n)
            .map(|idx| {
                let struct_val = structural_scores.get(idx).copied().unwrap_or(0.0);
                let val = sem_bits[idx] + CHOLESKY_LEVERAGE_STRUCT_BETA * struct_val;
                (idx, val)
            })
            .collect();
        // Sort descending by leverage value so unique/irreplaceable entries occupy `[0..keep_hot)`
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let before_bytes = self.slab_memory_bytes();
        let mut new_ids = Vec::with_capacity(keep_hot);
        let mut new_scopes = Vec::with_capacity(keep_hot);
        let mut new_codes = Vec::with_capacity(keep_hot.saturating_mul(self.code_stride));
        let mut new_qjl_norms = Vec::with_capacity(keep_hot);
        let mut new_qjl_signs = Vec::with_capacity(keep_hot.saturating_mul(self.qjl_stride));
        let mut new_has_qjl = Vec::with_capacity(keep_hot);

        let demote_count = n - keep_hot;
        self.cold_ids.reserve(demote_count);
        self.cold_scopes.reserve(demote_count);
        self.cold_codes_slab
            .reserve(demote_count.saturating_mul(self.cold_code_stride));

        for (rank_pos, (orig_idx, _)) in ranked.into_iter().enumerate() {
            let c_start = orig_idx * self.code_stride;
            let code_slice = &self.codes_slab[c_start..c_start + self.code_stride];
            if rank_pos < keep_hot {
                new_ids.push(std::mem::take(&mut self.ids[orig_idx]));
                new_scopes.push(std::mem::take(&mut self.scopes[orig_idx]));
                new_codes.extend_from_slice(code_slice);
                new_qjl_norms.push(self.qjl_norms[orig_idx]);
                let q_start = orig_idx * self.qjl_stride;
                new_qjl_signs.extend_from_slice(&self.qjl_signs_slab[q_start..q_start + self.qjl_stride]);
                new_has_qjl.push(self.has_qjl[orig_idx]);
            } else {
                self.cold_ids.push(std::mem::take(&mut self.ids[orig_idx]));
                self.cold_scopes.push(std::mem::take(&mut self.scopes[orig_idx]));
                let repacked = repack_4bit_to_2bit(code_slice);
                self.cold_codes_slab.extend_from_slice(&repacked);
            }
        }

        self.ids = new_ids;
        self.scopes = new_scopes;
        self.codes_slab = new_codes;
        self.qjl_norms = new_qjl_norms;
        self.qjl_signs_slab = new_qjl_signs;
        self.has_qjl = new_has_qjl;
        before_bytes.saturating_sub(self.slab_memory_bytes())
    }

    pub fn hot_len(&self) -> usize {
        self.ids.len()
    }

    pub fn cold_len(&self) -> usize {
        self.cold_ids.len()
    }

    pub fn len(&self) -> usize {
        self.ids.len().saturating_add(self.cold_ids.len())
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty() && self.cold_ids.is_empty()
    }

    /// Returns packed vector-payload RAM usage across hot (`b4 + QJL`) and cold (`b2`) slabs.
    pub fn slab_memory_bytes(&self) -> usize {
        self.codes_slab.len()
            + self.qjl_signs_slab.len()
            + self.qjl_norms.len() * std::mem::size_of::<f32>()
            + self.cold_codes_slab.len()
    }

    /// Unified 2-tier search:
    /// - Hot tier (`b4`): 4-bit Byte-Chunk LUT -> 1-bit QJL shortlist rescoring
    /// - Cold tier (`b2`): 2-bit Byte-Chunk LUT merged cleanly into the top-K result set
    pub fn search_top_k(
        &self,
        query: &PreparedTurboQuery,
        project_scope: Option<&str>,
        include_global: bool,
        min_cos: f32,
        top_k: usize,
    ) -> Vec<(String, f32)> {
        if self.is_empty() || query.is_zero() || query.dim() != self.dim || top_k == 0 {
            return Vec::new();
        }
        let scope_matches = |s: &str| match (project_scope, include_global) {
            (Some(ps), true) => s == ps || s == zenko_core::MEMORY_SCOPE_GLOBAL,
            (Some(ps), false) => s == ps,
            (None, true) => true,
            (None, false) => s == zenko_core::MEMORY_SCOPE_GLOBAL,
        };

        let mut rescored: Vec<(String, f32)> = Vec::new();

        // Tier 1: Hot 4-bit Byte-LUT + 1-bit QJL rescoring
        if !self.ids.is_empty() {
            let lut4 = query.build_4bit_byte_lut();
            let shortlist_cap = (top_k * 4).max(32);
            let stage1_floor = (min_cos - 0.08).max(-1.0);
            let mut stage1: Vec<(usize, f32)> = Vec::with_capacity(shortlist_cap.min(self.ids.len()));

            for idx in 0..self.ids.len() {
                if self.tombstones.contains(&self.ids[idx])
                    || !scope_matches(self.scopes[idx].as_str())
                {
                    continue;
                }
                let c_start = idx * self.code_stride;
                let base = query.score_4bit_lut_slice(
                    &lut4,
                    &self.codes_slab[c_start..c_start + self.code_stride],
                );
                if base >= stage1_floor {
                    stage1.push((idx, base));
                }
            }

            if stage1.len() > shortlist_cap {
                stage1.select_nth_unstable_by(shortlist_cap, |a, b| {
                    b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)
                });
                stage1.truncate(shortlist_cap);
            }

            for (idx, base) in stage1 {
                let corr = match self.has_qjl[idx] {
                    true => {
                        let q_start = idx * self.qjl_stride;
                        query.qjl_correction_slice(
                            self.qjl_norms[idx],
                            &self.qjl_signs_slab[q_start..q_start + self.qjl_stride],
                        )
                    }
                    false => 0.0,
                };
                let cos = (base + corr).clamp(-1.0, 1.0);
                if cos >= min_cos {
                    rescored.push((self.ids[idx].clone(), cos));
                }
            }
        }

        // Tier 2: Cold 2-bit Byte-LUT scan
        if !self.cold_ids.is_empty() {
            let lut2 = query.build_2bit_byte_lut();
            for idx in 0..self.cold_ids.len() {
                if self.tombstones.contains(&self.cold_ids[idx])
                    || !scope_matches(self.cold_scopes[idx].as_str())
                {
                    continue;
                }
                let c_start = idx * self.cold_code_stride;
                let cos = query
                    .score_2bit_lut_slice(
                        &lut2,
                        &self.cold_codes_slab[c_start..c_start + self.cold_code_stride],
                    )
                    .clamp(-1.0, 1.0);
                if cos >= min_cos {
                    rescored.push((self.cold_ids[idx].clone(), cos));
                }
            }
        }

        rescored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        rescored.truncate(top_k);
        rescored
    }
}

/// Batched Cholesky leave-one-out semantic leverage (MemKernel Ring-0 Rate-Distortion dual):
/// computes `A = I + alpha * sum_k w_k v_k v_k^T = L L^T` ONCE per batch, forward-solves
/// `L y_i = v_i` for every item, and returns exact leave-one-out bit loss
/// `Delta_sem(i) = -0.5 * log2(max(1e-4, 1 - clip(alpha * w_i * ||y_i||^2, 0, 0.9999)))`.
pub fn compute_cholesky_leverage_scores(
    vectors: &[Vec<f64>],
    weights: &[f64],
    alpha: f64,
) -> Vec<f64> {
    let n = vectors.len();
    if n == 0 {
        return Vec::new();
    }
    let d = vectors.first().map(Vec::len).unwrap_or(0);
    if d == 0 {
        return vec![0.0; n];
    }

    // Build symmetric positive definite Gram matrix `A = I + alpha * sum_k w_k v_k v_k^T`
    let mut a = vec![0.0f64; d * d];
    for i in 0..d {
        a[i * d + i] = 1.0;
    }
    for (k, v) in vectors.iter().enumerate() {
        let w = weights.get(k).copied().unwrap_or(1.0).max(0.0) * alpha;
        if w <= 1e-12 || v.len() < d {
            continue;
        }
        for i in 0..d {
            let wvi = w * v[i];
            if wvi.abs() <= 1e-15 {
                continue;
            }
            let row = i * d;
            for j in 0..=i {
                a[row + j] += wvi * v[j];
            }
        }
    }

    // In-place lower-triangular Cholesky factorization `A = L L^T`
    let mut l = vec![0.0f64; d * d];
    for i in 0..d {
        for j in 0..=i {
            let mut sum = a[i * d + j];
            for k in 0..j {
                sum -= l[i * d + k] * l[j * d + k];
            }
            if i == j {
                l[i * d + j] = sum.max(1e-12).sqrt();
            } else {
                let diag = l[j * d + j].max(1e-12);
                l[i * d + j] = sum / diag;
            }
        }
    }

    // Forward-solve `L y_i = v_i` for every item -> exact leverage `h_i = alpha * w_i * ||y_i||^2`
    let mut out = Vec::with_capacity(n);
    let mut y = vec![0.0f64; d];
    for (idx, v) in vectors.iter().enumerate() {
        if v.len() < d {
            out.push(0.0);
            continue;
        }
        let mut y_sq = 0.0f64;
        for i in 0..d {
            let mut acc = v[i];
            let row = i * d;
            for k in 0..i {
                acc -= l[row + k] * y[k];
            }
            let val = acc / l[row + i].max(1e-12);
            y[i] = val;
            y_sq += val * val;
        }
        let w = weights.get(idx).copied().unwrap_or(1.0).max(0.0);
        let h_i = (alpha * w * y_sq).clamp(0.0, 0.9999);
        let delta_bits = -0.5 * (1.0 - h_i).max(1e-4).log2();
        out.push(delta_bits);
    }
    out
}

#[inline]
fn dot_4bit(q_scaled: &[f32], packed: &[u8]) -> f32 {
    let mut acc = 0.0f32;
    for (pair_idx, &byte) in packed.iter().enumerate() {
        let base = pair_idx << 1;
        let c0 = (byte & 0x0F) as usize;
        let c1 = (byte >> 4) as usize;
        acc += q_scaled[base] * TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[c0]
            + q_scaled[base + 1] * TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[c1];
    }
    acc
}

#[inline]
fn dot_2bit(q_scaled: &[f32], packed: &[u8]) -> f32 {
    let mut acc = 0.0f32;
    for (quad_idx, &byte) in packed.iter().enumerate() {
        let base = quad_idx << 2;
        let c0 = (byte & 0x03) as usize;
        let c1 = ((byte >> 2) & 0x03) as usize;
        let c2 = ((byte >> 4) & 0x03) as usize;
        let c3 = ((byte >> 6) & 0x03) as usize;
        acc += q_scaled[base] * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c0]
            + q_scaled[base + 1] * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c1]
            + q_scaled[base + 2] * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c2]
            + q_scaled[base + 3] * TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[c3];
    }
    acc
}

#[inline]
fn dot_1bit_signs(q_qjl: &[f32], sign_bytes: &[u8]) -> f32 {
    let mut acc = 0.0f32;
    for (byte_idx, &byte) in sign_bytes.iter().enumerate() {
        let base = byte_idx << 3;
        for bit in 0..8usize {
            let val = q_qjl[base + bit];
            acc += match (byte >> bit) & 1 == 1 {
                true => val,
                false => -val,
            };
        }
    }
    acc
}

/// Deterministic, zero-training TurboQuant codec (FWHT + Lloyd-Max + optional 1-bit QJL).
#[derive(Debug, Clone)]
pub struct TurboQuantCodec {
    dim: usize,
    bits: TurboQuantBits,
    with_qjl: bool,
    signs_main: Vec<f32>,
    signs_qjl: Vec<f32>,
}

impl TurboQuantCodec {
    pub fn new(dim: usize, bits: TurboQuantBits, with_qjl: bool) -> Self {
        let norm_dim = normalize_turboquant_dim(dim);
        let signs_main = build_rademacher_signs(norm_dim, TURBOQUANT_SEED_MAIN);
        let signs_qjl = match with_qjl {
            true => build_rademacher_signs(norm_dim, TURBOQUANT_SEED_QJL),
            false => Vec::new(),
        };
        Self {
            dim: norm_dim,
            bits,
            with_qjl,
            signs_main,
            signs_qjl,
        }
    }

    /// Zenko's default compact 4-bit 256-dim codec with unbiased 1-bit QJL residual correction
    /// (~176 bytes/vector, ~5.8x smaller than `f32`, 100% backward-compatible with non-QJL blobs).
    pub fn default_memory_codec() -> Self {
        Self::new(TURBOQUANT_DEFAULT_DIM, TurboQuantBits::Bits4, true)
    }

    pub fn dim(&self) -> usize {
        self.dim
    }

    pub fn bits(&self) -> TurboQuantBits {
        self.bits
    }

    /// Projects arbitrary text deterministically into a normalized `dim`-dimensional vector
    /// combining code-aware sub-tokens, adjacent bigrams, and character 3/4-grams (zero LLM/API).
    pub fn text_to_dense(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0f32; self.dim];
        let mask = self.dim - 1;
        let tokens: Vec<String> = tokenize_terms(text)
            .into_iter()
            .filter(|t| !is_stopword(t))
            .collect();
        if tokens.is_empty() {
            return vec;
        }

        let mut add_feature = |tag: u8, bytes: &[u8], weight: f32| {
            let mut st = fnv1a_64_tagged(tag, bytes);
            let h = splitmix64(&mut st);
            let bucket = (h as usize) & mask;
            let sign = match (h >> 63) == 1 {
                true => weight,
                false => -weight,
            };
            vec[bucket] += sign;
        };

        for tok in &tokens {
            let b = tok.as_bytes();
            add_feature(1, b, TURBOQUANT_TOKEN_WEIGHT);
            // Character 3-gram and 4-gram sub-word hashing catches typos, prefixes & morphology
            for n in TURBOQUANT_CHAR_NGRAM_MIN..=TURBOQUANT_CHAR_NGRAM_MAX {
                if b.len() >= n {
                    for win in b.windows(n) {
                        add_feature(2 + (n as u8), win, TURBOQUANT_CHAR_NGRAM_WEIGHT);
                    }
                }
            }
        }
        for pair in tokens.windows(2) {
            let mut buf = Vec::with_capacity(pair[0].len() + pair[1].len() + 1);
            buf.extend_from_slice(pair[0].as_bytes());
            buf.push(b' ');
            buf.extend_from_slice(pair[1].as_bytes());
            add_feature(9, &buf, TURBOQUANT_BIGRAM_WEIGHT);
        }
        vec
    }

    /// Encodes arbitrary text directly into a bit-packed `TurboQuantVector`.
    pub fn encode_text(&self, text: &str) -> TurboQuantVector {
        let dense = self.text_to_dense(text);
        self.encode(&dense)
    }

    /// Prepares a text query once for zero-allocation compressed batch scoring.
    pub fn prepare_text_query(&self, query: &str) -> PreparedTurboQuery {
        let dense = self.text_to_dense(query);
        self.prepare_query(&dense)
    }

    /// Encodes any `f32` vector (automatically zero-padding or truncating to `self.dim`).
    pub fn encode(&self, input: &[f32]) -> TurboQuantVector {
        let mut buf = vec![0.0f32; self.dim];
        let copy_len = input.len().min(self.dim);
        buf[..copy_len].copy_from_slice(&input[..copy_len]);
        let norm = l2_norm(&buf);
        let packed_len = self.dim / self.bits.coords_per_byte();
        if norm <= f32::EPSILON {
            return TurboQuantVector {
                dim: self.dim as u16,
                bits: self.bits,
                norm: 0.0,
                packed_codes: vec![0u8; packed_len],
                qjl_norm: 0.0,
                qjl_signs: match self.with_qjl {
                    true => vec![0u8; self.dim / 8],
                    false => Vec::new(),
                },
            };
        }

        let inv_norm = 1.0f32 / norm;
        for (slot, &sign) in buf.iter_mut().zip(self.signs_main.iter()) {
            *slot = (*slot * inv_norm) * sign;
        }
        fwht_inplace(&mut buf);

        let sqrt_d = (self.dim as f32).sqrt();
        let inv_sqrt_d = 1.0f32 / sqrt_d;
        let mut packed_codes = vec![0u8; packed_len];
        let mut residual = match self.with_qjl {
            true => vec![0.0f32; self.dim],
            false => Vec::new(),
        };

        match self.bits {
            TurboQuantBits::Bits4 => {
                for (i, &val) in buf.iter().enumerate() {
                    let scaled = val * sqrt_d;
                    let code = TURBOQUANT_LLOYD_MAX_4BIT_THRESHOLDS
                        .partition_point(|&t| scaled >= t) as u8;
                    let byte_idx = i >> 1;
                    let shift = (i & 1) << 2;
                    packed_codes[byte_idx] |= (code & 0x0F) << shift;
                    if self.with_qjl {
                        residual[i] =
                            val - TURBOQUANT_LLOYD_MAX_4BIT_CENTROIDS[code as usize] * inv_sqrt_d;
                    }
                }
            }
            TurboQuantBits::Bits2 => {
                for (i, &val) in buf.iter().enumerate() {
                    let scaled = val * sqrt_d;
                    let code = TURBOQUANT_LLOYD_MAX_2BIT_THRESHOLDS
                        .partition_point(|&t| scaled >= t) as u8;
                    let byte_idx = i >> 2;
                    let shift = (i & 3) << 1;
                    packed_codes[byte_idx] |= (code & 0x03) << shift;
                    if self.with_qjl {
                        residual[i] =
                            val - TURBOQUANT_LLOYD_MAX_2BIT_CENTROIDS[code as usize] * inv_sqrt_d;
                    }
                }
            }
        }

        let (qjl_norm, qjl_signs) = match self.with_qjl {
            true => {
                // Transform residual back to original basis, then project through QJL Hadamard.
                fwht_inplace(&mut residual);
                for (r, &s_main) in residual.iter_mut().zip(self.signs_main.iter()) {
                    *r *= s_main;
                }
                let rn = l2_norm(&residual);
                let mut sign_bytes = vec![0u8; self.dim / 8];
                if rn > f32::EPSILON {
                    for (r, &s_qjl) in residual.iter_mut().zip(self.signs_qjl.iter()) {
                        *r *= s_qjl;
                    }
                    fwht_inplace(&mut residual);
                    for (i, &v) in residual.iter().enumerate() {
                        if v >= 0.0 {
                            sign_bytes[i >> 3] |= 1u8 << (i & 7);
                        }
                    }
                }
                (rn, sign_bytes)
            }
            false => (0.0, Vec::new()),
        };

        TurboQuantVector {
            dim: self.dim as u16,
            bits: self.bits,
            norm,
            packed_codes,
            qjl_norm,
            qjl_signs,
        }
    }

    /// Rotates a query vector once so hundreds or thousands of compressed vectors can be scored
    /// in microseconds with zero allocations.
    pub fn prepare_query(&self, query: &[f32]) -> PreparedTurboQuery {
        let mut unit = vec![0.0f32; self.dim];
        let copy_len = query.len().min(self.dim);
        unit[..copy_len].copy_from_slice(&query[..copy_len]);
        let norm = l2_norm(&unit);
        if norm <= f32::EPSILON {
            return PreparedTurboQuery {
                dim: self.dim,
                norm: 0.0,
                rotated_scaled: vec![0.0f32; self.dim],
                qjl_rotated: None,
            };
        }
        let inv_norm = 1.0f32 / norm;
        for v in unit.iter_mut() {
            *v *= inv_norm;
        }

        let mut rotated_scaled: Vec<f32> = unit
            .iter()
            .zip(self.signs_main.iter())
            .map(|(&v, &s)| v * s)
            .collect();
        fwht_inplace(&mut rotated_scaled);
        let inv_sqrt_d = 1.0f32 / (self.dim as f32).sqrt();
        for v in rotated_scaled.iter_mut() {
            *v *= inv_sqrt_d;
        }

        let qjl_rotated = match self.with_qjl {
            true => {
                let mut qj: Vec<f32> = unit
                    .iter()
                    .zip(self.signs_qjl.iter())
                    .map(|(&v, &s)| v * s)
                    .collect();
                fwht_inplace(&mut qj);
                Some(qj)
            }
            false => None,
        };

        PreparedTurboQuery {
            dim: self.dim,
            norm,
            rotated_scaled,
            qjl_rotated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_vec(dim: usize, seed: u64) -> Vec<f32> {
        let mut st = seed;
        (0..dim)
            .map(|_| {
                let u = (splitmix64(&mut st) >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
                (u * 2.0 - 1.0) as f32
            })
            .collect()
    }

    fn exact_cosine(a: &[f32], b: &[f32]) -> f32 {
        let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
        let denom = l2_norm(a) * l2_norm(b);
        match denom > f32::EPSILON {
            true => dot / denom,
            false => 0.0,
        }
    }

    #[test]
    fn fwht_is_exact_orthonormal_involution() {
        let orig = synthetic_vec(256, 42);
        let mut v = orig.clone();
        fwht_inplace(&mut v);
        assert!((l2_norm(&orig) - l2_norm(&v)).abs() < 1e-4);
        fwht_inplace(&mut v);
        for (a, b) in orig.iter().zip(v.iter()) {
            assert!((a - b).abs() < 1e-4, "FWHT must be self-inverse");
        }
    }

    #[test]
    fn turboquant_4bit_and_qjl_preserve_cosine_and_compress_tightly() {
        let codec4 = TurboQuantCodec::new(256, TurboQuantBits::Bits4, false);
        let codec4_qjl = TurboQuantCodec::new(256, TurboQuantBits::Bits4, true);
        let codec2 = TurboQuantCodec::new(256, TurboQuantBits::Bits2, true);

        let a = synthetic_vec(256, 1001);
        let mut b = a.clone();
        let noise = synthetic_vec(256, 2002);
        for (x, n) in b.iter_mut().zip(noise.iter()) {
            *x = *x * 0.75 + *n * 0.25;
        }
        let truth = exact_cosine(&a, &b);

        let enc4 = codec4.encode(&b);
        let blob = enc4.to_bytes();
        // Raw f32 = 1024 bytes; 4-bit packed + header = 140 bytes (>7x smaller)
        assert_eq!(blob.len(), 140);
        let roundtrip = TurboQuantVector::from_bytes(&blob).expect("roundtrip ok");
        assert_eq!(roundtrip, enc4);

        let est4 = codec4.prepare_query(&a).cosine(&roundtrip);
        let est4_qjl = codec4_qjl
            .prepare_query(&a)
            .cosine(&codec4_qjl.encode(&b));
        let est2 = codec2.prepare_query(&a).cosine(&codec2.encode(&b));

        assert!(
            (est4 - truth).abs() < 0.03,
            "4-bit cosine error too large: truth={truth}, est4={est4}"
        );
        assert!(
            (est4_qjl - truth).abs() < 0.03,
            "4-bit+QJL cosine error too large: truth={truth}, est4_qjl={est4_qjl}"
        );
        assert!(
            (est2 - truth).abs() < 0.12,
            "2-bit+QJL cosine error too large: truth={truth}, est2={est2}"
        );
    }

    #[test]
    fn turboquant_offline_text_catches_morphological_and_typo_variants() {
        let codec = TurboQuantCodec::default_memory_codec();
        let doc_throttle = codec.encode_text(
            "Exponential backoff throttling prevents 429 rate-limit failures in HTTP client retries",
        );
        let doc_unrelated = codec.encode_text(
            "CSS flexbox grid alignment and dark obsidian vermilion theme palette tokens",
        );

        let q = codec.prepare_text_query("throttled retry backof rate limits");
        let sim_hit = q.cosine(&doc_throttle);
        let sim_miss = q.cosine(&doc_unrelated);
        assert!(
            sim_hit > sim_miss + 0.15,
            "expected morphological match ({sim_hit}) to clearly outrank unrelated doc ({sim_miss})"
        );
    }

    #[test]
    fn turboquant_slab_b4_to_b2_cold_compaction_reclaims_ram_and_preserves_recall() {
        let codec = TurboQuantCodec::default_memory_codec();
        let mut slab = TurboQuantSlab::new(1, "offline".into(), codec.dim(), 16);

        let docs = [
            ("hot_0", "Rust ownership borrow checker lifetimes zero cost abstraction"),
            ("hot_1", "PostgreSQL B-tree index vacuum query plan explain analyze"),
            ("cold_2", "Kubernetes horizontal pod autoscaler deployment ingress cluster"),
            ("cold_3", "FastCDC rolling gear hash content defined chunking deduplication"),
            ("cold_4", "CSS grid container queries dark obsidian vermilion theme"),
            ("cold_5", "SQLite WAL journal mode busy timeout pragma cache size"),
        ];
        for (id, text) in docs {
            let v = codec.encode_text(text);
            slab.push(id.into(), "global".into(), &v);
        }

        let before = slab.slab_memory_bytes();
        let reclaimed = slab.compact_cold_tier(2);
        let after = slab.slab_memory_bytes();
        assert_eq!(slab.hot_len(), 2);
        assert_eq!(slab.cold_len(), 4);
        assert_eq!(slab.len(), 6);
        assert!(reclaimed > 0 && after < before, "before={before}, after={after}, reclaimed={reclaimed}");

        // Cold-tier 2-bit entry must still rank #1 for its exact topic!
        let q = codec.prepare_text_query("FastCDC gear hash chunking dedup");
        let hits = slab.search_top_k(&q, None, true, 0.10, 3);
        assert!(!hits.is_empty(), "cold-tier search should return hits");
        assert_eq!(hits[0].0, "cold_3", "hits={hits:?}");
    }

    #[test]
    fn cholesky_leverage_retains_unique_vector_in_hot_tier_and_incremental_upsert_tombstone_work() {
        let codec = TurboQuantCodec::default_memory_codec();
        let mut slab = TurboQuantSlab::new(1, "offline".into(), codec.dim(), 16);

        // 4 near-identical redundant clones + 1 rare unique fact
        for i in 0..4 {
            let v = codec.encode_text(
                "PostgreSQL connection pool max_connections limit set to 64 in production database",
            );
            slab.push(format!("clone_{i}"), "global".into(), &v);
        }
        let unique = codec.encode_text(
            "WebKitGTK Wayland compositor frame timing uses native ksni D-Bus StatusNotifierItem",
        );
        slab.push("unique_rare".into(), "global".into(), &unique);

        let reclaimed = slab.compact_cold_tier_by_leverage(2, &[]);
        assert!(reclaimed > 0);
        assert_eq!(slab.hot_len(), 2);
        assert!(
            slab.ids.iter().any(|id| id == "unique_rare"),
            "Cholesky leverage must keep rare unique vector in b4+QJL hot tier, hot={:?}",
            slab.ids
        );

        // Incremental upsert + tombstone work in-place without full rebuild
        let fresh = codec.encode_text("Strided KV cache reuse avoids batch correction amplification");
        assert!(slab.upsert_incremental(2, "inc_1".into(), "global".into(), &fresh));
        let q = codec.prepare_text_query("strided KV cache batch amplification");
        let h1 = slab.search_top_k(&q, None, true, 0.10, 3);
        assert_eq!(h1.first().map(|x| x.0.as_str()), Some("inc_1"));

        slab.tombstone(3, "inc_1");
        let h2 = slab.search_top_k(&q, None, true, 0.10, 3);
        assert!(h2.iter().all(|(id, _)| id != "inc_1"));
    }
}
