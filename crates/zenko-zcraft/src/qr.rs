//! 100% pure-Rust ISO/IEC 18004 QR Code encoder (Byte mode, Error Correction Level M,
//! Versions 1–10 up to 213 UTF-8 bytes) + crisp `krilla` vector renderer + PNG encoder.
//!
//! Zero external QR crates, zero regex, zero `.unwrap()`.

use crate::constants::Rgb8;
use crate::error::{ZCraftError, ZCraftResult};
use hayro::vello_cpu::Pixmap;
use hayro::vello_cpu::color::PremulRgba8;
use krilla::color::rgb;
use krilla::geom::PathBuilder;
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;

/// Declarative ISO/IEC 18004 Version 1–10 EC Level M parameters:
/// `(version, total_codewords, ec_per_block, g1_blocks, g1_data_cw, g2_blocks, g2_data_cw, align_coords)`
struct QrVersionSpec {
    version: u8,
    ec_per_block: usize,
    g1_blocks: usize,
    g1_data_cw: usize,
    g2_blocks: usize,
    g2_data_cw: usize,
    align_centers: &'static [usize],
}

impl QrVersionSpec {
    const fn total_data_cw(&self) -> usize {
        self.g1_blocks * self.g1_data_cw + self.g2_blocks * self.g2_data_cw
    }

    /// Max raw UTF-8 byte capacity in Byte mode (4-bit mode + 8/16-bit length header).
    const fn byte_capacity(&self) -> usize {
        let header_bits = if self.version <= 9 { 12 } else { 20 };
        (self.total_data_cw() * 8 - header_bits) / 8
    }
}

const QR_VERSIONS_M: &[QrVersionSpec] = &[
    QrVersionSpec { version: 1,  ec_per_block: 10, g1_blocks: 1, g1_data_cw: 16, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[] },
    QrVersionSpec { version: 2,  ec_per_block: 16, g1_blocks: 1, g1_data_cw: 28, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[6, 18] },
    QrVersionSpec { version: 3,  ec_per_block: 26, g1_blocks: 1, g1_data_cw: 44, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[6, 22] },
    QrVersionSpec { version: 4,  ec_per_block: 18, g1_blocks: 2, g1_data_cw: 32, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[6, 26] },
    QrVersionSpec { version: 5,  ec_per_block: 24, g1_blocks: 2, g1_data_cw: 43, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[6, 30] },
    QrVersionSpec { version: 6,  ec_per_block: 16, g1_blocks: 4, g1_data_cw: 27, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[6, 34] },
    QrVersionSpec { version: 7,  ec_per_block: 18, g1_blocks: 4, g1_data_cw: 31, g2_blocks: 0, g2_data_cw: 0,  align_centers: &[6, 22, 38] },
    QrVersionSpec { version: 8,  ec_per_block: 22, g1_blocks: 2, g1_data_cw: 38, g2_blocks: 2, g2_data_cw: 39, align_centers: &[6, 24, 42] },
    QrVersionSpec { version: 9,  ec_per_block: 22, g1_blocks: 3, g1_data_cw: 36, g2_blocks: 2, g2_data_cw: 37, align_centers: &[6, 26, 46] },
    QrVersionSpec { version: 10, ec_per_block: 26, g1_blocks: 4, g1_data_cw: 43, g2_blocks: 1, g2_data_cw: 44, align_centers: &[6, 28, 50] },
];

/// ISO 18004 BCH(18,6) version info bitstrings for versions 7..=10.
const VERSION_INFO_BITS: &[(u8, u32)] = &[
    (7, 0x07C94),
    (8, 0x085BC),
    (9, 0x09A99),
    (10, 0x0A4D3),
];

#[derive(Debug, Clone)]
pub struct QrMatrix {
    pub version: u8,
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.modules.get(y * self.size + x).copied().unwrap_or(false)
    }
}

/// Encodes `data` into a standard scannable ISO/IEC 18004 QR Code (EC Level M, Versions 1–10).
pub fn encode_qr_matrix(data: &str) -> ZCraftResult<QrMatrix> {
    let payload = data.as_bytes();
    if payload.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "QR code payload cannot be empty",
            "Provide a non-empty URL, payment string, or text payload.",
        ));
    }
    let spec = QR_VERSIONS_M
        .iter()
        .find(|v| payload.len() <= v.byte_capacity())
        .ok_or_else(|| {
            ZCraftError::invalid_arg(
                format!(
                    "QR code payload ({} bytes) exceeds Version 10-M limit (213 bytes)",
                    payload.len()
                ),
                "Shorten the QR code payload to 213 UTF-8 bytes or fewer.",
            )
        })?;

    // 1. Encode Byte-mode bitstream: mode(0100) + char count + payload + terminator + pad bytes
    let total_data_cw = spec.total_data_cw();
    let mut bits: Vec<bool> = Vec::with_capacity(total_data_cw * 8);
    push_bits(&mut bits, 0b0100, 4);
    let len_bits = if spec.version <= 9 { 8 } else { 16 };
    push_bits(&mut bits, payload.len() as u32, len_bits);
    for &b in payload {
        push_bits(&mut bits, u32::from(b), 8);
    }
    let max_bits = total_data_cw * 8;
    let term_len = (max_bits.saturating_sub(bits.len())).min(4);
    push_bits(&mut bits, 0, term_len);
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }

    let mut data_cw: Vec<u8> = Vec::with_capacity(total_data_cw);
    for chunk in bits.chunks_exact(8) {
        let mut byte = 0u8;
        for &bit in chunk {
            byte = (byte << 1) | u8::from(bit);
        }
        data_cw.push(byte);
    }
    let pad_bytes = [0xECu8, 0x11u8];
    let mut pad_idx = 0usize;
    while data_cw.len() < total_data_cw {
        data_cw.push(pad_bytes[pad_idx & 1]);
        pad_idx += 1;
    }

    // 2. Partition into RS blocks, compute GF(256) Reed-Solomon ECC, and interleave codewords
    let gen_poly = rs_generator_poly(spec.ec_per_block);
    let mut data_blocks: Vec<Vec<u8>> = Vec::with_capacity(spec.g1_blocks + spec.g2_blocks);
    let mut ec_blocks: Vec<Vec<u8>> = Vec::with_capacity(spec.g1_blocks + spec.g2_blocks);
    let mut offset = 0usize;
    for _ in 0..spec.g1_blocks {
        let slice = &data_cw[offset..offset + spec.g1_data_cw];
        offset += spec.g1_data_cw;
        ec_blocks.push(rs_remainder(slice, &gen_poly));
        data_blocks.push(slice.to_vec());
    }
    for _ in 0..spec.g2_blocks {
        let slice = &data_cw[offset..offset + spec.g2_data_cw];
        offset += spec.g2_data_cw;
        ec_blocks.push(rs_remainder(slice, &gen_poly));
        data_blocks.push(slice.to_vec());
    }

    let max_d = spec.g1_data_cw.max(spec.g2_data_cw);
    let mut interleaved: Vec<u8> = Vec::with_capacity(
        total_data_cw + (spec.g1_blocks + spec.g2_blocks) * spec.ec_per_block,
    );
    for i in 0..max_d {
        for blk in &data_blocks {
            if let Some(&b) = blk.get(i) {
                interleaved.push(b);
            }
        }
    }
    for i in 0..spec.ec_per_block {
        for blk in &ec_blocks {
            if let Some(&b) = blk.get(i) {
                interleaved.push(b);
            }
        }
    }

    // 3. Construct matrix with function patterns + reserved format/version areas
    let size = usize::from(spec.version) * 4 + 17;
    let mut base = vec![false; size * size];
    let mut is_func = vec![false; size * size];

    place_finder(&mut base, &mut is_func, size, 0, 0);
    place_finder(&mut base, &mut is_func, size, size - 7, 0);
    place_finder(&mut base, &mut is_func, size, 0, size - 7);

    // Timing patterns
    for i in 8..(size - 8) {
        let dark = i % 2 == 0;
        set_func(&mut base, &mut is_func, size, i, 6, dark);
        set_func(&mut base, &mut is_func, size, 6, i, dark);
    }

    // Alignment patterns
    for &cy in spec.align_centers {
        for &cx in spec.align_centers {
            let overlaps_finder = (cx <= 8 && cy <= 8)
                || (cx >= size - 9 && cy <= 8)
                || (cx <= 8 && cy >= size - 9);
            if !overlaps_finder {
                place_alignment(&mut base, &mut is_func, size, cx, cy);
            }
        }
    }

    // Reserve format info strips + fixed dark module
    for i in 0..9 {
        if i != 6 {
            is_func[8 * size + i] = true;
            is_func[i * size + 8] = true;
        }
    }
    for i in 0..8 {
        is_func[8 * size + (size - 1 - i)] = true;
        is_func[(size - 1 - i) * size + 8] = true;
    }
    set_func(&mut base, &mut is_func, size, 8, size - 8, true);

    // Version info blocks (versions >= 7)
    if let Some(&(_, vbits)) = VERSION_INFO_BITS.iter().find(|(v, _)| *v == spec.version) {
        for i in 0..18 {
            let dark = ((vbits >> i) & 1) != 0;
            let a = size - 11 + (i % 3);
            let b = i / 3;
            set_func(&mut base, &mut is_func, size, a, b, dark);
            set_func(&mut base, &mut is_func, size, b, a, dark);
        }
    }

    // 4. Zig-zag data bit placement
    let mut bit_idx = 0usize;
    let total_bits = interleaved.len() * 8;
    let mut upward = true;
    let mut col = size as isize - 1;
    while col >= 1 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..size {
            let row = if upward { size - 1 - step } else { step };
            for dx in [0isize, -1isize] {
                let cx = (col + dx) as usize;
                let idx = row * size + cx;
                if !is_func[idx] {
                    let bit = if bit_idx < total_bits {
                        ((interleaved[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    base[idx] = bit;
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        col -= 2;
    }

    // 5. Evaluate all 8 ISO 18004 masks and pick the lowest penalty score
    let mut best_modules = base.clone();
    let mut best_penalty = u32::MAX;
    for mask in 0u8..8u8 {
        let mut cand = base.clone();
        for y in 0..size {
            for x in 0..size {
                let idx = y * size + x;
                if !is_func[idx] && mask_predicate(mask, x, y) {
                    cand[idx] = !cand[idx];
                }
            }
        }
        apply_format_bits(&mut cand, size, mask);
        let penalty = compute_mask_penalty(&cand, size);
        if penalty < best_penalty {
            best_penalty = penalty;
            best_modules = cand;
        }
    }

    Ok(QrMatrix {
        version: spec.version,
        size,
        modules: best_modules,
    })
}

/// Draws a crisp resolution-independent vector QR code onto a `krilla` PDF surface.
pub fn draw_qr_on_surface(
    surface: &mut Surface<'_>,
    qr: &QrMatrix,
    x: f32,
    y: f32,
    size_pt: f32,
    fg: Rgb8,
    bg: Rgb8,
) {
    let quiet = 4usize;
    let total_cells = qr.size + quiet * 2;
    let cell = size_pt / (total_cells as f32);

    // Quiet zone background rectangle
    let mut bg_pb = PathBuilder::new();
    bg_pb.move_to(x, y);
    bg_pb.line_to(x + size_pt, y);
    bg_pb.line_to(x + size_pt, y + size_pt);
    bg_pb.line_to(x, y + size_pt);
    bg_pb.close();
    if let Some(path) = bg_pb.finish() {
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(bg.r, bg.g, bg.b).into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        surface.draw_path(&path);
    }

    // Batch all dark QR modules into a single compound vector Path (super fast & tiny PDF stream!)
    let mut fg_pb = PathBuilder::new();
    let mut has_dark = false;
    for row in 0..qr.size {
        let mut col = 0usize;
        while col < qr.size {
            if !qr.get(col, row) {
                col += 1;
                continue;
            }
            // Merge horizontal runs of dark modules into a single rectangle
            let run_start = col;
            while col < qr.size && qr.get(col, row) {
                col += 1;
            }
            let rx = x + ((quiet + run_start) as f32) * cell;
            let ry = y + ((quiet + row) as f32) * cell;
            let rw = ((col - run_start) as f32) * cell;
            fg_pb.move_to(rx, ry);
            fg_pb.line_to(rx + rw, ry);
            fg_pb.line_to(rx + rw, ry + cell);
            fg_pb.line_to(rx, ry + cell);
            fg_pb.close();
            has_dark = true;
        }
    }
    if has_dark && let Some(path) = fg_pb.finish() {
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(fg.r, fg.g, fg.b).into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        surface.draw_path(&path);
    }
}

/// Renders a QR matrix into a crisp PNG byte buffer using `hayro::vello_cpu::Pixmap` (zero extra deps).
pub fn qr_matrix_to_png(
    qr: &QrMatrix,
    module_px: u16,
    quiet_zone: usize,
    fg: Rgb8,
    bg: Rgb8,
) -> ZCraftResult<Vec<u8>> {
    let mpx = usize::from(module_px.clamp(2, 16));
    let total_modules = qr.size + quiet_zone * 2;
    let dim = (total_modules * mpx) as u16;
    let mut pixmap = Pixmap::new(dim, dim);
    let fg_px = PremulRgba8::from_u8_array([fg.r, fg.g, fg.b, 255]);
    let bg_px = PremulRgba8::from_u8_array([bg.r, bg.g, bg.b, 255]);
    pixmap.data_mut().fill(bg_px);

    let stride = usize::from(dim);
    let buf = pixmap.data_mut();
    for row in 0..qr.size {
        for col in 0..qr.size {
            if !qr.get(col, row) {
                continue;
            }
            let x0 = (quiet_zone + col) * mpx;
            let y0 = (quiet_zone + row) * mpx;
            for dy in 0..mpx {
                let row_off = (y0 + dy) * stride + x0;
                for dx in 0..mpx {
                    if let Some(slot) = buf.get_mut(row_off + dx) {
                        *slot = fg_px;
                    }
                }
            }
        }
    }

    pixmap.into_png().map_err(|e| {
        ZCraftError::layout(
            format!("QR PNG encoding failed: {e}"),
            "Retry QR code generation.",
        )
    })
}

// ── Internal GF(256) Reed-Solomon & Matrix Construction Helpers ──────────────

fn push_bits(out: &mut Vec<bool>, val: u32, count: usize) {
    for i in (0..count).rev() {
        out.push(((val >> i) & 1) != 0);
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D; // x^8 + x^4 + x^3 + x^2 + 1 (0x11D)
        }
        b >>= 1;
    }
    res
}

fn rs_generator_poly(degree: usize) -> Vec<u8> {
    let mut poly = vec![0u8; degree];
    if let Some(last) = poly.last_mut() {
        *last = 1;
    }
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            let next_term = if j + 1 < degree { poly[j + 1] } else { 0 };
            poly[j] = gf_mul(poly[j], root) ^ next_term;
        }
        root = gf_mul(root, 2);
    }
    poly
}

fn rs_remainder(data: &[u8], gen_poly: &[u8]) -> Vec<u8> {
    let mut rem = vec![0u8; gen_poly.len()];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        if let Some(last) = rem.last_mut() {
            *last = 0;
        }
        for (r, &g) in rem.iter_mut().zip(gen_poly.iter()) {
            *r ^= gf_mul(g, factor);
        }
    }
    rem
}

fn set_func(base: &mut [bool], is_func: &mut [bool], size: usize, x: usize, y: usize, dark: bool) {
    if x < size && y < size {
        let idx = y * size + x;
        base[idx] = dark;
        is_func[idx] = true;
    }
}

fn place_finder(base: &mut [bool], is_func: &mut [bool], size: usize, x0: usize, y0: usize) {
    for dy in -1isize..=7 {
        for dx in -1isize..=7 {
            let xx = x0 as isize + dx;
            let yy = y0 as isize + dy;
            if xx < 0 || yy < 0 || xx >= size as isize || yy >= size as isize {
                continue;
            }
            let in_box = (0..=6).contains(&dx) && (0..=6).contains(&dy);
            let dark = in_box
                && (dx == 0
                    || dx == 6
                    || dy == 0
                    || dy == 6
                    || ((2..=4).contains(&dx) && (2..=4).contains(&dy)));
            set_func(base, is_func, size, xx as usize, yy as usize, dark);
        }
    }
}

fn place_alignment(base: &mut [bool], is_func: &mut [bool], size: usize, cx: usize, cy: usize) {
    for dy in -2isize..=2 {
        for dx in -2isize..=2 {
            let dist = dx.abs().max(dy.abs());
            let dark = dist != 1;
            set_func(
                base,
                is_func,
                size,
                (cx as isize + dx) as usize,
                (cy as isize + dy) as usize,
                dark,
            );
        }
    }
}

fn mask_predicate(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => ((y / 2) + (x / 3)).is_multiple_of(2),
        5 => ((x * y) % 2) + ((x * y) % 3) == 0,
        6 => (((x * y) % 2) + ((x * y) % 3)).is_multiple_of(2),
        _ => (((x + y) % 2) + ((x * y) % 3)).is_multiple_of(2),
    }
}

fn apply_format_bits(modules: &mut [bool], size: usize, mask: u8) {
    // EC Level M = 0b00 (ISO 18004 format indicator for M is 00!)
    let data = u32::from(mask & 7); // (0b00 << 3) | mask
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    let bits = ((data << 10) | rem) ^ 0x5412;

    // Top-left around finder
    for i in 0..6 {
        modules[i * size + 8] = ((bits >> i) & 1) != 0;
    }
    modules[7 * size + 8] = ((bits >> 6) & 1) != 0;
    modules[8 * size + 8] = ((bits >> 7) & 1) != 0;
    modules[8 * size + 7] = ((bits >> 8) & 1) != 0;
    for i in 9..15 {
        modules[8 * size + (14 - i)] = ((bits >> i) & 1) != 0;
    }
    // Top-right & bottom-left copies
    for i in 0..8 {
        modules[8 * size + (size - 1 - i)] = ((bits >> i) & 1) != 0;
    }
    for i in 8..15 {
        modules[(size - 15 + i) * size + 8] = ((bits >> i) & 1) != 0;
    }
    modules[(size - 8) * size + 8] = true; // fixed dark module
}

fn compute_mask_penalty(m: &[bool], size: usize) -> u32 {
    let mut penalty = 0u32;
    let at = |x: usize, y: usize| m[y * size + x];

    // Rule 1: runs of >= 5 same-color modules in rows & cols
    for y in 0..size {
        let mut run_color = at(0, y);
        let mut run_len = 1u32;
        for x in 1..size {
            if at(x, y) == run_color {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                run_color = at(x, y);
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }
    for x in 0..size {
        let mut run_color = at(x, 0);
        let mut run_len = 1u32;
        for y in 1..size {
            if at(x, y) == run_color {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                run_color = at(x, y);
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }

    // Rule 2: 2x2 monochrome blocks
    for y in 0..(size - 1) {
        for x in 0..(size - 1) {
            let c = at(x, y);
            if c == at(x + 1, y) && c == at(x, y + 1) && c == at(x + 1, y + 1) {
                penalty += 3;
            }
        }
    }

    // Rule 4: balance of dark modules vs 50%
    let dark_count = m.iter().filter(|&&b| b).count();
    let total = size * size;
    let pct_diff = ((dark_count as isize * 100 / total as isize) - 50).unsigned_abs() as u32;
    penalty += (pct_diff / 5) * 10;
    penalty
}
