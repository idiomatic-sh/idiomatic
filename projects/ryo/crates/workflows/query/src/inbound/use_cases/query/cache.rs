//! Packed content-addressed per-file warm cache with locked read-modify-publish concurrency.

use super::cache_lock::{CacheLockGuard, remove_file_quiet};
use super::errors::CacheError;
use super::types::{BatchCache, CacheIdentityDomain, ProgramFingerprint};
use ryo_language::{ByteSpan, Flag, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Read as _, Write as _};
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
    let digest: [u8; 32] = Sha256::digest(source).into();
    Ok(CacheKey {
        path: Arc::from(path),
        source_len,
        source_sha256: digest,
    })
}

/// Convert one 4-bit nibble (`0..=15`) into a lowercase ASCII hex character.
const fn hex_nibble(nibble: u8) -> char {
    match nibble & 0x0f_u8 {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'a',
        11 => 'b',
        12 => 'c',
        13 => 'd',
        14 => 'e',
        _ => 'f',
    }
}

/// Format a 32-byte digest as 64 lowercase hexadecimal ASCII characters.
pub(super) fn hex_digest(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for &byte in bytes {
        out.push(hex_nibble(byte >> 4_u8));
        out.push(hex_nibble(byte));
    }
    out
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
    let start = u64::from(hit.start.0);
    let end = u64::from(hit.end.0);
    if start > end || end > source_len {
        return Err(CacheError::Corrupt);
    }
    let id_start = u64::from(hit.id.start.0);
    let id_end = u64::from(hit.id.end.0);
    if id_start > id_end || id_end > source_len {
        return Err(CacheError::Corrupt);
    }
    Ok(())
}

/// Validate one diagnostic span against the source file length.
fn validate_diagnostic(span: ByteSpan, source_len: u64) -> Result<(), CacheError> {
    let start = u64::from(span.start.0);
    let end = u64::from(span.end.0);
    if start > end || end > source_len {
        return Err(CacheError::Corrupt);
    }
    Ok(())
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
        validate_diagnostic(diag, source_len)?;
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
        let id_start = reader.take_u32()?;
        let id_end = reader.take_u32()?;
        let id_kind = reader.take_u16()?;
        let start = reader.take_u32()?;
        let end = reader.take_u32()?;
        let hit = DirectHit {
            rule: RuleOrdinal(rule),
            id: NodeIdentity {
                start: Offset::from(id_start),
                end: Offset::from(id_end),
                kind: KindBits::from(id_kind),
            },
            start: Offset::from(start),
            end: Offset::from(end),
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
        let start = Offset::from(reader.take_u32()?);
        let end = Offset::from(reader.take_u32()?);
        let span = ByteSpan { start, end };
        validate_diagnostic(span, source_len)?;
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
    let key = CacheKey {
        path: Arc::from(path_str),
        source_len,
        source_sha256,
    };
    Ok((key, outcome))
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
    let count_u64 = reader.take_u64()?;
    let Ok(count) = usize::try_from(count_u64) else {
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

/// Compute exact serialized byte size of `entries`, validating all configured limits.
fn measure_encoded_bytes(
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    limits: CacheLimits,
) -> Result<usize, CacheError> {
    if entries.len() > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = CACHE_MAGIC
        .len()
        .checked_add(32_usize)
        .and_then(|val| val.checked_add(8_usize))
        .and_then(|val| val.checked_add(CHECKSUM_BYTES))
        .ok_or(CacheError::EncodingOverflow)?;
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
        let header_width = 4_usize
            .checked_add(key.path.len())
            .and_then(|val| val.checked_add(8_usize + 32_usize + 1_usize + 4_usize + 4_usize))
            .ok_or(CacheError::EncodingOverflow)?;
        let hits_width = hits
            .len()
            .checked_mul(HIT_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        let diag_width = diagnostics
            .len()
            .checked_mul(DIAG_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        exact_bytes = exact_bytes
            .checked_add(header_width)
            .and_then(|val| val.checked_add(hits_width))
            .and_then(|val| val.checked_add(diag_width))
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    Ok(exact_bytes)
}

/// Append little-endian encoded `DirectHit` records to `out`.
fn encode_hits(out: &mut Vec<u8>, hits: &[DirectHit]) -> Result<(), CacheError> {
    let Ok(hit_count) = u32::try_from(hits.len()) else {
        return Err(CacheError::EncodingOverflow);
    };
    out.extend_from_slice(&hit_count.to_le_bytes());
    for hit in hits {
        let Ok(rule) = u32::try_from(hit.rule.0) else {
            return Err(CacheError::EncodingOverflow);
        };
        out.extend_from_slice(&rule.to_le_bytes());
        out.extend_from_slice(&u32::from(hit.id.start).to_le_bytes());
        out.extend_from_slice(&u32::from(hit.id.end).to_le_bytes());
        out.extend_from_slice(&u16::from(hit.id.kind).to_le_bytes());
        out.extend_from_slice(&u32::from(hit.start).to_le_bytes());
        out.extend_from_slice(&u32::from(hit.end).to_le_bytes());
    }
    Ok(())
}

/// Append little-endian encoded diagnostic `ByteSpan` records to `out`.
fn encode_diagnostics(out: &mut Vec<u8>, diagnostics: &[ByteSpan]) -> Result<(), CacheError> {
    let Ok(diag_count) = u32::try_from(diagnostics.len()) else {
        return Err(CacheError::EncodingOverflow);
    };
    out.extend_from_slice(&diag_count.to_le_bytes());
    for diag in diagnostics {
        out.extend_from_slice(&u32::from(diag.start).to_le_bytes());
        out.extend_from_slice(&u32::from(diag.end).to_le_bytes());
    }
    Ok(())
}

/// Encode `entries` into one deterministic packed v3 `.ryocache` buffer with checked bounds.
pub(super) fn encode_table(
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
) -> Result<Vec<u8>, CacheError> {
    let exact_bytes = measure_encoded_bytes(entries, limits)?;
    let mut out = Vec::with_capacity(exact_bytes);
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(fingerprint.as_bytes());
    let Ok(count) = u64::try_from(entries.len()) else {
        return Err(CacheError::EncodingOverflow);
    };
    out.extend_from_slice(&count.to_le_bytes());
    for (key, outcome) in entries {
        let Ok(path_len) = u32::try_from(key.path.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        out.extend_from_slice(&path_len.to_le_bytes());
        out.extend_from_slice(key.path.as_bytes());
        out.extend_from_slice(&key.source_len.to_le_bytes());
        out.extend_from_slice(&key.source_sha256);
        let (tag, hits, diagnostics) = match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => (TAG_REJECTED, hits, diagnostics),
            CachedOutcome::Accepted { hits, diagnostics } => (TAG_ACCEPTED, hits, diagnostics),
        };
        out.push(tag);
        encode_hits(&mut out, hits)?;
        encode_diagnostics(&mut out, diagnostics)?;
    }
    let checksum: [u8; 32] = Sha256::digest(&out).into();
    out.extend_from_slice(&checksum);
    Ok(out)
}

/// Read up to `max_bytes + 1` bytes from `file`, surfacing `NotFound` as `ReadOutcome::NotFound`.
enum ReadOutcome {
    /// No cache file existed yet (clean cold miss).
    NotFound,
    /// Existing cache file bytes read within configured bounds.
    Bytes(Vec<u8>),
}

/// Read an existing cache file with a hard byte bound.
fn read_bounded(file: &Path, max_bytes: usize) -> Result<ReadOutcome, CacheError> {
    let handle = match fs::File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(ReadOutcome::NotFound),
        Err(_) => return Err(CacheError::ReadIo),
    };
    let Ok(limit_u64) = u64::try_from(max_bytes) else {
        return Err(CacheError::LimitExceeded);
    };
    let Some(take_limit) = limit_u64.checked_add(1_u64) else {
        return Err(CacheError::LimitExceeded);
    };
    let mut raw = Vec::new();
    let mut bounded = handle.take(take_limit);
    if bounded.read_to_end(&mut raw).is_err() {
        return Err(CacheError::ReadIo);
    }
    if raw.len() > max_bytes {
        return Err(CacheError::LimitExceeded);
    }
    Ok(ReadOutcome::Bytes(raw))
}

/// Atomically persist `bytes` into `dir`/`file` via a unique process+sequence temp file + rename.
pub(super) fn write_atomic(dir: &Path, file: &Path, bytes: &[u8]) -> Result<(), CacheError> {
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
    tmp_name.push('.');
    tmp_name.push_str(file_name);
    tmp_name.push('.');
    if write!(&mut tmp_name, "{pid}.{seq}.tmp").is_err() {
        return Err(CacheError::WriteIo);
    }
    let tmp = dir.join(tmp_name);
    let Ok(mut handle) = OpenOptions::new().write(true).create_new(true).open(&tmp) else {
        return Err(CacheError::WriteIo);
    };
    if handle.write_all(bytes).is_err() || handle.flush().is_err() {
        drop(handle);
        remove_file_quiet(&tmp);
        return Err(CacheError::WriteIo);
    }
    drop(handle);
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
    let combined = entries.len().saturating_add(pending.len());
    if combined > limits.entries {
        let excess = combined.saturating_sub(limits.entries);
        for _ in 0_usize..excess {
            if entries.pop_first().is_none() {
                break;
            }
        }
    }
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
        match config {
            BatchCache::Off => Ok(Self {
                entries: BTreeMap::new(),
                pending: BTreeMap::new(),
                path: CacheFileTarget::Disabled,
                domain,
                limits,
            }),
            BatchCache::Directory(dir) => {
                let mut file_name = hex_digest(fingerprint.as_bytes());
                file_name.push_str(".ryocache");
                let file = dir.join(file_name);
                let entries = match read_bounded(&file, limits.file_bytes)? {
                    ReadOutcome::NotFound => BTreeMap::new(),
                    ReadOutcome::Bytes(raw) => decode_table(&raw, fingerprint, domain, limits)?,
                };
                Ok(Self {
                    entries,
                    pending: BTreeMap::new(),
                    path: CacheFileTarget::File {
                        dir: dir.clone(),
                        file,
                    },
                    domain,
                    limits,
                })
            }
        }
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
        if let Some(outcome) = self.pending.get(key) {
            return CacheLookup::Hit(outcome);
        }
        match self.entries.get(key) {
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
        let mut fresh: BTreeMap<CacheKey, CachedOutcome> = BTreeMap::new();
        for (key, outcome) in updates {
            drop(fresh.insert(key, outcome));
        }
        let combined = self
            .entries
            .len()
            .saturating_add(self.pending.len())
            .saturating_add(fresh.len());
        if combined > self.limits.entries {
            let mut excess = combined.saturating_sub(self.limits.entries);
            while excess > 0_usize && self.entries.pop_first().is_some() {
                excess = excess.saturating_sub(1_usize);
            }
            while excess > 0_usize && self.pending.pop_first().is_some() {
                excess = excess.saturating_sub(1_usize);
            }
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
            let mut latest = match read_bounded(file, self.limits.file_bytes)? {
                ReadOutcome::NotFound => BTreeMap::new(),
                ReadOutcome::Bytes(raw) => {
                    decode_table(&raw, fingerprint, self.domain, self.limits)?
                }
            };
            let pending = std::mem::take(&mut self.pending);
            merge_pending(&mut latest, pending, self.limits)?;
            let encoded = encode_table(&latest, fingerprint, self.limits)?;
            write_atomic(dir, file, &encoded)?;
            self.entries = latest;
            drop(lock);
        }
        Ok(())
    }
}
