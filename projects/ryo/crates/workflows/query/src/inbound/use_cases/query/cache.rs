//! Packed content-addressed per-file warm cache with lazy on-disk `pread` indexing and
//! zero-decode locked streaming merge-flush.

mod codec;
mod disk;
mod stream;
mod stream_merge;

use self::codec::{HashingReader, HashingWriter, encoded_entry_bytes_from_counts};
#[cfg(test)]
pub(super) use self::codec::{decode_table, encode_table};
#[cfg(test)]
use self::disk::PENDING_SPILL_THRESHOLD;
pub(super) use self::disk::PendingCacheRecorder;
use self::disk::{DiskEntryRef, PendingOutcome, PendingSpillFile, RandomAccessFile, SpillFileSlot};
pub(super) use self::stream::{
    StreamCacheLookup, StreamedCacheHit, StreamedHitsSpill, record_streamed_outcome,
    recorder_spill_params,
};
use self::stream_merge::SpillSource;
use super::cache_lock::CacheLockGuard;
use super::errors::{CacheError, QueryError};
use super::types::{BatchCache, CacheIdentityDomain, CacheLoadOutcome, ProgramFingerprint};
use ryo_language::{ByteSpan, Flag, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

/// Magic header and version tag for packed v4 `.ryocache` files (lazy `pread`, full file metadata,
/// independent syntax acceptance, hits, and diagnostics).
const CACHE_MAGIC: &[u8; 8] = b"RYOC0004";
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
/// Fixed per-entry wire overhead excluding `path`, `module`, hits, and diagnostics:
/// `path_len(4) + source_len(8) + sha256(32) + exec(1) + read(1) + mod_len(4) + tag(1) + hit_len(4) + diag_len(4)`.
const FIXED_ENTRY_HEADER_BYTES: usize = 59;
/// Default maximum cache file size (1 GiB).
const DEFAULT_MAX_FILE_BYTES: usize = 1024 * 1024 * 1024;
/// Default maximum retained entries per packed cache file.
const DEFAULT_MAX_ENTRIES: usize = 262_144;
/// Default maximum decoded hits permitted per single source file.
const DEFAULT_MAX_HITS_PER_FILE: usize = 4_194_304;
/// Default maximum UTF-8 path or module length in bytes.
const DEFAULT_MAX_PATH_BYTES: usize = 65_536;
/// Streaming buffered reader/writer capacity (64 KiB) used when scanning or flushing cache files.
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
    /// Maximum UTF-8 path or module length in bytes.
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

/// Content-addressed lookup key for one repository file including file-context metadata.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct CacheKey {
    /// Repository-relative UTF-8 path.
    pub(super) path: Arc<str>,
    /// Exact byte length of the source buffer.
    pub(super) source_len: u64,
    /// Exact SHA-256 digest of the source bytes.
    pub(super) source_sha256: [u8; 32],
    /// Whether the file carried executable permission bits.
    pub(super) executable: Flag,
    /// Whether the file was readable on disk.
    pub(super) readable: Flag,
    /// Canonical module identifier (e.g. dotted package path) when applicable.
    pub(super) module: Arc<str>,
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
    pub(super) fn parts(&self) -> (u8, &[DirectHit], &[ByteSpan]) {
        match self {
            Self::Rejected { hits, diagnostics } => (TAG_REJECTED, hits, diagnostics),
            Self::Accepted { hits, diagnostics } => (TAG_ACCEPTED, hits, diagnostics),
        }
    }
}

/// Result of probing the warm cache for one file key (decoded lazily on exact match; tests only).
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CacheLookup {
    /// Exact key hit with on-demand decoded Stage-1 outcome.
    Hit(CachedOutcome),
    /// No cached entry matched this key.
    Miss,
}

/// Lightweight probe result allowing callers to reserve memory budget before decoding large hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CacheProbe {
    /// Exact key hit with estimated decoded payload size in bytes.
    Hit {
        /// Estimated RAM bytes required to decode this entry's hits and diagnostics.
        estimated_decode_bytes: u64,
    },
    /// No cached entry matched this key.
    Miss,
}

/// Open random-access handle for lazy `pread` lookup of an existing `.ryocache` file.
enum DiskBacking {
    /// No on-disk cache file is open (cold run, disabled, or released before flush).
    Absent,
    /// Verified `.ryocache` file descriptor open for concurrent positional `pread`.
    Open(Arc<RandomAccessFile>),
}

/// Pending mega-hit spill backing state.
enum PendingSpillState {
    /// All pending entries fit comfortably in RAM.
    Inactive,
    /// Pending updates above the RAM threshold spill into this temporary file.
    Active(PendingSpillFile),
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

/// Whether live worker cache-update recording is enabled for this run.
pub(super) enum PendingRecorderTarget {
    /// Caching is disabled; workers discard outcomes after delivery.
    Disabled,
    /// Caching is active; workers stage or spill outcomes per file into this recorder.
    Active(PendingCacheRecorder),
}

/// Lazy on-disk index of one `ProgramFingerprint`'s packed warm cache plus local miss deltas.
pub(super) struct CacheTable {
    /// Lightweight `(CacheKey -> DiskEntryRef)` offset index (zero hit vectors held in RAM).
    disk_index: BTreeMap<CacheKey, DiskEntryRef>,
    /// Open random-access file descriptor backing `disk_index`.
    disk_file: DiskBacking,
    /// Local miss updates computed during this run, merged under lock at flush time.
    pending: BTreeMap<CacheKey, PendingOutcome>,
    /// Lazy spill file keeping mega-hit pending updates off the heap until flush.
    pending_spill: PendingSpillState,
    /// Total hits currently retained in memory across `pending` (test insertion helper).
    #[cfg(test)]
    pending_hits_in_ram: usize,
    /// Whether this cache was disabled, newly created cold, or loaded from an existing file.
    load_outcome: CacheLoadOutcome,
    /// Backing packed cache file path when persistence is active.
    path: CacheFileTarget,
    /// Validated hit-identity domain `(rule_count, kind_count)`.
    domain: CacheIdentityDomain,
    /// Enforced resource and retention limits.
    limits: CacheLimits,
}

/// Convert any `Result<T, E>` error into a typed [`CacheError`] without wildcard closures.
pub(super) fn map_err<T, E>(result: Result<T, E>, err: CacheError) -> Result<T, CacheError> {
    if let Ok(value) = result {
        Ok(value)
    } else {
        Err(err)
    }
}

/// Compute the deterministic content key for one source file with default file metadata.
#[cfg(test)]
pub(super) fn file_key(path: &str, source: &[u8]) -> Result<CacheKey, CacheError> {
    let meta = super::types::FileContextMeta::standard();
    file_key_with_meta(path, source, &meta)
}

/// Compute the deterministic content key for one source file including `FileContext` metadata.
pub(super) fn file_key_with_meta(
    path: &str,
    source: &[u8],
    meta: &super::types::FileContextMeta,
) -> Result<CacheKey, CacheError> {
    let source_len = map_err(u64::try_from(source.len()), CacheError::EncodingOverflow)?;
    Ok(CacheKey {
        path: Arc::from(path),
        source_len,
        source_sha256: Sha256::digest(source).into(),
        executable: meta.executable,
        readable: meta.readable,
        module: Arc::from(meta.module.as_ref()),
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
pub(super) fn validate_span(start: Offset, end: Offset, source_len: u64) -> Result<(), CacheError> {
    if u64::from(start.0) > u64::from(end.0) || u64::from(end.0) > source_len {
        return Err(CacheError::Corrupt);
    }
    Ok(())
}

/// Validate one `DirectHit` against the sealed program identity domain and source length.
pub(super) fn validate_hit(
    hit: &DirectHit,
    domain: CacheIdentityDomain,
    source_len: u64,
) -> Result<(), CacheError> {
    if hit.rule.0 >= domain.rule_count
        || (domain.kind_count > 0_usize && usize::from(u16::from(hit.id.kind)) >= domain.kind_count)
        || u64::from(hit.start.0) > u64::from(hit.end.0)
        || u64::from(hit.end.0) > source_len
        || u64::from(hit.id.start.0) > u64::from(hit.id.end.0)
        || u64::from(hit.id.end.0) > source_len
    {
        return Err(CacheError::Corrupt);
    }
    Ok(())
}

/// Validate every hit and diagnostic inside one [`CachedOutcome`].
pub(super) fn validate_outcome(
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

/// Outcome of scanning an on-disk `.ryocache` file into a lazy `DiskEntryRef` offset index.
struct LazyIndexLoad {
    /// Lightweight offset index (zero hit vectors allocated).
    index: BTreeMap<CacheKey, DiskEntryRef>,
    /// Open random-access handle for `pread` decoding on exact hits.
    backing: DiskBacking,
    /// Whether an existing `.ryocache` file was loaded or needs cold creation.
    outcome: CacheLoadOutcome,
}

/// Stream-scan an existing packed `.ryocache` file into a lazy `(CacheKey -> DiskEntryRef)` index
/// without decoding any hit or diagnostic vectors into RAM.
fn load_index_from_file(
    file: &Path,
    fingerprint: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<LazyIndexLoad, CacheError> {
    let handle = match File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(LazyIndexLoad {
                index: BTreeMap::new(),
                backing: DiskBacking::Absent,
                outcome: CacheLoadOutcome::Created,
            });
        }
        Err(_) => return Err(CacheError::ReadIo),
    };
    if let Ok(meta) = handle.metadata() {
        match usize::try_from(meta.len()) {
            Ok(len) if len <= limits.file_bytes => {}
            Ok(_) | Err(_) => return Err(CacheError::LimitExceeded),
        }
    }
    let index = {
        let mut reader = HashingReader::new(
            BufReader::with_capacity(STREAM_BUFFER_BYTES, &handle),
            limits.file_bytes,
        );
        if &reader.take_array::<8>()? != CACHE_MAGIC
            || &reader.take_array::<32>()? != fingerprint.as_bytes()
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
        let mut map = BTreeMap::new();
        for _ in 0_usize..count {
            let (key, entry_ref) = reader.read_entry_index(domain, limits)?;
            if map.insert(key, entry_ref).is_some() {
                return Err(CacheError::DuplicateKey);
            }
        }
        reader.verify_trailing_checksum()?;
        map
    };
    Ok(LazyIndexLoad {
        index,
        backing: DiskBacking::Open(Arc::new(RandomAccessFile::new(handle))),
        outcome: CacheLoadOutcome::Loaded,
    })
}

impl CacheTable {
    /// Evict oldest entries from `disk_index` then `pending` until `excess` drops to zero.
    fn evict_oldest(&mut self, mut excess: usize) -> Result<(), CacheError> {
        while excess > 0_usize && self.disk_index.pop_first().is_some() {
            excess = excess.saturating_sub(1_usize);
        }
        while excess > 0_usize && self.pending.pop_first().is_some() {
            excess = excess.saturating_sub(1_usize);
        }
        if excess > 0_usize {
            return Err(CacheError::LimitExceeded);
        }
        Ok(())
    }

    /// Stage one validated outcome in `pending`, spilling to disk automatically past the RAM cap.
    #[cfg(test)]
    fn stage_pending_outcome(
        &mut self,
        outcome: CachedOutcome,
    ) -> Result<PendingOutcome, CacheError> {
        let (_, hits, _) = outcome.parts();
        let next_in_ram = self.pending_hits_in_ram.saturating_add(hits.len());
        if next_in_ram > PENDING_SPILL_THRESHOLD
            && let CacheFileTarget::File { dir, .. } = &self.path
        {
            let dir_path = dir.clone();
            if matches!(self.pending_spill, PendingSpillState::Inactive) {
                let spill = PendingSpillFile::create(&dir_path)?;
                self.pending_spill = PendingSpillState::Active(spill);
            }
            if let PendingSpillState::Active(spill) = &mut self.pending_spill {
                let spilled = spill.append_outcome(&outcome)?;
                return Ok(PendingOutcome::Spilled(spilled));
            }
        }
        self.pending_hits_in_ram = next_in_ram;
        Ok(PendingOutcome::InMemory(outcome))
    }

    /// Load any existing packed cache file for `fingerprint` into a lazy `pread` index.
    pub(super) fn load(
        config: &BatchCache,
        fingerprint: ProgramFingerprint,
        domain: CacheIdentityDomain,
    ) -> Result<Self, CacheError> {
        Self::load_with_limits(config, fingerprint, domain, CacheLimits::DEFAULT)
    }

    /// Load a packed cache file into a lazy `pread` index enforcing custom `limits`.
    pub(super) fn load_with_limits(
        config: &BatchCache,
        fingerprint: ProgramFingerprint,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<Self, CacheError> {
        let (loaded, path) = match config {
            BatchCache::Off => (
                LazyIndexLoad {
                    index: BTreeMap::new(),
                    backing: DiskBacking::Absent,
                    outcome: CacheLoadOutcome::Disabled,
                },
                CacheFileTarget::Disabled,
            ),
            BatchCache::Directory(dir) => {
                let mut file_name = hex_digest(fingerprint.as_bytes());
                file_name.push_str(".ryocache");
                let file = dir.join(file_name);
                let lazy = load_index_from_file(&file, fingerprint, domain, limits)?;
                let target = CacheFileTarget::File {
                    dir: dir.clone(),
                    file,
                };
                (lazy, target)
            }
        };
        Ok(Self {
            disk_index: loaded.index,
            disk_file: loaded.backing,
            pending: BTreeMap::new(),
            pending_spill: PendingSpillState::Inactive,
            #[cfg(test)]
            pending_hits_in_ram: 0_usize,
            load_outcome: loaded.outcome,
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

    /// Report whether an existing cache file was loaded, cold-created, or disabled.
    #[inline]
    pub(super) const fn load_outcome(&self) -> CacheLoadOutcome {
        self.load_outcome
    }

    /// Probe whether `key` exists without decoding its payload, returning estimated decode bytes.
    #[inline]
    pub(super) fn probe(&self, key: &CacheKey) -> CacheProbe {
        if let Some(pending) = self.pending.get(key) {
            let (hits, diags) = pending.counts();
            let est_usize = hits
                .saturating_mul(size_of::<DirectHit>())
                .saturating_add(diags.saturating_mul(size_of::<ByteSpan>()));
            let est = super::constants::usize_to_u64(est_usize);
            return CacheProbe::Hit {
                estimated_decode_bytes: est,
            };
        }
        match self.disk_index.get(key) {
            Some(&entry_ref) => CacheProbe::Hit {
                estimated_decode_bytes: entry_ref.decoded_estimate_bytes(),
            },
            None => CacheProbe::Miss,
        }
    }

    /// Look up `key`, decoding ONLY the exact matched entry on demand via positional `pread` (tests only).
    #[cfg(test)]
    pub(super) fn get(&self, key: &CacheKey) -> Result<CacheLookup, CacheError> {
        if let Some(pending) = self.pending.get(key) {
            return match pending {
                PendingOutcome::InMemory(outcome) => Ok(CacheLookup::Hit(outcome.clone())),
                PendingOutcome::Spilled(spilled) => match &self.pending_spill {
                    PendingSpillState::Active(spill) => spill
                        .decode_outcome(*spilled, key.source_len, self.domain, self.limits)
                        .map(CacheLookup::Hit),
                    PendingSpillState::Inactive => Err(CacheError::Corrupt),
                },
            };
        }
        let Some(&entry_ref) = self.disk_index.get(key) else {
            return Ok(CacheLookup::Miss);
        };
        if entry_ref.hit_count == 0_u32 && entry_ref.diag_count == 0_u32 {
            let outcome = match entry_ref.tag {
                TAG_REJECTED => CachedOutcome::Rejected {
                    hits: Arc::from([]),
                    diagnostics: Arc::from([]),
                },
                TAG_ACCEPTED => CachedOutcome::Accepted {
                    hits: Arc::from([]),
                    diagnostics: Arc::from([]),
                },
                _ => return Err(CacheError::Corrupt),
            };
            return Ok(CacheLookup::Hit(outcome));
        }
        match &self.disk_file {
            DiskBacking::Open(file) => entry_ref
                .decode_outcome(file, key.source_len, self.domain, self.limits)
                .map(CacheLookup::Hit),
            DiskBacking::Absent => Err(CacheError::ReadIo),
        }
    }

    /// Look up `key`, streaming mega-hit on-disk entries in bounded `<= 16,384`-hit chunks into
    /// `on_chunk` without materializing full hit vectors in RAM.
    pub(super) fn stream_get(
        &self,
        key: &CacheKey,
        on_chunk: &mut impl FnMut(&[DirectHit]) -> Result<(), QueryError>,
    ) -> Result<StreamCacheLookup, QueryError> {
        if let Some(pending) = self.pending.get(key) {
            let outcome = match pending {
                PendingOutcome::InMemory(outcome) => outcome.clone(),
                PendingOutcome::Spilled(spilled) => match &self.pending_spill {
                    PendingSpillState::Active(spill) => spill
                        .decode_outcome(*spilled, key.source_len, self.domain, self.limits)
                        .map_err(QueryError::Cache)?,
                    PendingSpillState::Inactive => {
                        return Err(QueryError::Cache(CacheError::Corrupt));
                    }
                },
            };
            let (acceptance, hits, diagnostics) = match outcome {
                CachedOutcome::Accepted { hits, diagnostics } => (
                    SyntaxAcceptance::Accepted,
                    hits.to_vec(),
                    diagnostics.to_vec(),
                ),
                CachedOutcome::Rejected { hits, diagnostics } => (
                    SyntaxAcceptance::Rejected,
                    hits.to_vec(),
                    diagnostics.to_vec(),
                ),
            };
            return Ok(StreamCacheLookup::Hit(StreamedCacheHit {
                acceptance,
                tail_hits: hits,
                diagnostics,
            }));
        }
        let Some(&entry_ref) = self.disk_index.get(key) else {
            return Ok(StreamCacheLookup::Miss);
        };
        if entry_ref.hit_count == 0_u32 && entry_ref.diag_count == 0_u32 {
            let acceptance = match entry_ref.tag {
                TAG_REJECTED => SyntaxAcceptance::Rejected,
                TAG_ACCEPTED => SyntaxAcceptance::Accepted,
                _ => return Err(QueryError::Cache(CacheError::Corrupt)),
            };
            return Ok(StreamCacheLookup::Hit(StreamedCacheHit {
                acceptance,
                tail_hits: Vec::new(),
                diagnostics: Vec::new(),
            }));
        }
        match &self.disk_file {
            DiskBacking::Open(file) => stream::stream_entry_outcome(
                entry_ref,
                file,
                key.source_len,
                self.domain,
                self.limits,
                on_chunk,
            )
            .map(StreamCacheLookup::Hit),
            DiskBacking::Absent => Err(QueryError::Cache(CacheError::ReadIo)),
        }
    }

    /// Merge newly computed miss entries into pending deltas, spilling mega-hit payloads to disk.
    #[cfg(test)]
    pub(super) fn insert_batch(
        &mut self,
        updates: Vec<(CacheKey, CachedOutcome)>,
    ) -> Result<(), CacheError> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut updated_paths: BTreeSet<Arc<str>> = BTreeSet::new();
        for (key, outcome) in &updates {
            if key.path.len() > self.limits.path_bytes || key.module.len() > self.limits.path_bytes
            {
                return Err(CacheError::LimitExceeded);
            }
            validate_outcome(outcome, self.domain, key.source_len, self.limits)?;
            updated_paths.extend([Arc::clone(&key.path)]);
        }
        self.disk_index
            .retain(|entry_key, _| !updated_paths.contains(entry_key.path.as_ref()));
        self.pending
            .retain(|entry_key, _| !updated_paths.contains(entry_key.path.as_ref()));
        drop(updated_paths);

        let mut fresh: BTreeMap<CacheKey, PendingOutcome> = BTreeMap::new();
        for (key, outcome) in updates {
            let staged = self.stage_pending_outcome(outcome)?;
            drop(fresh.insert(key, staged));
        }
        let total = self
            .disk_index
            .len()
            .saturating_add(self.pending.len())
            .saturating_add(fresh.len());
        self.evict_oldest(total.saturating_sub(self.limits.entries))?;
        self.pending.append(&mut fresh);
        Ok(())
    }

    /// Create a thread-safe [`PendingCacheRecorder`] for live worker staging when caching is active.
    pub(super) fn new_recorder(&self) -> PendingRecorderTarget {
        match &self.path {
            CacheFileTarget::Disabled => PendingRecorderTarget::Disabled,
            CacheFileTarget::File { dir, .. } => PendingRecorderTarget::Active(
                PendingCacheRecorder::new(dir.clone(), self.domain, self.limits),
            ),
        }
    }

    /// Absorb staged updates and any active spill file from a completed [`PendingCacheRecorder`].
    pub(super) fn absorb_recorded(
        &mut self,
        recorder: PendingRecorderTarget,
    ) -> Result<(), CacheError> {
        let PendingRecorderTarget::Active(rec) = recorder else {
            return Ok(());
        };
        let (updates, spill_slot) = rec.into_parts();
        if let SpillFileSlot::Active(spill_file) = spill_slot {
            self.pending_spill = PendingSpillState::Active(spill_file);
        }
        if updates.is_empty() {
            return Ok(());
        }
        let mut updated_paths: BTreeSet<Arc<str>> = BTreeSet::new();
        for (key, _) in &updates {
            updated_paths.extend([Arc::clone(&key.path)]);
        }
        self.disk_index
            .retain(|entry_key, _| !updated_paths.contains(entry_key.path.as_ref()));
        self.pending
            .retain(|entry_key, _| !updated_paths.contains(entry_key.path.as_ref()));
        drop(updated_paths);

        let mut fresh: BTreeMap<CacheKey, PendingOutcome> = updates.into_iter().collect();
        let total = self
            .disk_index
            .len()
            .saturating_add(self.pending.len())
            .saturating_add(fresh.len());
        self.evict_oldest(total.saturating_sub(self.limits.entries))?;
        self.pending.append(&mut fresh);
        Ok(())
    }

    /// Release the lightweight on-disk index and open descriptor once workers finish reading.
    pub(super) fn release_entries(&mut self) {
        self.disk_index = BTreeMap::new();
        self.disk_file = DiskBacking::Absent;
    }

    /// Acquire the exclusive cache lock, release any remaining snapshot handle, and stream-merge
    /// pending deltas with unchanged on-disk entries without decoding unchanged hit payloads.
    pub(super) fn flush(self, fingerprint: ProgramFingerprint) -> Result<(), CacheError> {
        let Self {
            disk_index,
            disk_file,
            pending,
            pending_spill,
            path,
            domain,
            limits,
            ..
        } = self;
        drop(disk_index);
        drop(disk_file);
        if pending.is_empty() {
            return Ok(());
        }
        if let CacheFileTarget::File { dir, file } = &path {
            let lock = CacheLockGuard::acquire(dir, file)?;
            let spill_ref = match &pending_spill {
                PendingSpillState::Inactive => SpillSource::Absent,
                PendingSpillState::Active(spill_file) => SpillSource::Active(spill_file),
            };
            stream_merge::flush_streaming_merge(
                dir,
                file,
                pending,
                spill_ref,
                fingerprint,
                domain,
                limits,
            )?;
            drop(lock);
        }
        drop(pending_spill);
        Ok(())
    }
}
