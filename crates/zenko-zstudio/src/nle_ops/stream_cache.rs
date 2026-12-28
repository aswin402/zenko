//! Pure-Rust Safe LZ4 Block Codec & Bounded LRU Frame Cache (zero `unsafe`, zero dependencies).
//!
//! Used by Zenko ZStudio's streaming video/preview pipeline to hold compressed RGBA frames
//! in a strict memory budget (`DEFAULT_LZ4_CACHE_BYTES`) for instant scrub & re-render cache hits.

use crate::error::{ZStudioError, ZStudioResult};
use crate::nle_ops::DEFAULT_LZ4_CACHE_BYTES;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

const HASH_LOG: u32 = 12;
const HASH_SIZE: usize = 1 << HASH_LOG;
const MIN_MATCH: usize = 4;
const LAST_LITERALS: usize = 5;
const MAX_DISTANCE: usize = 65_535;

#[inline]
fn hash4(data: &[u8], pos: usize) -> usize {
    let v = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
    ((v.wrapping_mul(2_654_435_761)) >> (32 - HASH_LOG)) as usize
}

#[inline]
fn write_extra_len(out: &mut Vec<u8>, mut extra: usize) {
    while extra >= 255 {
        out.push(255);
        extra -= 255;
    }
    out.push(extra as u8);
}

/// Compresses raw bytes into standard LZ4 raw block format (100% safe Rust, zero `unsafe`).
pub fn lz4_compress_block(input: &[u8]) -> Vec<u8> {
    let n = input.len();
    if n == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(n / 2 + 16);
    if n < MIN_MATCH + LAST_LITERALS + 1 {
        let token = (n.min(15) as u8) << 4;
        out.push(token);
        if n >= 15 {
            write_extra_len(&mut out, n - 15);
        }
        out.extend_from_slice(input);
        return out;
    }

    let mut table = [u32::MAX; HASH_SIZE];
    let match_limit = n - LAST_LITERALS;
    let mflimit = n - LAST_LITERALS - MIN_MATCH;
    let mut anchor = 0usize;
    let mut ip = 0usize;

    while ip <= mflimit {
        let h = hash4(input, ip);
        let prev = table[h];
        table[h] = ip as u32;

        if prev != u32::MAX {
            let ref_pos = prev as usize;
            let dist = ip - ref_pos;
            if dist > 0
                && dist <= MAX_DISTANCE
                && input[ref_pos..ref_pos + 4] == input[ip..ip + 4]
            {
                let mut mlen = MIN_MATCH;
                while ip + mlen < match_limit && input[ref_pos + mlen] == input[ip + mlen] {
                    mlen += 1;
                }

                let lit_len = ip - anchor;
                let ml_code = mlen - MIN_MATCH;
                let token = ((lit_len.min(15) as u8) << 4) | (ml_code.min(15) as u8);
                out.push(token);
                if lit_len >= 15 {
                    write_extra_len(&mut out, lit_len - 15);
                }
                out.extend_from_slice(&input[anchor..ip]);
                out.extend_from_slice(&(dist as u16).to_le_bytes());
                if ml_code >= 15 {
                    write_extra_len(&mut out, ml_code - 15);
                }

                ip += mlen;
                anchor = ip;
                continue;
            }
        }
        ip += 1;
    }

    // Trailing literals
    let lit_len = n - anchor;
    let token = (lit_len.min(15) as u8) << 4;
    out.push(token);
    if lit_len >= 15 {
        write_extra_len(&mut out, lit_len - 15);
    }
    out.extend_from_slice(&input[anchor..n]);
    out
}

/// Decompresses an LZ4 raw block back into exactly `expected_len` bytes with full bounds checks.
pub fn lz4_decompress_block(compressed: &[u8], expected_len: usize) -> ZStudioResult<Vec<u8>> {
    if expected_len == 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(expected_len);
    let mut pos = 0usize;
    let len = compressed.len();

    while pos < len {
        let token = compressed[pos];
        pos += 1;

        let mut lit_len = usize::from(token >> 4);
        if lit_len == 15 {
            loop {
                let b = *compressed
                    .get(pos)
                    .ok_or_else(|| ZStudioError::encode("truncated LZ4 literal length"))?;
                pos += 1;
                lit_len += usize::from(b);
                if b != 255 {
                    break;
                }
            }
        }
        if pos + lit_len > len || out.len() + lit_len > expected_len {
            return Err(ZStudioError::encode("corrupt LZ4 literal slice bounds"));
        }
        out.extend_from_slice(&compressed[pos..pos + lit_len]);
        pos += lit_len;

        if pos >= len {
            break;
        }
        if pos + 2 > len {
            return Err(ZStudioError::encode("truncated LZ4 match offset"));
        }
        let dist = usize::from(u16::from_le_bytes([compressed[pos], compressed[pos + 1]]));
        pos += 2;
        if dist == 0 || dist > out.len() {
            return Err(ZStudioError::encode("invalid LZ4 back-reference distance"));
        }

        let mut match_len = usize::from(token & 0x0F) + MIN_MATCH;
        if (token & 0x0F) == 15 {
            loop {
                let b = *compressed
                    .get(pos)
                    .ok_or_else(|| ZStudioError::encode("truncated LZ4 match length"))?;
                pos += 1;
                match_len += usize::from(b);
                if b != 255 {
                    break;
                }
            }
        }
        if out.len() + match_len > expected_len {
            return Err(ZStudioError::encode("LZ4 match exceeds expected output size"));
        }
        for src in (out.len() - dist..).take(match_len) {
            let byte = out[src];
            out.push(byte);
        }
    }

    if out.len() != expected_len {
        return Err(ZStudioError::encode(format!(
            "LZ4 output length mismatch: got {}, expected {expected_len}",
            out.len()
        )));
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Lz4CacheStats {
    pub frames: usize,
    pub compressed_bytes: usize,
    pub raw_bytes: usize,
    pub compression_ratio: f32,
    pub hits: u64,
    pub misses: u64,
}

struct CachedFrame {
    compressed: Vec<u8>,
    raw_len: usize,
}

/// Bounded-RAM LZ4-compressed RGBA frame cache for instant preview scrub & repeated frame reuse.
pub struct Lz4FrameCache {
    max_bytes: usize,
    cur_compressed: usize,
    cur_raw: usize,
    entries: HashMap<u64, CachedFrame>,
    order: VecDeque<u64>,
    hits: u64,
    misses: u64,
}

impl Default for Lz4FrameCache {
    fn default() -> Self {
        Self::new(DEFAULT_LZ4_CACHE_BYTES)
    }
}

impl Lz4FrameCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(64 * 1024),
            cur_compressed: 0,
            cur_raw: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
            hits: 0,
            misses: 0,
        }
    }

    pub fn insert(&mut self, key: u64, raw_rgba: &[u8]) {
        let compressed = lz4_compress_block(raw_rgba);
        let c_len = compressed.len();
        if c_len > self.max_bytes {
            return;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.cur_compressed = self.cur_compressed.saturating_sub(old.compressed.len());
            self.cur_raw = self.cur_raw.saturating_sub(old.raw_len);
        }
        while self.cur_compressed + c_len > self.max_bytes {
            let Some(evict_key) = self.order.pop_front() else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&evict_key) {
                self.cur_compressed = self.cur_compressed.saturating_sub(evicted.compressed.len());
                self.cur_raw = self.cur_raw.saturating_sub(evicted.raw_len);
            }
        }
        self.cur_compressed += c_len;
        self.cur_raw += raw_rgba.len();
        self.entries.insert(
            key,
            CachedFrame {
                compressed,
                raw_len: raw_rgba.len(),
            },
        );
        self.order.push_back(key);
    }

    pub fn get(&mut self, key: u64) -> Option<Vec<u8>> {
        if let Some(entry) = self.entries.get(&key)
            && let Ok(raw) = lz4_decompress_block(&entry.compressed, entry.raw_len)
        {
            self.hits += 1;
            return Some(raw);
        }
        self.misses += 1;
        None
    }

    pub fn stats(&self) -> Lz4CacheStats {
        let ratio = if self.cur_compressed > 0 {
            (self.cur_raw as f32) / (self.cur_compressed as f32)
        } else {
            1.0
        };
        Lz4CacheStats {
            frames: self.entries.len(),
            compressed_bytes: self.cur_compressed,
            raw_bytes: self.cur_raw,
            compression_ratio: ratio,
            hits: self.hits,
            misses: self.misses,
        }
    }
}
