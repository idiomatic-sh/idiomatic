//! External OS file handles, exclusive lockfile guard, session state, and temporary spill files.

use super::constants::{
    DIAG_BYTES, DIAG_CHUNK_COUNT, FALLBACK_FILE_STEM, HIDDEN_FILE_PREFIX, HIT_BYTES,
    HIT_CHUNK_COUNT, LOCK_FILE_SUFFIX, MAX_SYMLINK_HOPS, PATH_BACKSLASH_BYTES,
    PATH_BACKSLASH_DOT_BYTES, PATH_DOT_BYTES, PATH_SLASH_BYTES, PATH_SLASH_DOT_BYTES,
    RAW_COPY_CHUNK_BYTES, TAG_ACCEPTED, TAG_REJECTED,
};
use super::schemas;
use super::types::{
    DiskByteLen, DiskEntryRef, DiskOffset, OutcomeTag, PendingPathStep, RecordCount,
    ResolvedDiskPath, SpilledOutcomeRef, SpilledRecordCount, StagedEntry, SymlinkHops, TempFileSeq,
};
use crate::outbound::cache::constants::REPLAY_STREAM_CHUNK_HITS;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    BatchToken, CacheByteCount, CacheDomainBounds, CacheEntryPath, CacheKey, CacheLimits,
    CacheProgramDigest, CacheReplayStep, CachedOutcome,
};
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// Best-effort file removal without anonymous result discard.
pub(super) fn remove_file_quiet(path: &Path) {
    if fs::remove_file(path).is_err() {
        // File already removed or inaccessible during cleanup.
    }
}

/// Convert any `Result<T, E>` error into [`CacheError`].
fn map_err<T, E>(result: Result<T, E>, err: CacheError) -> Result<T, CacheError> {
    if let Ok(value) = result {
        Ok(value)
    } else {
        Err(err)
    }
}

/// Persistent OS-kernel exclusive file lock serializing read-modify-publish updates.
#[derive(Debug)]
pub(super) struct CacheLockGuard {
    /// Open lockfile descriptor holding the OS-kernel exclusive lock until dropped.
    lock_file: File,
}

/// Acquire the OS-kernel exclusive lock guarding `cache_file` inside `dir`.
pub(super) fn open_lock_guard(dir: &Path, cache_file: &Path) -> Result<CacheLockGuard, CacheError> {
    if fs::create_dir_all(dir).is_err() {
        return Err(CacheError::WriteIo);
    }
    let file_name = cache_file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(FALLBACK_FILE_STEM);
    let mut lock_name = String::with_capacity(
        file_name
            .len()
            .saturating_add(HIDDEN_FILE_PREFIX.len())
            .saturating_add(LOCK_FILE_SUFFIX.len()),
    );
    lock_name.push_str(HIDDEN_FILE_PREFIX);
    lock_name.push_str(file_name);
    lock_name.push_str(LOCK_FILE_SUFFIX);
    let lock_path = dir.join(lock_name);
    let Ok(lock_file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
    else {
        return Err(CacheError::WriteIo);
    };
    if lock_file.lock().is_err() {
        return Err(CacheError::LockTimeout);
    }
    Ok(CacheLockGuard { lock_file })
}

impl Drop for CacheLockGuard {
    fn drop(&mut self) {
        if self.lock_file.unlock().is_err() {
            // Closing the descriptor on drop also releases the OS kernel lock.
        }
    }
}

/// Open random-access backing handle for lazy `pread` lookup of an existing `.ryocache` file.
#[derive(Debug)]
pub(super) enum DiskBacking {
    /// No on-disk cache file is open (cold run, disabled, or released before flush).
    Absent,
    /// Verified `.ryocache` file descriptor open for concurrent positional reads.
    Open(Arc<File>),
}

/// Persistence target for an open [`CacheDiskSession`].
#[derive(Debug)]
pub(super) enum CacheFileTarget {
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

/// Optional pending spill file state stored inside [`PendingStageState`].
#[derive(Debug)]
pub(super) enum SpillSlot {
    /// All pending updates fit in memory so far.
    Inactive,
    /// Pending updates above the RAM threshold spill into this temporary file.
    Active(PendingSpillFile),
}

/// Synchronized staging buffer owned by [`OpenBatchRecord`].
#[derive(Debug)]
pub(super) struct PendingStageState {
    /// Staged pending updates collected from workers as each file completes.
    pub(super) entries: Vec<StagedEntry>,
    /// Total hits currently retained in memory across `entries`.
    pub(super) hits_in_ram: SpilledRecordCount,
    /// Lazy spill file created once `hits_in_ram` exceeds `PENDING_SPILL_THRESHOLD`.
    pub(super) spill: SpillSlot,
}

/// Active state of a pull-based chunked replay cursor.
#[derive(Debug)]
pub(super) enum ReplayReaderState {
    /// Single already-decoded outcome ready to emit on the next step.
    Ready {
        /// Honest syntax acceptance.
        acceptance: SyntaxAcceptance,
        /// Remaining tail hits.
        hits: Vec<DirectHit>,
        /// Decoded diagnostic spans.
        diagnostics: Vec<ByteSpan>,
    },
    /// Streaming positional `pread` cursor over an on-disk entry.
    Streaming {
        /// Open backing file handle.
        file: Arc<File>,
        /// Exact source length of the file being replayed.
        source_len: CacheByteCount,
        /// Validated hit-identity domain.
        domain: CacheDomainBounds,
        /// Honest syntax acceptance.
        acceptance: SyntaxAcceptance,
        /// Next hit byte offset.
        hit_offset: DiskOffset,
        /// Remaining hit records to read.
        remaining_hits: RecordCount,
        /// Byte offset where diagnostic records begin.
        diags_offset: DiskOffset,
        /// Total diagnostic record count.
        diag_count: RecordCount,
    },
}

/// Outcome of advancing one pull-based replay cursor step.
pub(super) enum ReplayAdvance {
    /// Emitted one bounded chunk and retained the cursor for subsequent steps.
    More {
        /// Emitted chunk step.
        step: CacheReplayStep,
        /// Remaining cursor state.
        next: ReplayReaderState,
    },
    /// Emitted final completion step; cursor is exhausted.
    Done(CacheReplayStep),
}

impl ReplayReaderState {
    /// Decode all diagnostic spans for a streaming entry.
    fn read_all_diags(
        file: &File,
        diags_offset: DiskOffset,
        diag_count: RecordCount,
        source_len: CacheByteCount,
    ) -> Result<Vec<ByteSpan>, CacheError> {
        let Ok(total) = usize::try_from(diag_count.0) else {
            return Err(CacheError::LimitExceeded);
        };
        let mut diagnostics = Vec::with_capacity(total);
        let mut diag_buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
        let mut remaining = total;
        let mut offset = diags_offset.0;
        while remaining > 0_usize {
            let batch = remaining.min(DIAG_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(DIAG_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = diag_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            schemas::read_exact_at_file(file, DiskOffset(offset), slice)?;
            schemas::decode_diags_into(slice, source_len, &mut diagnostics)?;
            let Ok(added) = u64::try_from(byte_len) else {
                return Err(CacheError::EncodingOverflow);
            };
            offset = offset
                .checked_add(added)
                .ok_or(CacheError::EncodingOverflow)?;
            remaining = remaining.saturating_sub(batch);
        }
        Ok(diagnostics)
    }

    /// Advance this replay cursor by at most `REPLAY_STREAM_CHUNK_HITS`.
    pub(super) fn advance(self) -> Result<ReplayAdvance, CacheError> {
        match self {
            Self::Ready {
                acceptance,
                hits,
                diagnostics,
            } => Ok(ReplayAdvance::Done(CacheReplayStep::Complete {
                acceptance,
                tail_hits: hits,
                diagnostics,
            })),
            Self::Streaming {
                file,
                source_len,
                domain,
                acceptance,
                hit_offset,
                remaining_hits,
                diags_offset,
                diag_count,
            } => {
                let Ok(mut remaining) = usize::try_from(remaining_hits.0) else {
                    return Err(CacheError::LimitExceeded);
                };
                let mut cur_offset = hit_offset.0;
                let mut chunk_hits = Vec::with_capacity(remaining.min(REPLAY_STREAM_CHUNK_HITS));
                let mut hit_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
                while remaining > 0_usize && chunk_hits.len() < REPLAY_STREAM_CHUNK_HITS {
                    let room = REPLAY_STREAM_CHUNK_HITS.saturating_sub(chunk_hits.len());
                    let batch = remaining.min(HIT_CHUNK_COUNT).min(room);
                    let byte_len = batch
                        .checked_mul(HIT_BYTES)
                        .ok_or(CacheError::EncodingOverflow)?;
                    let slice = hit_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
                    schemas::read_exact_at_file(&file, DiskOffset(cur_offset), slice)?;
                    schemas::decode_hits_into(slice, domain, source_len, &mut chunk_hits)?;
                    let Ok(added) = u64::try_from(byte_len) else {
                        return Err(CacheError::EncodingOverflow);
                    };
                    cur_offset = cur_offset
                        .checked_add(added)
                        .ok_or(CacheError::EncodingOverflow)?;
                    remaining = remaining.saturating_sub(batch);
                }
                if remaining > 0_usize {
                    let Ok(rem_u32) = u32::try_from(remaining) else {
                        return Err(CacheError::LimitExceeded);
                    };
                    return Ok(ReplayAdvance::More {
                        step: CacheReplayStep::Chunk(chunk_hits),
                        next: Self::Streaming {
                            file,
                            source_len,
                            domain,
                            acceptance,
                            hit_offset: DiskOffset(cur_offset),
                            remaining_hits: RecordCount(rem_u32),
                            diags_offset,
                            diag_count,
                        },
                    });
                }
                let diagnostics =
                    Self::read_all_diags(&file, diags_offset, diag_count, source_len)?;
                Ok(ReplayAdvance::Done(CacheReplayStep::Complete {
                    acceptance,
                    tail_hits: chunk_hits,
                    diagnostics,
                }))
            }
        }
    }
}

/// Active replay cursor tagged with its owning [`BatchToken`] for batch-scoped cleanup.
#[derive(Debug)]
pub(super) struct OwnedReplaySession {
    /// Batch session that owns this replay cursor.
    pub(super) owner: BatchToken,
    /// Pull-based chunked replay cursor state.
    pub(super) state: ReplayReaderState,
}

/// Capacity-preserving slot state for an open replay cursor in `SessionRegistry::replays`.
#[derive(Debug)]
pub(super) enum ReplaySlot {
    /// Idle cursor ready for the next `next_replay_step` call.
    Active(OwnedReplaySession),
    /// Cursor currently performing unlocked disk I/O; capacity slot remains reserved.
    InFlight {
        /// Batch session that owns this in-flight replay cursor.
        owner: BatchToken,
    },
}

impl ReplaySlot {
    /// Owning batch session token for batch-scoped cleanup and ownership checks.
    pub(super) const fn owner(&self) -> BatchToken {
        match self {
            Self::Active(session) => session.owner,
            Self::InFlight { owner } => *owner,
        }
    }
}

/// Active hit-spill writer tagged with its owning [`BatchToken`] for batch-scoped cleanup.
#[derive(Debug)]
pub(super) struct OwnedSpillSession {
    /// Batch session that owns this temporary spill writer.
    pub(super) owner: BatchToken,
    /// Temporary hit-spill file collecting streamed `DirectHit` records.
    pub(super) spill: StreamedHitsSpill,
}

/// Capacity-preserving slot state for an open hit-spill writer in `SessionRegistry::spills`.
#[derive(Debug)]
pub(super) enum SpillSessionSlot {
    /// Idle hit-spill writer ready for `append_spill_hits` or `commit_hit_spill`.
    Active(OwnedSpillSession),
    /// Hit-spill writer currently performing unlocked disk I/O; capacity slot remains reserved.
    InFlight {
        /// Batch session that owns this in-flight hit-spill writer.
        owner: BatchToken,
    },
}

impl SpillSessionSlot {
    /// Owning batch session token for batch-scoped cleanup and ownership checks.
    pub(super) const fn owner(&self) -> BatchToken {
        match self {
            Self::Active(session) => session.owner,
            Self::InFlight { owner } => *owner,
        }
    }
}

/// Passive immutable metadata for one open disk warm-cache batch.
#[derive(Debug)]
pub(super) struct DiskBatchMeta {
    /// Lightweight `(CacheKey -> DiskEntryRef)` offset index.
    pub(super) disk_index: BTreeMap<CacheKey, DiskEntryRef>,
    /// Open random-access file descriptor backing `disk_index`.
    pub(super) disk_file: DiskBacking,
    /// Backing packed cache file path when persistence is active.
    pub(super) target: CacheFileTarget,
    /// Sealed program digest targeted by this batch.
    pub(super) fingerprint: CacheProgramDigest,
    /// Validated hit-identity domain.
    pub(super) domain: CacheDomainBounds,
    /// Enforced retention limits.
    pub(super) limits: CacheLimits,
}

/// Temporary binary spill file keeping pending mega-hit updates off the heap until atomic flush.
#[derive(Debug)]
pub(super) struct PendingSpillFile {
    /// Open write handle positioned at `written_bytes`.
    writer: File,
    /// Random-access reader sharing the same underlying inode.
    reader: File,
    /// Total bytes written to the spill file so far.
    written_bytes: DiskOffset,
    /// Temporary path removed on drop on platforms that cannot unlink an open file.
    #[cfg(not(unix))]
    path: PathBuf,
}

/// Open a fresh unique pending spill file inside `dir`.
pub(super) fn open_pending_spill(
    dir: &Path,
    seq: TempFileSeq,
) -> Result<PendingSpillFile, CacheError> {
    map_err(fs::create_dir_all(dir), CacheError::WriteIo)?;
    let pid = std::process::id();
    let mut name = String::with_capacity(48_usize);
    map_err(
        write!(&mut name, ".ryocache-spill.{pid}.{}.tmp", seq.0),
        CacheError::WriteIo,
    )?;
    let path = dir.join(name);
    let writer = map_err(
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path),
        CacheError::WriteIo,
    )?;
    let reader = map_err(writer.try_clone(), CacheError::WriteIo)?;
    #[cfg(unix)]
    remove_file_quiet(&path);
    Ok(PendingSpillFile {
        writer,
        reader,
        written_bytes: DiskOffset(0_u64),
        #[cfg(not(unix))]
        path,
    })
}

impl PendingSpillFile {
    /// Borrow the underlying reader handle for wire merge copying.
    pub(super) const fn reader_file(&self) -> &File {
        &self.reader
    }

    /// Encode `outcome` directly into this spill file using fixed stack buffers.
    pub(super) fn append_outcome(
        &mut self,
        outcome: &CachedOutcome,
    ) -> Result<SpilledOutcomeRef, CacheError> {
        let (tag, hits, diagnostics) = match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => {
                (TAG_REJECTED, hits.as_ref(), diagnostics.as_ref())
            }
            CachedOutcome::Accepted { hits, diagnostics } => {
                (TAG_ACCEPTED, hits.as_ref(), diagnostics.as_ref())
            }
        };
        let start_offset = self.written_bytes;
        let hit_len_u32 = map_err(u32::try_from(hits.len()), CacheError::EncodingOverflow)?;
        let diag_len_u32 = map_err(
            u32::try_from(diagnostics.len()),
            CacheError::EncodingOverflow,
        )?;
        let mut header = [0_u8; 5];
        header[0] = tag;
        header[1..5].copy_from_slice(&hit_len_u32.to_le_bytes());
        map_err(self.writer.write_all(&header), CacheError::WriteIo)?;
        schemas::write_encoded_hits_to_file(hits, &mut self.writer)?;
        map_err(
            self.writer.write_all(&diag_len_u32.to_le_bytes()),
            CacheError::WriteIo,
        )?;
        schemas::write_encoded_diags_to_file(diagnostics, &mut self.writer)?;

        let byte_len = 1_usize
            .checked_add(4_usize)
            .and_then(|val| val.checked_add(hits.len().checked_mul(HIT_BYTES)?))
            .and_then(|val| val.checked_add(4_usize))
            .and_then(|val| val.checked_add(diagnostics.len().checked_mul(DIAG_BYTES)?))
            .ok_or(CacheError::EncodingOverflow)?;
        let added = map_err(u64::try_from(byte_len), CacheError::EncodingOverflow)?;
        self.written_bytes = DiskOffset(
            self.written_bytes
                .0
                .checked_add(added)
                .ok_or(CacheError::EncodingOverflow)?,
        );
        Ok(SpilledOutcomeRef {
            tag: OutcomeTag(tag),
            offset: start_offset,
            byte_len: DiskByteLen(byte_len),
            hit_count: SpilledRecordCount(hits.len()),
            diag_count: SpilledRecordCount(diagnostics.len()),
        })
    }

    /// Stream pre-encoded 22-byte hit records from `spill` into `self`, followed by `diagnostics`.
    pub(super) fn append_streamed(
        &mut self,
        tag: OutcomeTag,
        spill: &mut StreamedHitsSpill,
        diagnostics: &[ByteSpan],
    ) -> Result<SpilledOutcomeRef, CacheError> {
        let hit_count = spill.rewind_and_count()?;
        let start_offset = self.written_bytes;
        let hit_len_u32 = map_err(u32::try_from(hit_count.0), CacheError::EncodingOverflow)?;
        let diag_len_u32 = map_err(
            u32::try_from(diagnostics.len()),
            CacheError::EncodingOverflow,
        )?;
        let mut header = [0_u8; 5];
        header[0] = tag.0;
        header[1..5].copy_from_slice(&hit_len_u32.to_le_bytes());
        map_err(self.writer.write_all(&header), CacheError::WriteIo)?;

        let hits_bytes = hit_count
            .0
            .checked_mul(HIT_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        let mut buf = [0_u8; RAW_COPY_CHUNK_BYTES];
        let mut remaining = hits_bytes;
        while remaining > 0_usize {
            let step = remaining.min(buf.len());
            let slice = buf.get_mut(..step).ok_or(CacheError::Corrupt)?;
            map_err(spill.file.read_exact(slice), CacheError::ReadIo)?;
            map_err(self.writer.write_all(slice), CacheError::WriteIo)?;
            remaining = remaining.saturating_sub(step);
        }

        map_err(
            self.writer.write_all(&diag_len_u32.to_le_bytes()),
            CacheError::WriteIo,
        )?;
        schemas::write_encoded_diags_to_file(diagnostics, &mut self.writer)?;

        let byte_len = 1_usize
            .checked_add(4_usize)
            .and_then(|val| val.checked_add(hits_bytes))
            .and_then(|val| val.checked_add(4_usize))
            .and_then(|val| val.checked_add(diagnostics.len().checked_mul(DIAG_BYTES)?))
            .ok_or(CacheError::EncodingOverflow)?;
        let added = map_err(u64::try_from(byte_len), CacheError::EncodingOverflow)?;
        self.written_bytes = DiskOffset(
            self.written_bytes
                .0
                .checked_add(added)
                .ok_or(CacheError::EncodingOverflow)?,
        );
        Ok(SpilledOutcomeRef {
            tag,
            offset: start_offset,
            byte_len: DiskByteLen(byte_len),
            hit_count,
            diag_count: SpilledRecordCount(diagnostics.len()),
        })
    }
}

#[cfg(not(unix))]
impl Drop for PendingSpillFile {
    fn drop(&mut self) {
        remove_file_quiet(&self.path);
    }
}

/// Per-file temporary spill file collecting encoded 22-byte `DirectHit` records as chunks stream.
#[derive(Debug)]
pub(super) struct StreamedHitsSpill {
    /// Open read/write handle holding contiguous little-endian 22-byte `DirectHit` records.
    file: File,
    /// Total number of `DirectHit` records encoded into `file`.
    hit_count: SpilledRecordCount,
    /// Exact source byte length of the active file.
    source_len: CacheByteCount,
    /// Temporary path removed on drop on platforms that cannot unlink an open file.
    #[cfg(not(unix))]
    path: PathBuf,
}

/// Open a fresh unique per-file hit-spill file inside `dir`.
pub(super) fn open_streamed_spill(
    dir: &Path,
    seq: TempFileSeq,
    source_len: CacheByteCount,
) -> Result<StreamedHitsSpill, CacheError> {
    map_err(fs::create_dir_all(dir), CacheError::WriteIo)?;
    let mut name = String::with_capacity(48_usize);
    let pid = std::process::id();
    write!(&mut name, ".ryocache-hits.{pid}.{}.tmp", seq.0).map_err(|_| CacheError::WriteIo)?;
    let path = dir.join(name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| CacheError::WriteIo)?;
    #[cfg(unix)]
    remove_file_quiet(&path);
    Ok(StreamedHitsSpill {
        file,
        hit_count: SpilledRecordCount(0_usize),
        source_len,
        #[cfg(not(unix))]
        path,
    })
}

impl StreamedHitsSpill {
    /// Validate and append one bounded chunk of `DirectHit`s directly to disk.
    pub(super) fn append_hits(
        &mut self,
        hits: &[DirectHit],
        domain: CacheDomainBounds,
        limits: CacheLimits,
    ) -> Result<(), CacheError> {
        let next_count = self
            .hit_count
            .0
            .checked_add(hits.len())
            .ok_or(CacheError::LimitExceeded)?;
        if next_count > limits.hits_per_file.0 {
            return Err(CacheError::LimitExceeded);
        }
        for hit in hits {
            schemas::validate_hit(hit, domain, self.source_len)?;
        }
        schemas::write_encoded_hits_to_file(hits, &mut self.file)?;
        self.hit_count = SpilledRecordCount(next_count);
        Ok(())
    }

    /// Rewind to byte 0 and return exact encoded hit count.
    fn rewind_and_count(&mut self) -> Result<SpilledRecordCount, CacheError> {
        let pos = map_err(self.file.seek(SeekFrom::Start(0_u64)), CacheError::ReadIo)?;
        if pos != 0_u64 {
            return Err(CacheError::ReadIo);
        }
        Ok(self.hit_count)
    }
}

#[cfg(not(unix))]
impl Drop for StreamedHitsSpill {
    fn drop(&mut self) {
        remove_file_quiet(&self.path);
    }
}

/// Bounded containment walker validating relative paths and symlink targets inside `canon_root`.
struct ContainedPathWalk<'a> {
    canon_root: &'a Path,
    root: &'a Path,
    current: PathBuf,
    pending: Vec<PendingPathStep>,
    hops: SymlinkHops,
    missing: Flag,
}

impl ContainedPathWalk<'_> {
    fn push_symlink(&mut self, target: &Path) -> Result<(), CacheError> {
        let raw = target.as_os_str().as_encoded_bytes();
        let trailing_dir = raw == PATH_DOT_BYTES
            || raw.ends_with(PATH_SLASH_BYTES)
            || raw.ends_with(PATH_SLASH_DOT_BYTES)
            || (cfg!(windows)
                && (raw.ends_with(PATH_BACKSLASH_BYTES)
                    || raw.ends_with(PATH_BACKSLASH_DOT_BYTES)));
        let rel = if target.is_absolute() {
            self.current = self.canon_root.to_path_buf();
            target
                .strip_prefix(self.canon_root)
                .or_else(|_| target.strip_prefix(self.root))
                .map_err(|_| CacheError::ReadIo)?
        } else {
            target
        };
        let start_len = self.pending.len();
        self.pending
            .reserve(rel.components().count().saturating_add(1_usize));
        for comp in rel.components() {
            match comp {
                Component::Normal(s) => {
                    self.pending.push(PendingPathStep::Normal(s.to_os_string()));
                }
                Component::ParentDir => self.pending.push(PendingPathStep::Parent),
                Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir => return Err(CacheError::ReadIo),
            }
        }
        if trailing_dir {
            self.pending.push(PendingPathStep::RequireDir);
        }
        if let Some(added) = self.pending.get_mut(start_len..) {
            added.reverse();
        }
        Ok(())
    }

    fn require_current_dir(&mut self) -> Result<(), CacheError> {
        if self.missing == Flag::Raised {
            return Ok(());
        }
        match fs::symlink_metadata(&self.current) {
            Ok(m) if m.is_dir() => Ok(()),
            Ok(_) => {
                self.missing = Flag::Raised;
                Ok(())
            }
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                self.missing = Flag::Raised;
                Ok(())
            }
            Err(_) => Err(CacheError::ReadIo),
        }
    }

    fn resolve(mut self) -> Result<ResolvedDiskPath, CacheError> {
        while let Some(step) = self.pending.pop() {
            match step {
                PendingPathStep::RequireDir => self.require_current_dir()?,
                PendingPathStep::Parent => {
                    self.require_current_dir()?;
                    if self.current == self.canon_root
                        || !self.current.pop()
                        || !self.current.starts_with(self.canon_root)
                    {
                        return Err(CacheError::ReadIo);
                    }
                }
                PendingPathStep::Normal(seg) => {
                    self.current.push(&seg);
                    if self.missing == Flag::Raised {
                        continue;
                    }
                    match fs::symlink_metadata(&self.current) {
                        Err(e)
                            if matches!(
                                e.kind(),
                                ErrorKind::NotFound | ErrorKind::NotADirectory
                            ) =>
                        {
                            self.missing = Flag::Raised;
                        }
                        Err(_) => return Err(CacheError::ReadIo),
                        Ok(m) if m.file_type().is_symlink() => {
                            self.hops = SymlinkHops(self.hops.0.saturating_add(1_usize));
                            if self.hops.0 > MAX_SYMLINK_HOPS {
                                return Err(CacheError::ReadIo);
                            }
                            let link =
                                fs::read_link(&self.current).map_err(|_| CacheError::ReadIo)?;
                            if !self.current.pop() {
                                return Err(CacheError::ReadIo);
                            }
                            self.push_symlink(&link)?;
                        }
                        Ok(_) => {}
                    }
                }
            }
        }
        let target = if self.missing == Flag::Raised {
            self.current
        } else {
            fs::canonicalize(&self.current).map_err(|_| CacheError::ReadIo)?
        };
        if !target.starts_with(self.canon_root) {
            return Err(CacheError::ReadIo);
        }
        Ok(if self.missing == Flag::Raised {
            ResolvedDiskPath::Missing
        } else {
            ResolvedDiskPath::Present(target)
        })
    }
}

/// Validate that `relative` is a safe repo-relative path contained strictly inside canonicalized `root`.
pub(super) fn resolve_contained_path(
    root: &Path,
    relative: &CacheEntryPath,
) -> Result<ResolvedDiskPath, CacheError> {
    let (raw, rel_path) = (relative.0.as_ref(), Path::new(relative.0.as_ref()));
    if raw.trim().is_empty() || raw.contains('\0') || rel_path.is_absolute() {
        return Err(CacheError::ReadIo);
    }
    let mut pending = Vec::with_capacity(rel_path.components().count().saturating_add(1_usize));
    for comp in rel_path.components() {
        match comp {
            Component::Normal(s) => pending.push(PendingPathStep::Normal(s.to_os_string())),
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => {
                return Err(CacheError::ReadIo);
            }
        }
    }
    if pending.is_empty() {
        return Err(CacheError::ReadIo);
    }
    let bytes = raw.as_bytes();
    if bytes == PATH_DOT_BYTES
        || bytes.ends_with(PATH_SLASH_BYTES)
        || bytes.ends_with(PATH_SLASH_DOT_BYTES)
        || (cfg!(windows)
            && (bytes.ends_with(PATH_BACKSLASH_BYTES) || bytes.ends_with(PATH_BACKSLASH_DOT_BYTES)))
    {
        pending.push(PendingPathStep::RequireDir);
    }
    pending.reverse();
    let canon_root = fs::canonicalize(root).map_err(|_| CacheError::ReadIo)?;
    ContainedPathWalk {
        canon_root: &canon_root,
        root,
        current: canon_root.clone(),
        pending,
        hops: SymlinkHops(0_usize),
        missing: Flag::Lowered,
    }
    .resolve()
}
