//! Packed content-addressed per-file warm cache with locked read-modify-publish concurrency.

mod codec;

use self::codec::HashingReader;
use super::cache_lock::{CacheLockGuard, remove_file_quiet};
use super::errors::CacheError;
use super::types::{BatchCache, CacheIdentityDomain, ProgramFingerprint};
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_operators::direct_match::schema::DirectHit;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, ErrorKind, Read, Write};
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

impl CachedOutcome {
    /// Return `(outcome_tag, hits, diagnostics)` for encoding and validation.
    fn parts(&self) -> (u8, &[DirectHit], &[ByteSpan]) {
        match self {
            Self::Rejected { hits, diagnostics } => (TAG_REJECTED, hits, diagnostics),
            Self::Accepted { hits, diagnostics } => (TAG_ACCEPTED, hits, diagnostics),
        }
    }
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

/// Convert any `Result<T, E>` error into a typed [`CacheError`] without wildcard closures.
fn map_err<T, E>(result: Result<T, E>, err: CacheError) -> Result<T, CacheError> {
    if let Ok(value) = result {
        Ok(value)
    } else {
        Err(err)
    }
}

/// Compute the deterministic content key for one source file.
pub(super) fn file_key(path: &str, source: &[u8]) -> Result<CacheKey, CacheError> {
    let source_len = map_err(u64::try_from(source.len()), CacheError::EncodingOverflow)?;
    Ok(CacheKey {
        path: Arc::from(path),
        source_len,
        source_sha256: Sha256::digest(source).into(),
    })
}

/// Encode one 4-bit nibble as a lowercase hexadecimal ASCII character.
#[inline]
const fn hex_nibble(nib: u8) -> u8 {
    if nib < 10_u8 {
        b'0'.wrapping_add(nib)
    } else {
        b'a'.wrapping_add(nib.wrapping_sub(10_u8))
    }
}

/// Format a 32-byte digest as 64 lowercase hexadecimal ASCII characters.
pub(super) fn hex_digest(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64_usize);
    for &byte in bytes {
        out.push(char::from(hex_nibble(byte >> 4_u8)));
        out.push(char::from(hex_nibble(byte & 0x0f_u8)));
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
    if hit.rule.0 >= domain.rule_count
        || (domain.kind_count > 0_usize && usize::from(u16::from(hit.id.kind)) >= domain.kind_count)
    {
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
    let (_, hits, diagnostics) = outcome.parts();
    if hits.len() > limits.hits_per_file || diagnostics.len() > limits.hits_per_file {
        return Err(CacheError::LimitExceeded);
    }
    for hit in hits {
        validate_hit(hit, domain, source_len)?;
    }
    for &diag in diagnostics {
        validate_span(diag.start, diag.end, source_len)?;
    }
    Ok(())
}

/// Streaming reader folding payload body bytes into `Sha256` while enforcing `max_file_bytes`.
/// Stream-decode and validate a packed v3 `.ryocache` payload without holding full raw bytes.
fn decode_table_from_reader<R>(
    source: R,
    expected_fp: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<BTreeMap<CacheKey, CachedOutcome>, CacheError>
where
    R: Read,
{
    let mut reader = HashingReader::new(source, limits.file_bytes);
    if &reader.take_array::<8>()? != CACHE_MAGIC
        || &reader.take_array::<32>()? != expected_fp.as_bytes()
    {
        return Err(CacheError::Corrupt);
    }
    let count = map_err(
        usize::try_from(u64::from_le_bytes(reader.take_array::<8>()?)),
        CacheError::LimitExceeded,
    )?;
    if count > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    let mut entries = BTreeMap::new();
    let mut path_scratch = Vec::with_capacity(256_usize);
    for _ in 0_usize..count {
        let (key, outcome) = reader.read_entry(&mut path_scratch, domain, limits)?;
        if entries.insert(key, outcome).is_some() {
            return Err(CacheError::DuplicateKey);
        }
    }
    reader.verify_trailing_checksum()?;
    Ok(entries)
}

/// Decode and strictly validate an in-memory packed v3 `.ryocache` slice for tests.
#[cfg(test)]
pub(super) fn decode_table(
    raw: &[u8],
    expected_fp: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<BTreeMap<CacheKey, CachedOutcome>, CacheError> {
    if raw.len() > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    decode_table_from_reader(raw, expected_fp, domain, limits)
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
        let (_, hits, diagnostics) = outcome.parts();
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
    /// Write `bytes` to `inner` while folding them into the running SHA-256 digest.
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), CacheError> {
        let next = self
            .written
            .checked_add(bytes.len())
            .ok_or(CacheError::EncodingOverflow)?;
        if next > self.max_body_bytes {
            return Err(CacheError::LimitExceeded);
        }
        self.written = next;
        self.hasher.update(bytes);
        map_err(self.inner.write_all(bytes), CacheError::WriteIo)
    }

    /// Write a `usize` count as a little-endian `u32`.
    fn write_u32_len(&mut self, len: usize) -> Result<(), CacheError> {
        self.write_all(&map_err(u32::try_from(len), CacheError::EncodingOverflow)?.to_le_bytes())
    }

    /// Stream little-endian encoded `DirectHit` and diagnostic `ByteSpan` records.
    fn write_outcome(&mut self, outcome: &CachedOutcome) -> Result<(), CacheError> {
        let (tag, hits, diagnostics) = outcome.parts();
        self.write_all(&[tag])?;
        self.write_u32_len(hits.len())?;
        for hit in hits {
            self.write_u32_len(hit.rule.0)?;
            self.write_all(&u32::from(hit.id.start).to_le_bytes())?;
            self.write_all(&u32::from(hit.id.end).to_le_bytes())?;
            self.write_all(&u16::from(hit.id.kind).to_le_bytes())?;
            self.write_all(&u32::from(hit.start).to_le_bytes())?;
            self.write_all(&u32::from(hit.end).to_le_bytes())?;
        }
        self.write_u32_len(diagnostics.len())?;
        for diag in diagnostics {
            self.write_all(&u32::from(diag.start).to_le_bytes())?;
            self.write_all(&u32::from(diag.end).to_le_bytes())?;
        }
        Ok(())
    }

    /// Finalize the body digest, append the trailing 32-byte checksum, and flush `inner`.
    fn finish(mut self) -> Result<(), CacheError> {
        let checksum: [u8; 32] = self.hasher.finalize().into();
        let res = self
            .inner
            .write_all(&checksum)
            .and_then(|()| self.inner.flush());
        map_err(res, CacheError::WriteIo)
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
    let mut out = HashingWriter {
        inner: sink,
        hasher: Sha256::new(),
        written: 0_usize,
        max_body_bytes: limits.file_bytes.saturating_sub(CHECKSUM_BYTES),
    };
    out.write_all(CACHE_MAGIC)?;
    out.write_all(fingerprint.as_bytes())?;
    let count = map_err(u64::try_from(entries.len()), CacheError::EncodingOverflow)?;
    out.write_all(&count.to_le_bytes())?;
    for (key, outcome) in entries {
        out.write_u32_len(key.path.len())?;
        out.write_all(key.path.as_bytes())?;
        out.write_all(&key.source_len.to_le_bytes())?;
        out.write_all(&key.source_sha256)?;
        out.write_outcome(outcome)?;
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

/// Stream-load an existing packed cache file, returning an empty map on clean cold miss.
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
    if let Ok(meta) = handle.metadata()
        && usize::try_from(meta.len())
            .ok()
            .is_none_or(|len| len > limits.file_bytes)
    {
        return Err(CacheError::LimitExceeded);
    }
    decode_table_from_reader(
        BufReader::with_capacity(STREAM_BUFFER_BYTES, handle),
        fingerprint,
        domain,
        limits,
    )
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
    map_err(fs::create_dir_all(dir), CacheError::WriteIo)?;
    let pid = std::process::id();
    let seq = TMP_FILE_SEQ.fetch_add(1_u64, Ordering::Relaxed);
    let file_name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("cache");
    let mut tmp_name = String::with_capacity(file_name.len().saturating_add(48_usize));
    map_err(
        write!(&mut tmp_name, ".{file_name}.{pid}.{seq}.tmp"),
        CacheError::WriteIo,
    )?;
    let tmp = dir.join(tmp_name);
    let handle = map_err(
        OpenOptions::new().write(true).create_new(true).open(&tmp),
        CacheError::WriteIo,
    )?;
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

/// Evict oldest entries from `entries` until `excess` drops to zero, returning remaining excess.
fn pop_oldest(entries: &mut BTreeMap<CacheKey, CachedOutcome>, mut excess: usize) -> usize {
    while excess > 0_usize && entries.pop_first().is_some() {
        excess = excess.saturating_sub(1_usize);
    }
    excess
}

/// Whether an existing cache entry path is superseded by a newly inserted batch.
#[derive(Clone, Copy, Eq, PartialEq)]
enum PathStatus {
    /// Entry path is not present in the pending batch.
    Current,
    /// Entry path is replaced by a newer entry in the pending batch.
    Superseded,
}

/// Classify whether `path` is present in the O(log M) `updated_paths` set.
#[inline]
fn path_status(updated_paths: &BTreeSet<&str>, path: &str) -> PathStatus {
    if updated_paths.contains(path) {
        PathStatus::Superseded
    } else {
        PathStatus::Current
    }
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
    let updated_paths: BTreeSet<&str> = pending.keys().map(|key| key.path.as_ref()).collect();
    entries.retain(|existing_key, _| {
        path_status(&updated_paths, existing_key.path.as_ref()) == PathStatus::Current
    });
    drop(updated_paths);
    let excess = entries
        .len()
        .saturating_add(pending.len())
        .saturating_sub(limits.entries);
    if pop_oldest(entries, excess) > 0_usize {
        return Err(CacheError::LimitExceeded);
    }
    entries.append(&mut pending);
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
                let target = CacheFileTarget::File {
                    dir: dir.clone(),
                    file,
                };
                (loaded, target)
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
            .retain(|entry_key, _| !updated_paths.contains(entry_key.path.as_ref()));
        self.pending
            .retain(|entry_key, _| !updated_paths.contains(entry_key.path.as_ref()));
        drop(updated_paths);
        let mut fresh: BTreeMap<CacheKey, CachedOutcome> = updates.into_iter().collect();
        let total = self
            .entries
            .len()
            .saturating_add(self.pending.len())
            .saturating_add(fresh.len());
        let rem = pop_oldest(&mut self.entries, total.saturating_sub(self.limits.entries));
        if pop_oldest(&mut self.pending, rem) > 0_usize {
            return Err(CacheError::LimitExceeded);
        }
        self.pending.append(&mut fresh);
        Ok(())
    }

    /// Acquire the exclusive cache lock, release the prior in-memory snapshot before reloading the
    /// latest on-disk table, move pending deltas in without cloning, encode, publish, and release.
    pub(super) fn flush(mut self, fingerprint: ProgramFingerprint) -> Result<(), CacheError> {
        if self.pending.is_empty() {
            drop(self.entries);
            return Ok(());
        }
        if let CacheFileTarget::File { dir, file } = &self.path {
            let lock = CacheLockGuard::acquire(dir, file)?;
            drop(self.entries);
            let mut latest = load_entries_from_file(file, fingerprint, self.domain, self.limits)?;
            merge_pending(&mut latest, std::mem::take(&mut self.pending), self.limits)?;
            write_table_atomic(dir, file, &latest, fingerprint, self.limits)?;
            drop(latest);
            drop(lock);
        }
        Ok(())
    }
}
