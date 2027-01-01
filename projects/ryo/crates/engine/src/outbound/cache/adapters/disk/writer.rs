//! Packed `.ryocache` index loading, checksummed wire serialization, and atomic merge publication.

use super::connection::{self, DiskBacking};
use super::constants::{
    CACHE_FILE_EXTENSION, CHECKSUM_BYTES, FALLBACK_FILE_STEM, HEADER_PREFIX, RAW_COPY_CHUNK_BYTES,
    STREAM_BUFFER_BYTES, TAG_ACCEPTED, TAG_REJECTED,
};
use super::schemas;
use super::types::{
    DiskByteLen, DiskEntryRef, DiskOffset, PendingOutcome, SpillFileRef, SpilledOutcomeRef,
    SpilledRecordCount, TempFileSeq,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    CacheDomainBounds, CacheEntryPath, CacheFileByteCap, CacheKey, CacheLimits, CacheOpenStatus,
    CacheProgramDigest, CachedOutcome,
};
use ryo_language::Flag;
use sha2::{Digest as _, Sha256};
use std::cmp::Ordering as CmpOrdering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Newly created temporary output file awaiting atomic rename.
#[derive(Debug)]
struct TempOutputFile {
    /// Temporary path in the target directory.
    path: PathBuf,
    /// Open write handle.
    file: File,
}

/// Create a unique temporary output file beside `file` inside `dir`.
fn open_atomic_temp(
    dir: &Path,
    file: &Path,
    seq: TempFileSeq,
) -> Result<TempOutputFile, CacheError> {
    fs::create_dir_all(dir).map_err(|_| CacheError::WriteIo)?;
    let pid = std::process::id();
    let file_name = file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(FALLBACK_FILE_STEM);
    let mut tmp_name = String::with_capacity(file_name.len().saturating_add(48_usize));
    write!(&mut tmp_name, ".{file_name}.{pid}.{}.tmp", seq.0).map_err(|_| CacheError::WriteIo)?;
    let path = dir.join(tmp_name);
    let handle = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| CacheError::WriteIo)?;
    Ok(TempOutputFile { path, file: handle })
}

/// Build the backing packed `.ryocache` path for `fingerprint` inside `dir`.
pub(super) fn cache_file_path(dir: &Path, fingerprint: CacheProgramDigest) -> PathBuf {
    let mut file_name = schemas::hex_digest(fingerprint);
    file_name.push_str(CACHE_FILE_EXTENSION);
    dir.join(file_name)
}

/// Result of opening and stream-indexing an on-disk `.ryocache` file.
pub(super) struct LazyIndexLoad {
    /// Lightweight offset index (zero hit vectors allocated).
    pub(super) index: BTreeMap<CacheKey, DiskEntryRef>,
    /// Open random-access handle for positional reads on exact hits.
    pub(super) backing: DiskBacking,
    /// Whether an existing cache file was loaded or needs cold creation.
    pub(super) status: CacheOpenStatus,
}

/// Stream-scan an existing packed `.ryocache` file into a lazy `(CacheKey -> DiskEntryRef)` index.
pub(super) fn load_index_from_file(
    file: &Path,
    fingerprint: CacheProgramDigest,
    domain: CacheDomainBounds,
    limits: CacheLimits,
) -> Result<LazyIndexLoad, CacheError> {
    let handle = match File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(LazyIndexLoad {
                index: BTreeMap::new(),
                backing: DiskBacking::Absent,
                status: CacheOpenStatus::Created,
            });
        }
        Err(_) => return Err(CacheError::ReadIo),
    };
    if let Ok(meta) = handle.metadata() {
        match usize::try_from(meta.len()) {
            Ok(len) if len <= limits.file_bytes.0 => {}
            Ok(_) | Err(_) => return Err(CacheError::LimitExceeded),
        }
    }
    let index = schemas::index_cache_file(&handle, fingerprint, domain, limits)?;
    Ok(LazyIndexLoad {
        index,
        backing: DiskBacking::Open(Arc::new(handle)),
        status: CacheOpenStatus::Loaded,
    })
}

/// Streaming checksummed wire writer targeting a concrete buffered file.
struct HashingFileWriter {
    /// Buffered file sink.
    inner: BufWriter<File>,
    /// Running SHA-256 digest over body bytes.
    hasher: Sha256,
    /// Total body bytes written so far.
    written: DiskByteLen,
    /// Maximum body bytes permitted before the trailing checksum.
    max_body_bytes: DiskByteLen,
}

/// Nominal borrowed byte frame passed to [`HashingFileWriter::write_all`].
struct WireFrame<'a>(&'a [u8]);

/// Fixed-size stack copy buffer used when copying raw cache entries.
struct RawCopyBuffer([u8; RAW_COPY_CHUNK_BYTES]);

/// Source file paired with a reusable copy buffer for streaming raw entry copies.
struct RawCopySource {
    /// Open existing `.ryocache` file handle.
    file: File,
    /// Reusable chunk copy buffer.
    buf: RawCopyBuffer,
}

impl HashingFileWriter {
    /// Create a checksummed file writer enforcing `max_file_bytes` total output bytes.
    fn new(file: File, max_file_bytes: CacheFileByteCap) -> Self {
        Self {
            inner: BufWriter::with_capacity(STREAM_BUFFER_BYTES, file),
            hasher: Sha256::new(),
            written: DiskByteLen(0_usize),
            max_body_bytes: DiskByteLen(max_file_bytes.0.saturating_sub(CHECKSUM_BYTES)),
        }
    }

    /// Write raw body bytes while hashing and enforcing the size cap.
    fn write_all(&mut self, frame: WireFrame<'_>) -> Result<(), CacheError> {
        let bytes = frame.0;
        let next = self
            .written
            .0
            .checked_add(bytes.len())
            .ok_or(CacheError::EncodingOverflow)?;
        if next > self.max_body_bytes.0 {
            return Err(CacheError::LimitExceeded);
        }
        self.written = DiskByteLen(next);
        self.hasher.update(bytes);
        if self.inner.write_all(bytes).is_err() {
            return Err(CacheError::WriteIo);
        }
        Ok(())
    }

    /// Write the packed cache header (`prefix + fingerprint + entry_count`).
    fn write_header(
        &mut self,
        fingerprint: CacheProgramDigest,
        entry_count: SpilledRecordCount,
    ) -> Result<(), CacheError> {
        self.write_all(WireFrame(HEADER_PREFIX))?;
        self.write_all(WireFrame(&fingerprint.0))?;
        let Ok(count) = u64::try_from(entry_count.0) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(WireFrame(&count.to_le_bytes()))
    }

    /// Write one [`CacheKey`] into the wire stream.
    fn write_key(&mut self, key: &CacheKey) -> Result<(), CacheError> {
        let Ok(path_len) = u32::try_from(key.path.0.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(WireFrame(&path_len.to_le_bytes()))?;
        self.write_all(WireFrame(key.path.0.as_bytes()))?;
        self.write_all(WireFrame(&key.source_len.0.to_le_bytes()))?;
        self.write_all(WireFrame(&key.source_sha256.0))?;
        let exec_byte = match key.executable {
            Flag::Lowered => 0_u8,
            Flag::Raised => 1_u8,
        };
        let read_byte = match key.readable {
            Flag::Lowered => 0_u8,
            Flag::Raised => 1_u8,
        };
        self.write_all(WireFrame(&[exec_byte, read_byte]))?;
        let Ok(module_len) = u32::try_from(key.module.0.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(WireFrame(&module_len.to_le_bytes()))?;
        self.write_all(WireFrame(key.module.0.as_bytes()))
    }

    /// Write one in-memory [`CachedOutcome`] into the wire stream.
    fn write_outcome(&mut self, outcome: &CachedOutcome) -> Result<(), CacheError> {
        let (tag, hits, diagnostics) = match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => {
                (TAG_REJECTED, hits.as_ref(), diagnostics.as_ref())
            }
            CachedOutcome::Accepted { hits, diagnostics } => {
                (TAG_ACCEPTED, hits.as_ref(), diagnostics.as_ref())
            }
        };
        self.write_all(WireFrame(&[tag]))?;
        let Ok(hit_len) = u32::try_from(hits.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(WireFrame(&hit_len.to_le_bytes()))?;
        for hit in hits {
            let raw = schemas::encode_hit_bytes(hit)?;
            self.write_all(WireFrame(&raw))?;
        }
        let Ok(diag_len) = u32::try_from(diagnostics.len()) else {
            return Err(CacheError::EncodingOverflow);
        };
        self.write_all(WireFrame(&diag_len.to_le_bytes()))?;
        for &diag in diagnostics {
            let raw = schemas::encode_diag_bytes(diag);
            self.write_all(WireFrame(&raw))?;
        }
        Ok(())
    }

    /// Copy raw spilled outcome bytes from `spill_file` into `self`.
    fn copy_spilled(
        &mut self,
        spill_file: &File,
        spilled: SpilledOutcomeRef,
    ) -> Result<(), CacheError> {
        let mut buf = [0_u8; RAW_COPY_CHUNK_BYTES];
        let mut remaining = spilled.byte_len.0;
        let mut offset = spilled.offset.0;
        while remaining > 0_usize {
            let step = remaining.min(buf.len());
            let slice = buf.get_mut(..step).ok_or(CacheError::Corrupt)?;
            schemas::read_exact_at_file(spill_file, DiskOffset(offset), slice)?;
            self.write_all(WireFrame(slice))?;
            let Ok(added) = u64::try_from(step) else {
                return Err(CacheError::EncodingOverflow);
            };
            offset = offset
                .checked_add(added)
                .ok_or(CacheError::EncodingOverflow)?;
            remaining = remaining.saturating_sub(step);
        }
        Ok(())
    }

    /// Copy one raw unchanged entry from `source` into `self`.
    fn copy_raw_entry(
        &mut self,
        source: &mut RawCopySource,
        entry_ref: DiskEntryRef,
    ) -> Result<(), CacheError> {
        let Ok(pos) = source.file.seek(SeekFrom::Start(entry_ref.offset.0)) else {
            return Err(CacheError::ReadIo);
        };
        if pos != entry_ref.offset.0 {
            return Err(CacheError::Corrupt);
        }
        let mut remaining = entry_ref.len.0;
        while remaining > 0_usize {
            let step = remaining.min(source.buf.0.len());
            let slice = source.buf.0.get_mut(..step).ok_or(CacheError::Corrupt)?;
            match source.file.read_exact(slice) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::UnexpectedEof => {
                    return Err(CacheError::Corrupt);
                }
                Err(_) => return Err(CacheError::ReadIo),
            }
            self.write_all(WireFrame(slice))?;
            remaining = remaining.saturating_sub(step);
        }
        Ok(())
    }

    /// Finalize the body digest, append the trailing 32-byte checksum, and flush `inner`.
    fn finish(mut self) -> Result<(), CacheError> {
        let checksum: [u8; 32] = self.hasher.finalize().into();
        if self
            .inner
            .write_all(&checksum)
            .and_then(|()| self.inner.flush())
            .is_err()
        {
            return Err(CacheError::WriteIo);
        }
        Ok(())
    }
}

/// Write a fresh packed cache file from `pending` (cold creation) into `dst`.
pub(super) fn write_pending_to_file(
    dst: File,
    pending: &BTreeMap<CacheKey, PendingOutcome>,
    spill_file: SpillFileRef<'_>,
    fingerprint: CacheProgramDigest,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    if pending.len() > limits.entries.0 {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = schemas::frame_overhead_bytes();
    for (key, outcome) in pending {
        let entry_bytes =
            schemas::encoded_entry_bytes(key, schemas::pending_counts(outcome), limits)?;
        exact_bytes = exact_bytes
            .checked_add(entry_bytes.0)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes.0 {
        return Err(CacheError::LimitExceeded);
    }
    let mut out = HashingFileWriter::new(dst, limits.file_bytes);
    out.write_header(fingerprint, SpilledRecordCount(pending.len()))?;
    for (key, outcome) in pending {
        out.write_key(key)?;
        match outcome {
            PendingOutcome::InMemory(cached) => out.write_outcome(cached)?,
            PendingOutcome::Spilled(spilled) => match spill_file {
                SpillFileRef::Active(file) => out.copy_spilled(file, *spilled)?,
                SpillFileRef::Absent => return Err(CacheError::Corrupt),
            },
        }
    }
    out.finish()
}

/// Next source selected during sorted two-way cache table merge.
enum MergePick {
    /// Copy the next unchanged entry from `existing`.
    TakeLeft,
    /// Write the next newly staged entry from `pending`.
    TakeRight,
    /// Both maps contained the same key; reject as duplicate.
    Duplicate,
    /// Both iterators are exhausted.
    Done,
}

/// Stream-merge unchanged `existing` entries from `src` with `pending` entries into `dst`.
fn merge_tables_to_file(
    src: File,
    existing: BTreeMap<CacheKey, DiskEntryRef>,
    pending: BTreeMap<CacheKey, PendingOutcome>,
    spill_file: SpillFileRef<'_>,
    fingerprint: CacheProgramDigest,
    limits: CacheLimits,
    dst: File,
) -> Result<(), CacheError> {
    let total_entries = existing
        .len()
        .checked_add(pending.len())
        .ok_or(CacheError::EncodingOverflow)?;
    if total_entries > limits.entries.0 {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = schemas::frame_overhead_bytes();
    for entry_ref in existing.values() {
        exact_bytes = exact_bytes
            .checked_add(entry_ref.len.0)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    for (key, outcome) in &pending {
        let entry_bytes =
            schemas::encoded_entry_bytes(key, schemas::pending_counts(outcome), limits)?;
        exact_bytes = exact_bytes
            .checked_add(entry_bytes.0)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes.0 {
        return Err(CacheError::LimitExceeded);
    }
    let mut out = HashingFileWriter::new(dst, limits.file_bytes);
    out.write_header(fingerprint, SpilledRecordCount(total_entries))?;
    let mut source = RawCopySource {
        file: src,
        buf: RawCopyBuffer([0_u8; RAW_COPY_CHUNK_BYTES]),
    };
    let mut left = existing.into_iter().peekable();
    let mut right = pending.into_iter().peekable();
    loop {
        let pick = match (left.peek(), right.peek()) {
            (Some((lk, _)), Some((rk, _))) => match lk.cmp(rk) {
                CmpOrdering::Less => MergePick::TakeLeft,
                CmpOrdering::Greater => MergePick::TakeRight,
                CmpOrdering::Equal => MergePick::Duplicate,
            },
            (Some(_), None) => MergePick::TakeLeft,
            (None, Some(_)) => MergePick::TakeRight,
            (None, None) => MergePick::Done,
        };
        match pick {
            MergePick::TakeLeft => {
                if let Some((_, entry_ref)) = left.next() {
                    out.copy_raw_entry(&mut source, entry_ref)?;
                }
            }
            MergePick::TakeRight => {
                let Some((key, outcome)) = right.next() else {
                    continue;
                };
                out.write_key(&key)?;
                match (&outcome, spill_file) {
                    (PendingOutcome::InMemory(cached), _) => out.write_outcome(cached)?,
                    (PendingOutcome::Spilled(spilled), SpillFileRef::Active(file)) => {
                        out.copy_spilled(file, *spilled)?;
                    }
                    (PendingOutcome::Spilled(_), SpillFileRef::Absent) => {
                        return Err(CacheError::Corrupt);
                    }
                }
            }
            MergePick::Duplicate => return Err(CacheError::DuplicateKey),
            MergePick::Done => break,
        }
    }
    out.finish()
}

/// Whether an existing cache entry path is superseded by a newly inserted batch.
#[derive(Clone, Copy, Eq, PartialEq)]
enum PathStatus {
    /// Entry path is not present in the pending batch.
    Current,
    /// Entry path is replaced by a newer entry in the pending batch.
    Superseded,
}

/// Classify whether `path` is present in `updated_paths`.
#[inline]
fn path_status(updated_paths: &BTreeSet<CacheEntryPath>, path: &CacheEntryPath) -> PathStatus {
    if updated_paths.contains(path) {
        PathStatus::Superseded
    } else {
        PathStatus::Current
    }
}

/// Context needed to atomically merge-publish pending updates into one `.ryocache` file.
pub(super) struct AtomicMergeRequest<'a> {
    /// Backing cache directory.
    pub(super) dir: &'a Path,
    /// Target `.ryocache` file path.
    pub(super) file: &'a Path,
    /// Unique sequence number for temporary file creation.
    pub(super) seq: TempFileSeq,
    /// Sealed program fingerprint.
    pub(super) fingerprint: CacheProgramDigest,
    /// Validated hit-identity domain.
    pub(super) domain: CacheDomainBounds,
    /// Enforced resource limits.
    pub(super) limits: CacheLimits,
}

/// Atomically merge `pending` into `req.file` under an exclusive lock without decoding unchanged hits.
pub(super) fn flush_streaming_merge(
    req: AtomicMergeRequest<'_>,
    pending: BTreeMap<CacheKey, PendingOutcome>,
    spill: SpillFileRef<'_>,
) -> Result<(), CacheError> {
    let lock = connection::open_lock_guard(req.dir, req.file)?;
    let existing_opt = match File::open(req.file) {
        Ok(handle) => {
            if let Ok(meta) = handle.metadata() {
                match usize::try_from(meta.len()) {
                    Ok(len) if len <= req.limits.file_bytes.0 => {}
                    Ok(_) | Err(_) => return Err(CacheError::LimitExceeded),
                }
            }
            let index =
                schemas::index_cache_file(&handle, req.fingerprint, req.domain, req.limits)?;
            Some((handle, index))
        }
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(_) => return Err(CacheError::ReadIo),
    };

    let tmp_out = open_atomic_temp(req.dir, req.file, req.seq)?;
    let write_res = match existing_opt {
        None => write_pending_to_file(tmp_out.file, &pending, spill, req.fingerprint, req.limits),
        Some((src_file, mut existing)) => {
            let updated_paths: BTreeSet<CacheEntryPath> =
                pending.keys().map(|key| key.path.clone()).collect();
            existing.retain(|existing_key, _| {
                path_status(&updated_paths, &existing_key.path) == PathStatus::Current
            });
            drop(updated_paths);
            let mut excess = existing
                .len()
                .saturating_add(pending.len())
                .saturating_sub(req.limits.entries.0);
            while excess > 0_usize && existing.pop_first().is_some() {
                excess = excess.saturating_sub(1_usize);
            }
            if excess > 0_usize {
                Err(CacheError::LimitExceeded)
            } else {
                merge_tables_to_file(
                    src_file,
                    existing,
                    pending,
                    spill,
                    req.fingerprint,
                    req.limits,
                    tmp_out.file,
                )
            }
        }
    };
    if let Err(err) = write_res {
        connection::remove_file_quiet(&tmp_out.path);
        drop(lock);
        return Err(err);
    }
    if fs::rename(&tmp_out.path, req.file).is_err() {
        connection::remove_file_quiet(&tmp_out.path);
        drop(lock);
        return Err(CacheError::WriteIo);
    }
    drop(lock);
    Ok(())
}
