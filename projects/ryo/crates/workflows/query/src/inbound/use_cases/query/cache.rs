//! Packed content-addressed per-file warm cache with locked read-modify-publish concurrency.

use super::cache_lock::{CacheLockGuard, remove_file_quiet};
use super::errors::CacheError;
use super::types::{BatchCache, CacheIdentityDomain, ProgramFingerprint};
use ryo_language::{ByteSpan, Flag, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, ErrorKind, Read as _, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Magic header and version tag for packed v3 `.ryocache` files (preserving hits + diagnostics).
const CACHE_MAGIC: &[u8; 8] = b"RYOC0003";
/// Outcome tag encoding a syntax-rejected file with optional lexical hits and syntax diagnostics.
const TAG_REJECTED: u8 = 0;
/// Outcome tag encoding an accepted file with zero or more hits and optional diagnostics.
const TAG_ACCEPTED: u8 = 1;
/// Byte width of one serialized `DirectHit`.
const HIT_BYTES: usize = 22;
/// Byte width of one serialized diagnostic `ByteSpan`.
const DIAG_BYTES: usize = 8;
/// Byte width of the trailing SHA-256 payload integrity checksum.
const CHECKSUM_BYTES: usize = 32;
/// Default maximum cache file size (1 GiB).
const DEFAULT_MAX_FILE_BYTES: usize = 1024 * 1024 * 1024;
/// Default maximum retained entries per packed cache file.
const DEFAULT_MAX_ENTRIES: usize = 262_144;
/// Default maximum decoded hits permitted per single source file.
const DEFAULT_MAX_HITS_PER_FILE: usize = 4_194_304;
/// Default maximum UTF-8 path length in bytes.
const DEFAULT_MAX_PATH_BYTES: usize = 65_536;
/// Streaming buffered writer capacity (64 KiB) used when flushing packed cache files.
const STREAM_BUFFER_BYTES: usize = 64 * 1024;

/// Process-wide monotonic sequence counter preventing concurrent temp-file collisions.
static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Hard resource and retention limits enforced during cache decoding, merging, and encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CacheLimits {
    /// Maximum serialized cache file size in bytes.
    pub(super) file_bytes: usize,
    /// Maximum retained entries stored in one cache table.
    pub(super) entries: usize,
    /// Maximum hits or diagnostics permitted for a single cached file.
    pub(super) hits_per_file: usize,
    /// Maximum UTF-8 path length in bytes.
    pub(super) path_bytes: usize,
}

impl CacheLimits {
    /// Production default bounds (1 GiB file cap, 262,144 entries, 4,194,304 hits/file, 65,536-byte paths).
    pub(super) const DEFAULT: Self = Self {
        file_bytes: DEFAULT_MAX_FILE_BYTES,
        entries: DEFAULT_MAX_ENTRIES,
        hits_per_file: DEFAULT_MAX_HITS_PER_FILE,
        path_bytes: DEFAULT_MAX_PATH_BYTES,
    };
}

/// Content-addressed lookup key for one repository file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct CacheKey {
    /// Repository-relative UTF-8 path.
    pub(super) path: Arc<str>,
    /// Exact byte length of the source buffer.
    pub(super) source_len: u64,
    /// Exact SHA-256 digest of the source bytes.
    pub(super) source_sha256: [u8; 32],
}

/// Cached Stage-1 outcome for one source file preserving both hits and syntax diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CachedOutcome {
    /// File was rejected by the language parser, retaining any lexical hits and syntax diagnostics.
    Rejected {
        /// Deduplicated lexical hits emitted independently of syntax rejection.
        hits: Arc<[DirectHit]>,
        /// Parser syntax diagnostic spans collected during rejection.
        diagnostics: Arc<[ByteSpan]>,
    },
    /// File was accepted and emitted these deduplicated hits and diagnostics.
    Accepted {
        /// Deduplicated structural findings emitted for this file.
        hits: Arc<[DirectHit]>,
        /// Any non-fatal diagnostics collected during parsing.
        diagnostics: Arc<[ByteSpan]>,
    },
}

/// Result of probing the warm cache for one file key.
pub(super) enum CacheLookup<'a> {
    /// Exact key hit with cached Stage-1 outcome.
    Hit(&'a CachedOutcome),
    /// No cached entry matched this `(path, len, sha256)`.
    Miss,
}

/// Persistence target for a [`CacheTable`].
enum CacheFileTarget {
    /// Cache persistence disabled.
    Disabled,
    /// Backing directory and packed `.ryocache` file path.
    File {
        /// Parent directory created on flush if absent.
        dir: PathBuf,
        /// Final atomic cache file path.
        file: PathBuf,
    },
}

/// In-memory snapshot of one `ProgramFingerprint`'s packed warm cache plus local miss deltas.
pub(super) struct CacheTable {
    /// Ordered per-file cached outcomes loaded for this run.
    entries: BTreeMap<CacheKey, CachedOutcome>,
    /// Local miss updates computed during this run, merged under lock at flush time.
    pending: BTreeMap<CacheKey, CachedOutcome>,
    /// Backing packed cache file path when persistence is active.
    path: CacheFileTarget,
    /// Validated hit-identity domain `(rule_count, kind_count)`.
    domain: CacheIdentityDomain,
    /// Enforced resource and retention limits.
    limits: CacheLimits,
}

/// Compute the deterministic content key for one source file.
pub(super) fn file_key(path: &str, source: &[u8]) -> Result<CacheKey, CacheError> {
    let Ok(source_len) = u64::try_from(source.len()) else {
        return Err(CacheError::EncodingOverflow);
    };
    Ok(CacheKey {
        path: Arc::from(path),
        source_len,
        source_sha256: Sha256::digest(source).into(),
    })
}

/// Format a 32-byte digest as 64 lowercase hexadecimal ASCII characters.
pub(super) fn hex_digest(bytes: &[u8; 32]) -> String {
    let nibble = |val: u8| {
        let low = val & 0x0f_u8;
        if low < 10_u8 {
            char::from(b'0'.wrapping_add(low))
        } else {
            char::from(b'a'.wrapping_add(low.wrapping_sub(10_u8)))
        }
    };
    let mut out = String::with_capacity(64_usize);
    for &byte in bytes {
        out.push(nibble(byte >> 4_u8));
        out.push(nibble(byte));
    }
    out
}

/// Validate that `[start, end]` lies within `0..=source_len`.
fn validate_span(start: Offset, end: Offset, source_len: u64) -> Result<(), CacheError> {
    if u64::from(start.0) > u64::from(end.0) || u64::from(end.0) > source_len {
        return Err(CacheError::Corrupt);
    }
    Ok(())
}

/// Validate one `DirectHit` against the sealed program identity domain and source length.
fn validate_hit(
    hit: &DirectHit,
    domain: CacheIdentityDomain,
    source_len: u64,
) -> Result<(), CacheError> {
    if hit.rule.0 >= domain.rule_count {
        return Err(CacheError::Corrupt);
    }
    if domain.kind_count > 0_usize && usize::from(u16::from(hit.id.kind)) >= domain.kind_count {
        return Err(CacheError::Corrupt);
    }
    validate_span(hit.start, hit.end, source_len)?;
    validate_span(hit.id.start, hit.id.end, source_len)
}

/// Validate every hit and diagnostic inside one [`CachedOutcome`].
fn validate_outcome(
    outcome: &CachedOutcome,
    domain: CacheIdentityDomain,
    source_len: u64,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    let (hits, diagnostics) = match outcome {
        CachedOutcome::Accepted { hits, diagnostics }
        | CachedOutcome::Rejected { hits, diagnostics } => (hits, diagnostics),
    };
    if hits.len() > limits.hits_per_file || diagnostics.len() > limits.hits_per_file {
        return Err(CacheError::LimitExceeded);
    }
    for hit in hits.iter() {
        validate_hit(hit, domain, source_len)?;
    }
    for &diag in diagnostics.iter() {
        validate_span(diag.start, diag.end, source_len)?;
    }
    Ok(())
}

/// Cursor decoding packed little-endian binary cache bytes without panicking.
struct ByteReader<'a> {
    /// Remaining unread bytes.
    bytes: &'a [u8],
}

impl<'a> ByteReader<'a> {
    /// Construct a reader over `bytes`.
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Read exactly `len` bytes or return `Err(CacheError::Corrupt)` if truncated.
    fn take(&mut self, len: usize) -> Result<&'a [u8], CacheError> {
        let Some((head, tail)) = self.bytes.split_at_checked(len) else {
            return Err(CacheError::Corrupt);
        };
        self.bytes = tail;
        Ok(head)
    }

    /// Read a fixed-size byte array of length `N`.
    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], CacheError> {
        let raw = self.take(N)?;
        let mut arr = [0_u8; N];
        arr.copy_from_slice(raw);
        Ok(arr)
    }

    /// Read one byte.
    fn take_u8(&mut self) -> Result<u8, CacheError> {
        let [val] = self.take_array::<1>()?;
        Ok(val)
    }

    /// Read one little-endian `u16`.
    fn take_u16(&mut self) -> Result<u16, CacheError> {
        Ok(u16::from_le_bytes(self.take_array::<2>()?))
    }

    /// Read one little-endian `u32`.
    fn take_u32(&mut self) -> Result<u32, CacheError> {
        Ok(u32::from_le_bytes(self.take_array::<4>()?))
    }

    /// Read one little-endian `u64`.
    fn take_u64(&mut self) -> Result<u64, CacheError> {
        Ok(u64::from_le_bytes(self.take_array::<8>()?))
    }
}

/// Decode a validated slice of `DirectHit` values from `reader`.
fn decode_hits(
    reader: &mut ByteReader<'_>,
    domain: CacheIdentityDomain,
    source_len: u64,
    limits: CacheLimits,
) -> Result<Arc<[DirectHit]>, CacheError> {
    let Ok(hit_count) = usize::try_from(reader.take_u32()?) else {
        return Err(CacheError::LimitExceeded);
    };
    if hit_count > limits.hits_per_file {
        return Err(CacheError::LimitExceeded);
    }
    let mut hits = Vec::with_capacity(hit_count.min(4096_usize));
    for _ in 0_usize..hit_count {
        let Ok(rule) = usize::try_from(reader.take_u32()?) else {
            return Err(CacheError::Corrupt);
        };
        let hit = DirectHit {
            rule: RuleOrdinal(rule),
            id: NodeIdentity {
                start: Offset::from(reader.take_u32()?),
                end: Offset::from(reader.take_u32()?),
                kind: KindBits::from(reader.take_u16()?),
            },
            start: Offset::from(reader.take_u32()?),
            end: Offset::from(reader.take_u32()?),
        };
        validate_hit(&hit, domain, source_len)?;
        hits.push(hit);
    }
    Ok(Arc::from(hits))
}

/// Decode a validated slice of diagnostic `ByteSpan` values from `reader`.
fn decode_diagnostics(
    reader: &mut ByteReader<'_>,
    source_len: u64,
    limits: CacheLimits,
) -> Result<Arc<[ByteSpan]>, CacheError> {
    let Ok(diag_count) = usize::try_from(reader.take_u32()?) else {
        return Err(CacheError::LimitExceeded);
    };
    if diag_count > limits.hits_per_file {
        return Err(CacheError::LimitExceeded);
    }
    let mut diagnostics = Vec::with_capacity(diag_count.min(1024_usize));
    for _ in 0_usize..diag_count {
        let span = ByteSpan {
            start: Offset::from(reader.take_u32()?),
            end: Offset::from(reader.take_u32()?),
        };
        validate_span(span.start, span.end, source_len)?;
        diagnostics.push(span);
    }
    Ok(Arc::from(diagnostics))
}

/// Decode one cached file entry from `reader` and validate it against `(domain, limits)`.
fn decode_entry(
    reader: &mut ByteReader<'_>,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<(CacheKey, CachedOutcome), CacheError> {
    let Ok(path_len) = usize::try_from(reader.take_u32()?) else {
        return Err(CacheError::LimitExceeded);
    };
    if path_len > limits.path_bytes {
        return Err(CacheError::LimitExceeded);
    }
    let path_bytes = reader.take(path_len)?;
    let Ok(path_str) = std::str::from_utf8(path_bytes) else {
        return Err(CacheError::Corrupt);
    };
    let source_len = reader.take_u64()?;
    let source_sha256 = reader.take_array::<32>()?;
    let tag = reader.take_u8()?;
    let hits = decode_hits(reader, domain, source_len, limits)?;
    let diagnostics = decode_diagnostics(reader, source_len, limits)?;
    let outcome = match tag {
        TAG_REJECTED => CachedOutcome::Rejected { hits, diagnostics },
        TAG_ACCEPTED => CachedOutcome::Accepted { hits, diagnostics },
        _ => return Err(CacheError::Corrupt),
    };
    Ok((
        CacheKey {
            path: Arc::from(path_str),
            source_len,
            source_sha256,
        },
        outcome,
    ))
}

/// Decode and strictly validate a packed v3 `.ryocache` payload matching `expected_fp`.
pub(super) fn decode_table(
    raw: &[u8],
    expected_fp: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<BTreeMap<CacheKey, CachedOutcome>, CacheError> {
    if raw.len() > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    let Some(body_len) = raw.len().checked_sub(CHECKSUM_BYTES) else {
        return Err(CacheError::Corrupt);
    };
    let Some((body, stored_checksum)) = raw.split_at_checked(body_len) else {
        return Err(CacheError::Corrupt);
    };
    let computed_checksum: [u8; 32] = Sha256::digest(body).into();
    if stored_checksum != computed_checksum {
        return Err(CacheError::Corrupt);
    }

    let mut reader = ByteReader::new(body);
    if reader.take(CACHE_MAGIC.len())? != CACHE_MAGIC {
        return Err(CacheError::Corrupt);
    }
    if &reader.take_array::<32>()? != expected_fp.as_bytes() {
        return Err(CacheError::Corrupt);
    }
    let Ok(count) = usize::try_from(reader.take_u64()?) else {
        return Err(CacheError::LimitExceeded);
    };
    if count > limits.entries {
        return Err(CacheError::LimitExceeded);
    }

    let mut entries = BTreeMap::new();
    for _ in 0_usize..count {
        let (key, outcome) = decode_entry(&mut reader, domain, limits)?;
        if entries.insert(key, outcome).is_some() {
            return Err(CacheError::DuplicateKey);
        }
    }
    if !reader.bytes.is_empty() {
        return Err(CacheError::Corrupt);
    }
    Ok(entries)
}

/// Validate exact serialized byte size and entry/path/hit bounds of `entries` before writing.
fn validate_encoded_bounds(
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    if entries.len() > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = CACHE_MAGIC.len() + 32_usize + 8_usize + CHECKSUM_BYTES;
    for (key, outcome) in entries {
        if key.path.len() > limits.path_bytes {
            return Err(CacheError::LimitExceeded);
        }
        let (hits, diagnostics) = match outcome {
            CachedOutcome::Accepted { hits, diagnostics }
            | CachedOutcome::Rejected { hits, diagnostics } => (hits, diagnostics),
        };
        if hits.len() > limits.hits_per_file || diagnostics.len() > limits.hits_per_file {
            return Err(CacheError::LimitExceeded);
        }
        let entry_bytes = key
            .path
            .len()
            .checked_add(53_usize)
            .and_then(|val| val.checked_add(hits.len().checked_mul(HIT_BYTES)?))
            .and_then(|val| val.checked_add(diagnostics.len().checked_mul(DIAG_BYTES)?))
            .ok_or(CacheError::EncodingOverflow)?;
        exact_bytes = exact_bytes
            .checked_add(entry_bytes)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    Ok(())
}

/// Streaming writer folding all body bytes into a running `Sha256` while enforcing a byte cap.
struct HashingWriter<W> {
    /// Underlying output sink (typically `BufWriter<File>`).
    inner: W,
    /// Running SHA-256 digest covering all payload body bytes written so far.
    hasher: Sha256,
    /// Total body bytes written so far.
    written: usize,
    /// Maximum body bytes permitted before the trailing 32-byte checksum.
    max_body_bytes: usize,
}

impl<W> HashingWriter<W>
where
    W: Write,
{
    /// Construct a streaming hashing writer enforcing `max_body_bytes`.
    fn new(inner: W, max_body_bytes: usize) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            written: 0_usize,
            max_body_bytes,
        }
    }

    /// Write `bytes` to `inner` while folding them into the running SHA-256 digest.
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), CacheError> {
        let Some(next) = self.written.checked_add(bytes.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        if next > self.max_body_bytes {
            return Err(CacheError::LimitExceeded);
        }
        self.written = next;
        self.hasher.update(bytes);
        if self.inner.write_all(bytes).is_err() {
            return Err(CacheError::WriteIo);
        }
        Ok(())
    }

    /// Stream little-endian encoded `DirectHit` records into this writer.
    fn write_hits(&mut self, hits: &[DirectHit]) -> Result<(), CacheError> {
        let Ok(hit_count) = u32::try_from(hits.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(&hit_count.to_le_bytes())?;
        for hit in hits {
            let Ok(rule) = u32::try_from(hit.rule.0) else {
                return Err(CacheError::EncodingOverflow);
            };
            self.write_all(&rule.to_le_bytes())?;
            self.write_all(&u32::from(hit.id.start).to_le_bytes())?;
            self.write_all(&u32::from(hit.id.end).to_le_bytes())?;
            self.write_all(&u16::from(hit.id.kind).to_le_bytes())?;
            self.write_all(&u32::from(hit.start).to_le_bytes())?;
            self.write_all(&u32::from(hit.end).to_le_bytes())?;
        }
        Ok(())
    }

    /// Stream little-endian encoded diagnostic `ByteSpan` records into this writer.
    fn write_diagnostics(&mut self, diagnostics: &[ByteSpan]) -> Result<(), CacheError> {
        let Ok(diag_count) = u32::try_from(diagnostics.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(&diag_count.to_le_bytes())?;
        for diag in diagnostics {
            self.write_all(&u32::from(diag.start).to_le_bytes())?;
            self.write_all(&u32::from(diag.end).to_le_bytes())?;
        }
        Ok(())
    }

    /// Finalize the body digest, append the trailing 32-byte checksum, and flush `inner`.
    fn finish(mut self) -> Result<(), CacheError> {
        let checksum: [u8; 32] = self.hasher.finalize().into();
        if self.inner.write_all(&checksum).is_err() || self.inner.flush().is_err() {
            return Err(CacheError::WriteIo);
        }
        Ok(())
    }
}

/// Stream `entries` in packed v3 `.ryocache` format into `sink` without full-payload buffering.
fn encode_table_to_writer<W>(
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
    sink: W,
) -> Result<(), CacheError>
where
    W: Write,
{
    validate_encoded_bounds(entries, limits)?;
    let mut out = HashingWriter::new(sink, limits.file_bytes.saturating_sub(CHECKSUM_BYTES));
    out.write_all(CACHE_MAGIC)?;
    out.write_all(fingerprint.as_bytes())?;
    let Ok(count) = u64::try_from(entries.len()) else {
        return Err(CacheError::EncodingOverflow);
    };
    out.write_all(&count.to_le_bytes())?;
    for (key, outcome) in entries {
        let Ok(path_len) = u32::try_from(key.path.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        out.write_all(&path_len.to_le_bytes())?;
        out.write_all(key.path.as_bytes())?;
        out.write_all(&key.source_len.to_le_bytes())?;
        out.write_all(&key.source_sha256)?;
        let (tag, hits, diagnostics) = match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => (TAG_REJECTED, hits, diagnostics),
            CachedOutcome::Accepted { hits, diagnostics } => (TAG_ACCEPTED, hits, diagnostics),
        };
        out.write_all(&[tag])?;
        out.write_hits(hits)?;
        out.write_diagnostics(diagnostics)?;
    }
    out.finish()
}

/// Encode `entries` into an in-memory packed v3 `.ryocache` buffer for unit tests.
#[cfg(test)]
pub(super) fn encode_table(
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
) -> Result<Vec<u8>, CacheError> {
    let mut out = Vec::new();
    encode_table_to_writer(entries, fingerprint, limits, &mut out)?;
    Ok(out)
}

/// Read and decode an existing packed cache file, returning an empty map on clean cold miss.
fn load_entries_from_file(
    file: &Path,
    fingerprint: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<BTreeMap<CacheKey, CachedOutcome>, CacheError> {
    let handle = match File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(_) => return Err(CacheError::ReadIo),
    };
    let Ok(limit_u64) = u64::try_from(limits.file_bytes) else {
        return Err(CacheError::LimitExceeded);
    };
    let Some(take_limit) = limit_u64.checked_add(1_u64) else {
        return Err(CacheError::LimitExceeded);
    };
    let mut raw = Vec::new();
    if handle.take(take_limit).read_to_end(&mut raw).is_err() {
        return Err(CacheError::ReadIo);
    }
    if raw.len() > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    decode_table(&raw, fingerprint, domain, limits)
}

/// Stream `entries` atomically into `dir`/`file` via a unique temp file, `BufWriter`, and rename.
fn write_table_atomic(
    dir: &Path,
    file: &Path,
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    validate_encoded_bounds(entries, limits)?;
    if fs::create_dir_all(dir).is_err() {
        return Err(CacheError::WriteIo);
    }
    let pid = std::process::id();
    let seq = TMP_FILE_SEQ.fetch_add(1_u64, Ordering::Relaxed);
    let file_name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("cache");
    let mut tmp_name = String::with_capacity(file_name.len().saturating_add(48_usize));
    if write!(&mut tmp_name, ".{file_name}.{pid}.{seq}.tmp").is_err() {
        return Err(CacheError::WriteIo);
    }
    let tmp = dir.join(tmp_name);
    let Ok(handle) = OpenOptions::new().write(true).create_new(true).open(&tmp) else {
        return Err(CacheError::WriteIo);
    };
    let buffered: BufWriter<File> = BufWriter::with_capacity(STREAM_BUFFER_BYTES, handle);
    if let Err(err) = encode_table_to_writer(entries, fingerprint, limits, buffered) {
        remove_file_quiet(&tmp);
        return Err(err);
    }
    if fs::rename(&tmp, file).is_err() {
        remove_file_quiet(&tmp);
        return Err(CacheError::WriteIo);
    }
    Ok(())
}

/// Merge already-validated `pending` entries into `entries`, pruning superseded paths and limits.
fn merge_pending(
    entries: &mut BTreeMap<CacheKey, CachedOutcome>,
    mut pending: BTreeMap<CacheKey, CachedOutcome>,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    if pending.is_empty() {
        return Ok(());
    }
    let mut updated_paths: BTreeSet<&str> = BTreeSet::new();
    updated_paths.extend(pending.keys().map(|key| key.path.as_ref()));
    entries.retain(|existing_key, _| !updated_paths.contains(existing_key.path.as_ref()));
    drop(updated_paths);
    while entries.len().saturating_add(pending.len()) > limits.entries
        && entries.pop_first().is_some()
    {}
    entries.append(&mut pending);
    if entries.len() > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    Ok(())
}

impl CacheTable {
    /// Load any existing packed cache file for `fingerprint`, surfacing I/O or corruption errors.
    pub(super) fn load(
        config: &BatchCache,
        fingerprint: ProgramFingerprint,
        domain: CacheIdentityDomain,
    ) -> Result<Self, CacheError> {
        Self::load_with_limits(config, fingerprint, domain, CacheLimits::DEFAULT)
    }

    /// Load a packed cache file enforcing custom `limits`.
    pub(super) fn load_with_limits(
        config: &BatchCache,
        fingerprint: ProgramFingerprint,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<Self, CacheError> {
        let (entries, path) = match config {
            BatchCache::Off => (BTreeMap::new(), CacheFileTarget::Disabled),
            BatchCache::Directory(dir) => {
                let mut file_name = hex_digest(fingerprint.as_bytes());
                file_name.push_str(".ryocache");
                let file = dir.join(file_name);
                let loaded = load_entries_from_file(&file, fingerprint, domain, limits)?;
                (
                    loaded,
                    CacheFileTarget::File {
                        dir: dir.clone(),
                        file,
                    },
                )
            }
        };
        Ok(Self {
            entries,
            pending: BTreeMap::new(),
            path,
            domain,
            limits,
        })
    }

    /// Whether warm-cache lookup and persistence are enabled.
    #[inline]
    pub(super) const fn is_active(&self) -> Flag {
        match self.path {
            CacheFileTarget::Disabled => Flag::Lowered,
            CacheFileTarget::File { .. } => Flag::Raised,
        }
    }

    /// Look up `key` in the read-only in-memory snapshot and pending updates.
    #[inline]
    pub(super) fn get(&self, key: &CacheKey) -> CacheLookup<'_> {
        match self.pending.get(key).or_else(|| self.entries.get(key)) {
            Some(outcome) => CacheLookup::Hit(outcome),
            None => CacheLookup::Miss,
        }
    }

    /// Merge newly computed miss entries into pending deltas without duplicating payloads.
    pub(super) fn insert_batch(
        &mut self,
        updates: Vec<(CacheKey, CachedOutcome)>,
    ) -> Result<(), CacheError> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut updated_paths: BTreeSet<&str> = BTreeSet::new();
        for (key, outcome) in &updates {
            if key.path.len() > self.limits.path_bytes {
                return Err(CacheError::LimitExceeded);
            }
            validate_outcome(outcome, self.domain, key.source_len, self.limits)?;
            updated_paths.extend([key.path.as_ref()]);
        }
        self.entries
            .retain(|existing_key, _| !updated_paths.contains(existing_key.path.as_ref()));
        self.pending
            .retain(|existing_key, _| !updated_paths.contains(existing_key.path.as_ref()));
        drop(updated_paths);
        let mut fresh: BTreeMap<CacheKey, CachedOutcome> = updates.into_iter().collect();
        let mut excess = self
            .entries
            .len()
            .saturating_add(self.pending.len())
            .saturating_add(fresh.len())
            .saturating_sub(self.limits.entries);
        while excess > 0_usize && self.entries.pop_first().is_some() {
            excess = excess.saturating_sub(1_usize);
        }
        while excess > 0_usize && self.pending.pop_first().is_some() {
            excess = excess.saturating_sub(1_usize);
        }
        self.pending.append(&mut fresh);
        if self.entries.len().saturating_add(self.pending.len()) > self.limits.entries {
            return Err(CacheError::LimitExceeded);
        }
        Ok(())
    }

    /// Acquire the exclusive cache lock, reload the latest on-disk table, merge this run's delta
    /// without losing concurrent writers' updates, encode, and atomically publish.
    pub(super) fn flush(&mut self, fingerprint: ProgramFingerprint) -> Result<(), CacheError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        if let CacheFileTarget::File { dir, file } = &self.path {
            let lock = CacheLockGuard::acquire(dir, file)?;
            let mut latest = load_entries_from_file(file, fingerprint, self.domain, self.limits)?;
            let pending = std::mem::take(&mut self.pending);
            merge_pending(&mut latest, pending, self.limits)?;
            write_table_atomic(dir, file, &latest, fingerprint, self.limits)?;
            self.entries = latest;
            drop(lock);
        }
        Ok(())
    }
}
