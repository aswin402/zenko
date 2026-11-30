//! Pure-Rust, zero-regex bounded PDF text extractor (`searchxyz` parity).
//! Supports both uncompressed and `/FlateDecode` (zlib via `flate2` pure-Rust backend)
//! content streams, literal `( ... )` strings with escapes/octal, hex `< ... >` strings
//! (including UTF-16BE BOM), `TJ` kerning arrays, and `Td`/`TD`/`T*` line breaks.

use flate2::read::ZlibDecoder;
use std::io::Read;
use zenko_core::{ZSEARCH_PDF_MAX_CHARS, ZSEARCH_PDF_MAX_STREAM_DECOMPRESS_BYTES};

/// Returns `true` when `Content-Type`, URL path, or `%PDF-` magic bytes indicate a PDF payload.
pub fn is_pdf_payload(content_type: Option<&str>, url: &str, bytes: &[u8]) -> bool {
    if let Some(ct) = content_type {
        let mime = ct
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if mime == "application/pdf" || mime == "application/x-pdf" {
            return true;
        }
    }
    if bytes.starts_with(b"%PDF-") {
        return true;
    }
    let path_part = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    path_part.ends_with(".pdf") && bytes.windows(5).take(64).any(|w| w == b"%PDF-")
}

/// Extracts readable UTF-8 text from raw PDF bytes with strict decompression and output bounds.
pub fn extract_pdf_text(bytes: &[u8], max_chars: usize) -> Option<String> {
    let cap = max_chars.clamp(400, ZSEARCH_PDF_MAX_CHARS);
    if !bytes.windows(5).take(64).any(|w| w == b"%PDF-") {
        return None;
    }

    let mut collected = String::new();
    let mut pos = 0usize;

    while pos < bytes.len() && collected.len() < cap {
        let Some(rel_stream) = find_bytes(&bytes[pos..], b"stream") else {
            break;
        };
        let stream_kw = pos + rel_stream;
        // Require `stream` to be followed immediately by `\r\n`, `\n`, or `\r`
        let data_start = match (bytes.get(stream_kw + 6), bytes.get(stream_kw + 7)) {
            (Some(b'\r'), Some(b'\n')) => stream_kw + 8,
            (Some(b'\n'), _) | (Some(b'\r'), _) => stream_kw + 7,
            _ => {
                pos = stream_kw + 6;
                continue;
            }
        };
        let Some(rel_end) = find_bytes(&bytes[data_start..], b"endstream") else {
            break;
        };
        let mut raw_stream = &bytes[data_start..data_start + rel_end];
        while raw_stream.ends_with(b"\n") || raw_stream.ends_with(b"\r") {
            raw_stream = &raw_stream[..raw_stream.len() - 1];
        }

        // Inspect dictionary slice right before `stream` to see if `/FlateDecode` is used
        let dict_start = stream_kw.saturating_sub(512);
        let dict_slice = &bytes[dict_start..stream_kw];
        let is_flate = find_bytes(dict_slice, b"FlateDecode").is_some();
        let is_image = find_bytes(dict_slice, b"/Image").is_some()
            || find_bytes(dict_slice, b"/DCTDecode").is_some()
            || find_bytes(dict_slice, b"/JPXDecode").is_some();

        if !is_image && !raw_stream.is_empty() {
            let decoded_buf: Option<Vec<u8>> = match is_flate {
                true => decompress_zlib_bounded(raw_stream, ZSEARCH_PDF_MAX_STREAM_DECOMPRESS_BYTES),
                false => Some(raw_stream.to_vec()),
            };
            if let Some(content) = decoded_buf
                && find_bytes(&content, b"BT").is_some()
            {
                let snippet = extract_text_from_content_stream(&content, cap.saturating_sub(collected.len()));
                if !snippet.trim().is_empty() {
                    if !collected.is_empty() {
                        collected.push_str("\n\n");
                    }
                    collected.push_str(snippet.trim());
                }
            }
        }

        pos = data_start + rel_end + 9;
    }

    let normalized = normalize_pdf_text(&collected, cap);
    match normalized.len() >= 16 {
        true => Some(normalized),
        false => None,
    }
}

fn decompress_zlib_bounded(raw: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut decoder = ZlibDecoder::new(raw);
    let mut out = Vec::with_capacity(raw.len().min(64 * 1024));
    let mut chunk = [0u8; 8192];
    loop {
        match decoder.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(limit.saturating_sub(out.len()));
                out.extend_from_slice(&chunk[..take]);
                if out.len() >= limit {
                    break;
                }
            }
            Err(_) => {
                return match out.is_empty() {
                    true => None,
                    false => Some(out),
                };
            }
        }
    }
    Some(out)
}

/// Finite-state lexer over a decompressed PDF content stream extracting `BT ... ET` text runs.
fn extract_text_from_content_stream(stream: &[u8], max_chars: usize) -> String {
    let mut out = String::new();
    let mut in_bt = false;
    let mut i = 0usize;
    let mut pending_tokens: Vec<String> = Vec::new();

    while i < stream.len() && out.len() < max_chars {
        let b = stream[i];
        match b {
            b'%' => {
                while i < stream.len() && stream[i] != b'\n' && stream[i] != b'\r' {
                    i += 1;
                }
            }
            b'(' if in_bt => {
                let (s, next_i) = parse_pdf_literal_string(stream, i);
                if !s.is_empty() {
                    pending_tokens.push(s);
                }
                i = next_i;
            }
            b'<' if in_bt && stream.get(i + 1) != Some(&b'<') => {
                let (s, next_i) = parse_pdf_hex_string(stream, i);
                if !s.is_empty() {
                    pending_tokens.push(s);
                }
                i = next_i;
            }
            b'[' if in_bt => {
                let (s, next_i) = parse_pdf_tj_array(stream, i);
                if !s.is_empty() {
                    pending_tokens.push(s);
                }
                i = next_i;
            }
            c if c.is_ascii_alphabetic() || c == b'\'' || c == b'"' => {
                let start = i;
                i += 1;
                while i < stream.len()
                    && (stream[i].is_ascii_alphanumeric() || stream[i] == b'*' || stream[i] == b'\'')
                {
                    i += 1;
                }
                let op = &stream[start..i];
                match op {
                    b"BT" => {
                        in_bt = true;
                        pending_tokens.clear();
                    }
                    b"ET" => {
                        in_bt = false;
                        pending_tokens.clear();
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    b"Tj" | b"TJ" if in_bt => {
                        for tok in pending_tokens.drain(..) {
                            push_pdf_piece(&mut out, &tok);
                        }
                    }
                    b"'" | b"\"" if in_bt => {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        for tok in pending_tokens.drain(..) {
                            push_pdf_piece(&mut out, &tok);
                        }
                    }
                    b"Td" | b"TD" | b"T*" | b"Tm" if in_bt => {
                        if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                            out.push(match op {
                                b"T*" => '\n',
                                _ => ' ',
                            });
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    out
}

fn push_pdf_piece(out: &mut String, piece: &str) {
    if piece.is_empty() {
        return;
    }
    out.push_str(piece);
}

fn parse_pdf_literal_string(stream: &[u8], start: usize) -> (String, usize) {
    let mut i = start + 1;
    let mut depth = 1usize;
    let mut raw_bytes: Vec<u8> = Vec::new();

    while i < stream.len() && depth > 0 {
        match stream[i] {
            b'\\' => {
                i += 1;
                if i >= stream.len() {
                    break;
                }
                match stream[i] {
                    b'n' => {
                        raw_bytes.push(b'\n');
                        i += 1;
                    }
                    b'r' => {
                        raw_bytes.push(b'\r');
                        i += 1;
                    }
                    b't' => {
                        raw_bytes.push(b'\t');
                        i += 1;
                    }
                    b'b' => {
                        raw_bytes.push(0x08);
                        i += 1;
                    }
                    b'f' => {
                        raw_bytes.push(0x0c);
                        i += 1;
                    }
                    b'(' | b')' | b'\\' => {
                        raw_bytes.push(stream[i]);
                        i += 1;
                    }
                    b'\r' => {
                        i += 1;
                        if stream.get(i) == Some(&b'\n') {
                            i += 1;
                        }
                    }
                    b'\n' => {
                        i += 1;
                    }
                    d @ b'0'..=b'7' => {
                        let mut val = (d - b'0') as u16;
                        i += 1;
                        for _ in 0..2 {
                            if let Some(&nd) = stream.get(i)
                                && (b'0'..=b'7').contains(&nd)
                            {
                                val = val * 8 + (nd - b'0') as u16;
                                i += 1;
                            } else {
                                break;
                            }
                        }
                        raw_bytes.push((val & 0xff) as u8);
                    }
                    other => {
                        raw_bytes.push(other);
                        i += 1;
                    }
                }
            }
            b'(' => {
                depth += 1;
                raw_bytes.push(b'(');
                i += 1;
            }
            b')' => {
                depth -= 1;
                if depth > 0 {
                    raw_bytes.push(b')');
                }
                i += 1;
            }
            b => {
                raw_bytes.push(b);
                i += 1;
            }
        }
    }
    (decode_pdf_bytes(&raw_bytes), i)
}

fn parse_pdf_hex_string(stream: &[u8], start: usize) -> (String, usize) {
    let mut i = start + 1;
    let mut nibbles: Vec<u8> = Vec::new();
    while i < stream.len() && stream[i] != b'>' {
        if let Some(n) = hex_nibble(stream[i]) {
            nibbles.push(n);
        }
        i += 1;
    }
    if i < stream.len() && stream[i] == b'>' {
        i += 1;
    }
    if nibbles.len() % 2 == 1 {
        nibbles.push(0);
    }
    let bytes: Vec<u8> = nibbles
        .chunks_exact(2)
        .map(|pair| (pair[0] << 4) | pair[1])
        .collect();
    (decode_pdf_bytes(&bytes), i)
}

fn parse_pdf_tj_array(stream: &[u8], start: usize) -> (String, usize) {
    let mut i = start + 1;
    let mut combined = String::new();
    while i < stream.len() && stream[i] != b']' {
        match stream[i] {
            b'(' => {
                let (s, next_i) = parse_pdf_literal_string(stream, i);
                combined.push_str(&s);
                i = next_i;
            }
            b'<' if stream.get(i + 1) != Some(&b'<') => {
                let (s, next_i) = parse_pdf_hex_string(stream, i);
                combined.push_str(&s);
                i = next_i;
            }
            b'-' | b'0'..=b'9' => {
                let num_start = i;
                i += 1;
                while i < stream.len() && (stream[i].is_ascii_digit() || stream[i] == b'.') {
                    i += 1;
                }
                if let Ok(kern) = std::str::from_utf8(&stream[num_start..i])
                    .unwrap_or("")
                    .parse::<f32>()
                    && kern <= -120.0
                    && !combined.ends_with(' ')
                    && !combined.is_empty()
                {
                    combined.push(' ');
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    if i < stream.len() && stream[i] == b']' {
        i += 1;
    }
    (combined, i)
}

fn decode_pdf_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xfe && bytes[1] == 0xff {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn normalize_pdf_text(raw: &str, max_chars: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let mut clean = String::new();
        let mut prev_ws = true;
        for ch in line.chars() {
            if ch.is_control() && ch != '\t' {
                continue;
            }
            if ch.is_whitespace() {
                if !prev_ws {
                    clean.push(' ');
                    prev_ws = true;
                }
            } else {
                clean.push(ch);
                prev_ws = false;
            }
        }
        let trimmed = clean.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
    }
    let mut joined = lines.join("\n");
    if joined.len() > max_chars {
        let cut = joined.floor_char_boundary(max_chars.saturating_sub(24));
        joined.truncate(cut);
        joined.push_str("\n…[truncated PDF text]");
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    #[test]
    fn pdf_extractor_decodes_uncompressed_and_flate_streams_with_tj_and_utf16_hex() {
        let content_stream = b"BT /F1 12 Tf (Zenko Native \\(Rust\\) PDF) Tj T* [(Fast) -220 (Zero) -220 (Regex)] TJ T* <FEFF004F004B> Tj ET";
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(content_stream).expect("zlib write");
        let compressed = enc.finish().expect("zlib finish");

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n1 0 obj\n<< /Length ");
        pdf.extend_from_slice(compressed.len().to_string().as_bytes());
        pdf.extend_from_slice(b" /Filter /FlateDecode >>\nstream\n");
        pdf.extend_from_slice(&compressed);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF");

        assert!(is_pdf_payload(Some("application/pdf"), "https://arxiv.org/pdf/2501.00001", &pdf));
        let text = extract_pdf_text(&pdf, 4000).expect("extracted pdf text");
        assert!(text.contains("Zenko Native (Rust) PDF"), "text={text}");
        assert!(text.contains("Fast Zero Regex"), "text={text}");
        assert!(text.contains("OK"), "utf16 hex failed: {text}");
    }
}
