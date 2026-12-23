//! Pure-Rust zip-bomb-safe OOXML container reader/writer + zero-regex XML event FSM.
//!
//! Built directly on `flate2` (Deflate + CRC32) with zero extra ZIP/XML crate overhead:
//! - Preserves unmodified archive entries byte-for-byte ("preserve or report" lossless round-trip)
//! - Enforces entry count, single-entry bytes, total bytes, expansion ratio, and path-traversal caps
//! - Provides a deterministic zero-regex XML tokenizer + entity encoder/decoder for Stages 2–4

use crate::constants::{
    MAX_ZIP_ENTRIES, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_EXPANSION_RATIO,
    MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES, ZIP_RATIO_CHECK_MIN_BYTES,
};
use crate::error::{ZCraftError, ZCraftResult};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::{Read, Write};

const ZIP_LOCAL_HEADER_SIG: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
const ZIP_CENTRAL_DIR_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const ZIP_EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const ZIP_METHOD_STORED: u16 = 0;
const ZIP_METHOD_DEFLATE: u16 = 8;

/// Read-only OOXML archive abstraction shared by owned `OoxmlArchive` (for surgical edits)
/// and zero-copy borrowed `OoxmlArchiveView<'a>` (for inspect, validate, range reads & ingestion).
pub trait OoxmlRead {
    fn entry_names(&self) -> &[String];
    fn contains(&self, name: &str) -> bool;
    fn read_entry(&self, name: &str) -> ZCraftResult<Vec<u8>>;
    fn read_entry_utf8(&self, name: &str) -> ZCraftResult<String> {
        let bytes = self.read_entry(name)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

#[derive(Debug, Clone, Copy)]
struct ArchiveEntryRef {
    compression_method: u16,
    uncompressed_size: u32,
    data_start: usize,
    data_end: usize,
}

/// Zero-copy, zip-bomb-safe read-only view over a ZIP/OOXML byte slice (`&'a [u8]`).
/// Indexes the central directory without cloning compressed member payloads into heap `Vec<u8>`s.
#[derive(Debug, Clone)]
pub struct OoxmlArchiveView<'a> {
    bytes: &'a [u8],
    entries: BTreeMap<String, ArchiveEntryRef>,
    order: Vec<String>,
    max_entry_bytes: usize,
    max_total_bytes: u64,
    decompressed_so_far: Cell<u64>,
}

impl<'a> OoxmlArchiveView<'a> {
    pub fn from_bytes(bytes: &'a [u8]) -> ZCraftResult<Self> {
        Self::from_bytes_with_limits(bytes, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES)
    }

    /// Opens a read-only view suitable for streaming large XML members (e.g. 100k+ row Excel sheets)
    /// in bounded 64 KiB DEFLATE chunks without loading full entries into memory.
    pub fn from_bytes_streaming(bytes: &'a [u8], max_stream_bytes: u64) -> ZCraftResult<Self> {
        let entry_cap = usize::try_from(max_stream_bytes).unwrap_or(MAX_ZIP_ENTRY_BYTES);
        Self::from_bytes_with_limits(bytes, entry_cap, max_stream_bytes.saturating_mul(2))
    }

    fn from_bytes_with_limits(
        bytes: &'a [u8],
        max_entry_bytes: usize,
        max_total_bytes: u64,
    ) -> ZCraftResult<Self> {
        let eocd_pos = find_eocd(bytes).ok_or_else(|| {
            ZCraftError::format(
                "invalid ZIP/OOXML container: missing End-of-Central-Directory record",
                "Verify the file is a valid `.docx`, `.xlsx`, `.pptx`, or `.zip` archive.",
            )
        })?;
        if eocd_pos + 22 > bytes.len() {
            return Err(ZCraftError::format(
                "truncated ZIP EOCD record",
                "The archive appears truncated or corrupted.",
            ));
        }

        let total_entries = read_u16_le(bytes, eocd_pos + 10) as usize;
        if total_entries > MAX_ZIP_ENTRIES {
            return Err(ZCraftError::security(
                format!("archive entry count ({total_entries}) exceeds cap ({MAX_ZIP_ENTRIES})"),
                "Refusing potential zip-bomb archive with excessive entries.",
            ));
        }
        let cd_size = read_u32_le(bytes, eocd_pos + 12) as usize;
        let cd_offset = read_u32_le(bytes, eocd_pos + 16) as usize;
        if cd_offset.saturating_add(cd_size) > bytes.len() {
            return Err(ZCraftError::format(
                "ZIP central directory extends beyond file bounds",
                "Verify the file was not truncated.",
            ));
        }

        let mut entries = BTreeMap::new();
        let mut order = Vec::with_capacity(total_entries);
        let mut cursor = cd_offset;
        let cd_end = cd_offset + cd_size;
        let mut total_uncompressed: u64 = 0;

        for _ in 0..total_entries {
            if cursor + 46 > cd_end || bytes[cursor..cursor + 4] != ZIP_CENTRAL_DIR_SIG {
                return Err(ZCraftError::format(
                    "malformed ZIP central directory header",
                    "The OOXML container structure is corrupted.",
                ));
            }
            let method = read_u16_le(bytes, cursor + 10);
            let comp_size = read_u32_le(bytes, cursor + 20) as usize;
            let uncomp_size = read_u32_le(bytes, cursor + 24);
            let name_len = read_u16_le(bytes, cursor + 28) as usize;
            let extra_len = read_u16_le(bytes, cursor + 30) as usize;
            let comment_len = read_u16_le(bytes, cursor + 32) as usize;
            let local_offset = read_u32_le(bytes, cursor + 42) as usize;

            let name_start = cursor + 46;
            let name_end = name_start + name_len;
            if name_end > cd_end {
                return Err(ZCraftError::format(
                    "ZIP entry filename extends past central directory",
                    "The archive header is invalid.",
                ));
            }
            let name = String::from_utf8_lossy(&bytes[name_start..name_end]).into_owned();
            validate_archive_entry_name(&name)?;

            if (uncomp_size as usize) > max_entry_bytes {
                return Err(ZCraftError::security(
                    format!("archive entry `{name}` ({uncomp_size} B) exceeds cap ({max_entry_bytes} B)"),
                    "Refusing oversized archive member to protect memory.",
                ));
            }
            if comp_size > 0
                && (uncomp_size as u64) > (comp_size as u64).saturating_mul(MAX_ZIP_EXPANSION_RATIO)
                && uncomp_size > 1024 * 1024
            {
                return Err(ZCraftError::security(
                    format!("archive entry `{name}` exceeds max compression ratio ({MAX_ZIP_EXPANSION_RATIO}x)"),
                    "Refusing potential zip-bomb entry.",
                ));
            }
            total_uncompressed = total_uncompressed.saturating_add(u64::from(uncomp_size));
            if total_uncompressed > max_total_bytes {
                return Err(ZCraftError::security(
                    format!(
                        "archive total uncompressed bytes ({total_uncompressed}) exceeds cap ({max_total_bytes})"
                    ),
                    "Refusing potential zip-bomb archive.",
                ));
            }

            if local_offset + 30 > bytes.len()
                || bytes[local_offset..local_offset + 4] != ZIP_LOCAL_HEADER_SIG
            {
                return Err(ZCraftError::format(
                    format!("invalid local file header for `{name}`"),
                    "The archive appears corrupted.",
                ));
            }
            let lh_name_len = read_u16_le(bytes, local_offset + 26) as usize;
            let lh_extra_len = read_u16_le(bytes, local_offset + 28) as usize;
            let data_start = local_offset + 30 + lh_name_len + lh_extra_len;
            let data_end = data_start.saturating_add(comp_size);
            if data_end > bytes.len() {
                return Err(ZCraftError::format(
                    format!("truncated payload for `{name}`"),
                    "The archive appears truncated.",
                ));
            }

            if !entries.contains_key(&name) {
                order.push(name.clone());
            }
            entries.insert(
                name,
                ArchiveEntryRef {
                    compression_method: method,
                    uncompressed_size: uncomp_size,
                    data_start,
                    data_end,
                },
            );

            cursor = name_end
                .saturating_add(extra_len)
                .saturating_add(comment_len);
        }

        Ok(Self {
            bytes,
            entries,
            order,
            max_entry_bytes,
            max_total_bytes,
            decompressed_so_far: Cell::new(0),
        })
    }

    pub fn entry_names(&self) -> &[String] {
        &self.order
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn read_entry(&self, name: &str) -> ZCraftResult<Vec<u8>> {
        let entry = self.entries.get(name).ok_or_else(|| {
            ZCraftError::format(
                format!("archive member `{name}` not found"),
                "Inspect archive entry names before reading.",
            )
        })?;
        let raw = &self.bytes[entry.data_start..entry.data_end];
        let out = decompress_zip_slice(
            name,
            entry.compression_method,
            entry.uncompressed_size,
            raw,
            self.max_entry_bytes,
        )?;
        let next_total = self
            .decompressed_so_far
            .get()
            .saturating_add(out.len() as u64);
        if next_total > self.max_total_bytes {
            return Err(ZCraftError::security(
                format!(
                    "cumulative decompressed bytes ({next_total}) exceeded archive cap ({})",
                    self.max_total_bytes
                ),
                "Refusing potential zip-bomb archive.",
            ));
        }
        self.decompressed_so_far.set(next_total);
        Ok(out)
    }

    pub fn read_entry_utf8(&self, name: &str) -> ZCraftResult<String> {
        let bytes = self.read_entry(name)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Opens an incremental streaming reader (`STORED` or `DEFLATE`) directly over the borrowed
    /// ZIP member slice without decompressing the entire entry into heap memory, enforcing
    /// real-time decompressed byte and expansion-ratio caps against spoofed ZIP headers.
    pub fn open_entry_reader(&self, name: &str) -> ZCraftResult<Box<dyn Read + 'a>> {
        let entry = self.entries.get(name).ok_or_else(|| {
            ZCraftError::format(
                format!("archive member `{name}` not found"),
                "Inspect archive entry names before reading.",
            )
        })?;
        let raw = &self.bytes[entry.data_start..entry.data_end];
        let max_bytes = self.max_entry_bytes as u64;
        let compressed_len = raw.len() as u64;
        match entry.compression_method {
            ZIP_METHOD_STORED => {
                if raw.len() > self.max_entry_bytes {
                    return Err(ZCraftError::security(
                        format!(
                            "stored member `{name}` ({} B) exceeds cap ({} B)",
                            raw.len(),
                            self.max_entry_bytes
                        ),
                        "Refusing oversized archive member.",
                    ));
                }
                Ok(Box::new(BoundedZipReader::new(
                    std::io::Cursor::new(raw),
                    max_bytes,
                    compressed_len,
                )))
            }
            ZIP_METHOD_DEFLATE => Ok(Box::new(BoundedZipReader::new(
                DeflateDecoder::new(raw),
                max_bytes,
                compressed_len,
            ))),
            other => Err(ZCraftError::format(
                format!("unsupported ZIP compression method {other} for `{name}`"),
                "Only STORED (0) and DEFLATE (8) OOXML packages are supported.",
            )),
        }
    }
}

struct BoundedZipReader<R> {
    inner: R,
    max_bytes: u64,
    compressed_len: u64,
    bytes_read: u64,
}

impl<R> BoundedZipReader<R> {
    fn new(inner: R, max_bytes: u64, compressed_len: u64) -> Self {
        Self {
            inner,
            max_bytes,
            compressed_len,
            bytes_read: 0,
        }
    }
}

impl<R: Read> Read for BoundedZipReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes_read = self.bytes_read.saturating_add(n as u64);
        if self.bytes_read > self.max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("decompressed stream exceeded {} B cap", self.max_bytes),
            ));
        }
        if self.compressed_len > 0
            && self.bytes_read > ZIP_RATIO_CHECK_MIN_BYTES
            && self.bytes_read > self.compressed_len.saturating_mul(MAX_ZIP_EXPANSION_RATIO)
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "decompressed stream exceeded {MAX_ZIP_EXPANSION_RATIO}x zip-bomb ratio cap"
                ),
            ));
        }
        Ok(n)
    }
}

impl OoxmlRead for OoxmlArchiveView<'_> {
    fn entry_names(&self) -> &[String] {
        self.entry_names()
    }

    fn contains(&self, name: &str) -> bool {
        self.contains(name)
    }

    fn read_entry(&self, name: &str) -> ZCraftResult<Vec<u8>> {
        self.read_entry(name)
    }
}

impl OoxmlRead for OoxmlArchive {
    fn entry_names(&self) -> &[String] {
        self.entry_names()
    }

    fn contains(&self, name: &str) -> bool {
        self.contains(name)
    }

    fn read_entry(&self, name: &str) -> ZCraftResult<Vec<u8>> {
        self.read_entry(name)
    }
}

fn decompress_zip_slice(
    name: &str,
    compression_method: u16,
    uncompressed_size: u32,
    raw: &[u8],
    max_entry_bytes: usize,
) -> ZCraftResult<Vec<u8>> {
    match compression_method {
        ZIP_METHOD_STORED => {
            if raw.len() > max_entry_bytes {
                return Err(ZCraftError::security(
                    format!(
                        "stored `{name}` ({} B) exceeded max cap ({max_entry_bytes} B)",
                        raw.len()
                    ),
                    "Refusing oversized archive member.",
                ));
            }
            Ok(raw.to_vec())
        }
        ZIP_METHOD_DEFLATE => {
            let mut decoder = DeflateDecoder::new(raw);
            let mut out = Vec::with_capacity((uncompressed_size as usize).min(65_536));
            let cap = (max_entry_bytes.saturating_add(1)) as u64;
            let mut limited = (&mut decoder).take(cap);
            limited.read_to_end(&mut out)?;
            if out.len() > max_entry_bytes {
                return Err(ZCraftError::security(
                    format!("decompressed `{name}` exceeded max cap ({max_entry_bytes} B)"),
                    "Refusing potential zip-bomb stream.",
                ));
            }
            let out_len = out.len() as u64;
            let raw_len = raw.len() as u64;
            if raw_len > 0
                && out_len > ZIP_RATIO_CHECK_MIN_BYTES
                && out_len > raw_len.saturating_mul(MAX_ZIP_EXPANSION_RATIO)
            {
                return Err(ZCraftError::security(
                    format!(
                        "decompressed `{name}` ({out_len} B from {raw_len} B) exceeded {MAX_ZIP_EXPANSION_RATIO}x zip-bomb ratio cap"
                    ),
                    "Refusing potential zip-bomb stream.",
                ));
            }
            Ok(out)
        }
        other => Err(ZCraftError::format(
            format!("unsupported ZIP compression method {other} for `{name}`"),
            "Only Stored (0) and Deflate (8) OOXML entries are supported.",
        )),
    }
}

#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub name: String,
    pub compression_method: u16,
    pub crc32: u32,
    pub uncompressed_size: u32,
    pub raw_compressed: Vec<u8>,
}

/// Lossless, zip-bomb-safe OOXML ZIP container preserving untouched entries verbatim.
#[derive(Debug, Clone, Default)]
pub struct OoxmlArchive {
    entries: BTreeMap<String, ArchiveEntry>,
    order: Vec<String>,
}

impl OoxmlArchive {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_bytes(bytes: &[u8]) -> ZCraftResult<Self> {
        let eocd_pos = find_eocd(bytes).ok_or_else(|| {
            ZCraftError::format(
                "invalid ZIP/OOXML container: missing End-of-Central-Directory record",
                "Verify the file is a valid `.docx`, `.xlsx`, `.pptx`, or `.zip` archive.",
            )
        })?;
        if eocd_pos + 22 > bytes.len() {
            return Err(ZCraftError::format(
                "truncated ZIP EOCD record",
                "The archive appears truncated or corrupted.",
            ));
        }

        let total_entries = read_u16_le(bytes, eocd_pos + 10) as usize;
        if total_entries > MAX_ZIP_ENTRIES {
            return Err(ZCraftError::security(
                format!("archive entry count ({total_entries}) exceeds cap ({MAX_ZIP_ENTRIES})"),
                "Refusing potential zip-bomb archive with excessive entries.",
            ));
        }
        let cd_size = read_u32_le(bytes, eocd_pos + 12) as usize;
        let cd_offset = read_u32_le(bytes, eocd_pos + 16) as usize;
        if cd_offset.saturating_add(cd_size) > bytes.len() {
            return Err(ZCraftError::format(
                "ZIP central directory extends beyond file bounds",
                "Verify the file was not truncated.",
            ));
        }

        let max_entry_bytes = MAX_ZIP_ENTRY_BYTES;
        let max_total_bytes = MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES;
        let mut archive = Self::new();
        let mut cursor = cd_offset;
        let cd_end = cd_offset + cd_size;
        let mut total_uncompressed: u64 = 0;

        for _ in 0..total_entries {
            if cursor + 46 > cd_end || bytes[cursor..cursor + 4] != ZIP_CENTRAL_DIR_SIG {
                return Err(ZCraftError::format(
                    "malformed ZIP central directory header",
                    "The OOXML container structure is corrupted.",
                ));
            }
            let method = read_u16_le(bytes, cursor + 10);
            let crc32 = read_u32_le(bytes, cursor + 16);
            let comp_size = read_u32_le(bytes, cursor + 20) as usize;
            let uncomp_size = read_u32_le(bytes, cursor + 24);
            let name_len = read_u16_le(bytes, cursor + 28) as usize;
            let extra_len = read_u16_le(bytes, cursor + 30) as usize;
            let comment_len = read_u16_le(bytes, cursor + 32) as usize;
            let local_offset = read_u32_le(bytes, cursor + 42) as usize;

            let name_start = cursor + 46;
            let name_end = name_start + name_len;
            if name_end > cd_end {
                return Err(ZCraftError::format(
                    "ZIP entry filename extends past central directory",
                    "The archive header is invalid.",
                ));
            }
            let name = String::from_utf8_lossy(&bytes[name_start..name_end]).into_owned();
            validate_archive_entry_name(&name)?;

            if (uncomp_size as usize) > max_entry_bytes {
                return Err(ZCraftError::security(
                    format!("archive entry `{name}` ({uncomp_size} B) exceeds cap ({max_entry_bytes} B)"),
                    "Refusing oversized archive member to protect memory.",
                ));
            }
            if comp_size > 0
                && (uncomp_size as u64) > (comp_size as u64).saturating_mul(MAX_ZIP_EXPANSION_RATIO)
                && uncomp_size > 1024 * 1024
            {
                return Err(ZCraftError::security(
                    format!("archive entry `{name}` exceeds max compression ratio ({MAX_ZIP_EXPANSION_RATIO}x)"),
                    "Refusing potential zip-bomb entry.",
                ));
            }
            total_uncompressed = total_uncompressed.saturating_add(u64::from(uncomp_size));
            if total_uncompressed > max_total_bytes {
                return Err(ZCraftError::security(
                    format!(
                        "archive total uncompressed bytes ({total_uncompressed}) exceeds cap ({max_total_bytes})"
                    ),
                    "Refusing potential zip-bomb archive.",
                ));
            }

            if local_offset + 30 > bytes.len()
                || bytes[local_offset..local_offset + 4] != ZIP_LOCAL_HEADER_SIG
            {
                return Err(ZCraftError::format(
                    format!("invalid local file header for `{name}`"),
                    "The archive appears corrupted.",
                ));
            }
            let lh_name_len = read_u16_le(bytes, local_offset + 26) as usize;
            let lh_extra_len = read_u16_le(bytes, local_offset + 28) as usize;
            let data_start = local_offset + 30 + lh_name_len + lh_extra_len;
            let data_end = data_start.saturating_add(comp_size);
            if data_end > bytes.len() {
                return Err(ZCraftError::format(
                    format!("truncated payload for `{name}`"),
                    "The archive appears truncated.",
                ));
            }

            let entry = ArchiveEntry {
                name: name.clone(),
                compression_method: method,
                crc32,
                uncompressed_size: uncomp_size,
                raw_compressed: bytes[data_start..data_end].to_vec(),
            };
            if !archive.entries.contains_key(&name) {
                archive.order.push(name.clone());
            }
            archive.entries.insert(name, entry);

            cursor = name_end
                .saturating_add(extra_len)
                .saturating_add(comment_len);
        }

        Ok(archive)
    }

    pub fn entry_names(&self) -> &[String] {
        &self.order
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn read_entry(&self, name: &str) -> ZCraftResult<Vec<u8>> {
        let entry = self.entries.get(name).ok_or_else(|| {
            ZCraftError::format(
                format!("archive member `{name}` not found"),
                "Inspect archive entry names before reading.",
            )
        })?;
        decompress_zip_slice(
            name,
            entry.compression_method,
            entry.uncompressed_size,
            entry.raw_compressed.as_slice(),
            MAX_ZIP_ENTRY_BYTES,
        )
    }

    pub fn read_entry_utf8(&self, name: &str) -> ZCraftResult<String> {
        let bytes = self.read_entry(name)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Inserts or replaces an entry (compressing with Deflate), leaving all other entries untouched.
    pub fn write_entry(&mut self, name: impl Into<String>, plain_bytes: &[u8]) -> ZCraftResult<()> {
        let name = name.into();
        validate_archive_entry_name(&name)?;
        if plain_bytes.len() > MAX_ZIP_ENTRY_BYTES {
            return Err(ZCraftError::security(
                format!("entry `{name}` exceeds max write size ({MAX_ZIP_ENTRY_BYTES} B)"),
                "Reduce embedded asset size before writing.",
            ));
        }
        let mut crc = Crc::new();
        crc.update(plain_bytes);
        let crc32 = crc.sum();

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(plain_bytes)?;
        let compressed = encoder.finish()?;

        let (method, payload) = match compressed.len() < plain_bytes.len() {
            true => (ZIP_METHOD_DEFLATE, compressed),
            false => (ZIP_METHOD_STORED, plain_bytes.to_vec()),
        };

        let entry = ArchiveEntry {
            name: name.clone(),
            compression_method: method,
            crc32,
            uncompressed_size: u32::try_from(plain_bytes.len()).unwrap_or(u32::MAX),
            raw_compressed: payload,
        };
        if !self.entries.contains_key(&name) {
            self.order.push(name.clone());
        }
        self.entries.insert(name, entry);
        Ok(())
    }

    /// Serializes the archive back to standard ZIP bytes, copying untouched entries verbatim.
    pub fn to_bytes(&self) -> ZCraftResult<Vec<u8>> {
        let est_cd: usize = self
            .entries
            .values()
            .map(|e| 46 + e.name.len())
            .sum();
        let est_total: usize = self
            .entries
            .values()
            .map(|e| 30 + e.name.len() + e.raw_compressed.len())
            .sum::<usize>()
            + est_cd
            + 22;
        let mut out = Vec::with_capacity(est_total);
        let mut central_dir = Vec::with_capacity(est_cd);
        let mut count: u16 = 0;

        for name in &self.order {
            let Some(entry) = self.entries.get(name) else {
                continue;
            };
            let local_offset = u32::try_from(out.len()).map_err(|_| {
                ZCraftError::security("archive exceeds 4 GiB ZIP32 bound", "Split into smaller documents.")
            })?;
            let name_bytes = entry.name.as_bytes();
            let name_len = u16::try_from(name_bytes.len()).map_err(|_| {
                ZCraftError::format("archive entry name too long", "Use shorter relative paths.")
            })?;
            let comp_size = u32::try_from(entry.raw_compressed.len()).unwrap_or(u32::MAX);

            // Local file header (30 bytes + name + data)
            out.extend_from_slice(&ZIP_LOCAL_HEADER_SIG);
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&entry.compression_method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&entry.crc32.to_le_bytes());
            out.extend_from_slice(&comp_size.to_le_bytes());
            out.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(&entry.raw_compressed);

            // Central directory header (46 bytes + name)
            central_dir.extend_from_slice(&ZIP_CENTRAL_DIR_SIG);
            central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central_dir.extend_from_slice(&0u16.to_le_bytes()); // flags
            central_dir.extend_from_slice(&entry.compression_method.to_le_bytes());
            central_dir.extend_from_slice(&0u16.to_le_bytes());
            central_dir.extend_from_slice(&0u16.to_le_bytes());
            central_dir.extend_from_slice(&entry.crc32.to_le_bytes());
            central_dir.extend_from_slice(&comp_size.to_le_bytes());
            central_dir.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
            central_dir.extend_from_slice(&name_len.to_le_bytes());
            central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
            central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
            central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk start
            central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central_dir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central_dir.extend_from_slice(&local_offset.to_le_bytes());
            central_dir.extend_from_slice(name_bytes);

            count = count.saturating_add(1);
        }

        let cd_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let cd_size = u32::try_from(central_dir.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&central_dir);

        // End of Central Directory (22 bytes)
        out.extend_from_slice(&ZIP_EOCD_SIG);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());

        Ok(out)
    }
}

fn validate_archive_entry_name(name: &str) -> ZCraftResult<()> {
    let has_drive_prefix = name.as_bytes().len() >= 2
        && name.as_bytes()[0].is_ascii_alphabetic()
        && name.as_bytes()[1] == b':';
    if name.is_empty()
        || name.contains('\0')
        || name.starts_with('/')
        || name.starts_with('\\')
        || has_drive_prefix
        || name.split(['/', '\\']).any(|seg| seg == "..")
    {
        return Err(ZCraftError::security(
            format!("unsafe ZIP member path `{name}`"),
            "Archive members cannot be empty or contain absolute paths, drive letters, null bytes, or `..` traversal.",
        ));
    }
    Ok(())
}

fn find_eocd(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let min_pos = bytes.len().saturating_sub(65_535 + 22);
    let mut pos = bytes.len() - 22;
    loop {
        if bytes[pos..pos + 4] == ZIP_EOCD_SIG {
            let comment_len = read_u16_le(bytes, pos + 20) as usize;
            if pos + 22 + comment_len == bytes.len() {
                return Some(pos);
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    None
}

fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

// ── Zero-Regex XML Entity Escaping & Decoding ────────────────────────────────

pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub fn decode_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(semi_rel) = bytes[i + 1..].iter().position(|&b| b == b';')
            && semi_rel <= 12
        {
            let entity = &input[i + 1..i + 1 + semi_rel];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                i += semi_rel + 2;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Zero-regex XML event emitted by `scan_xml_events` (immune to XXE & DTD entity expansion).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlEvent<'a> {
    StartTag { name: &'a str, attrs_raw: &'a str },
    EmptyTag { name: &'a str, attrs_raw: &'a str },
    EndTag { name: &'a str },
    Text(&'a str),
}

pub fn scan_xml_events(xml: &str) -> Vec<XmlEvent<'_>> {
    let mut events = Vec::new();
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        if bytes[pos] == b'<' {
            // Skip comments `<!-- ... -->` and processing instructions `<? ... ?>`
            if xml[pos..].starts_with("<!--") {
                if let Some(end) = xml[pos + 4..].find("-->") {
                    pos = pos + 4 + end + 3;
                    continue;
                }
                break;
            }
            if xml[pos..].starts_with("<?") {
                if let Some(end) = xml[pos + 2..].find("?>") {
                    pos = pos + 2 + end + 2;
                    continue;
                }
                break;
            }
            if xml[pos..].starts_with("<![CDATA[") {
                if let Some(end) = xml[pos + 9..].find("]]>") {
                    events.push(XmlEvent::Text(&xml[pos + 9..pos + 9 + end]));
                    pos = pos + 9 + end + 3;
                    continue;
                }
                break;
            }
            // Find matching `>` outside quotes
            let Some(close_rel) = find_tag_close(&bytes[pos + 1..]) else {
                break;
            };
            let inside = xml[pos + 1..pos + 1 + close_rel].trim();
            pos = pos + 1 + close_rel + 1;
            if inside.is_empty() || inside.starts_with('!') {
                continue;
            }
            if let Some(end_name) = inside.strip_prefix('/') {
                events.push(XmlEvent::EndTag {
                    name: end_name.trim(),
                });
            } else {
                let (is_empty, body) = match inside.strip_suffix('/') {
                    Some(b) => (true, b.trim()),
                    None => (false, inside),
                };
                let (name, attrs_raw) = match body.find(|c: char| c.is_ascii_whitespace()) {
                    Some(sp) => (&body[..sp], body[sp..].trim()),
                    None => (body, ""),
                };
                events.push(match is_empty {
                    true => XmlEvent::EmptyTag { name, attrs_raw },
                    false => XmlEvent::StartTag { name, attrs_raw },
                });
            }
        } else {
            let next_lt = bytes[pos..]
                .iter()
                .position(|&b| b == b'<')
                .map_or(bytes.len(), |r| pos + r);
            let slice = &xml[pos..next_lt];
            if !slice.is_empty() {
                events.push(XmlEvent::Text(slice));
            }
            pos = next_lt;
        }
    }
    events
}

fn find_tag_close(bytes: &[u8]) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, &b) in bytes.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}
