//! Lazy on-disk `pread` random-access cache decoding and bounded-RAM pending hit spilling.

use super::super::errors::CacheError;
use super::super::types::CacheIdentityDomain;
use super::{
    CacheLimits, CachedOutcome, DIAG_BYTES, HIT_BYTES, HashingWriter, TAG_ACCEPTED, TAG_REJECTED,
    TMP_FILE_SEQ, map_err, validate_hit, validate_span,
};
use crate::inbound::use_cases::query::cache_lock::remove_file_quiet;
use ryo_language::{ByteSpan, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
#[cfg(not(unix))]
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(not(unix))]
use std::sync::Mutex;
use std::sync::atomic::Ordering;

/// Number of fixed-width `DirectHit` records transferred per stack-buffered `pread` / spill chunk.
pub(super) const HIT_CHUNK_COUNT: usize = 512;
/// Number of fixed-width diagnostic `ByteSpan` records transferred per stack-buffered chunk.
pub(super) const DIAG_CHUNK_COUNT: usize = 512;
/// Pending hit count threshold above which newly recorded cache updates spill to disk.
pub(super) const PENDING_SPILL_THRESHOLD: usize = 2_000_000;

/// Thread-safe random-access file reader (`pread` on Unix; mutex-guarded seek+read elsewhere).
pub(super) struct RandomAccessFile {
    /// Underlying open file descriptor.
    #[cfg(unix)]
    file: File,
    /// Mutex-guarded file descriptor for non-Unix targets.
    #[cfg(not(unix))]
    file: Mutex<File>,
}

impl RandomAccessFile {
    /// Wrap an open [`File`] for concurrent positional reads.
    pub(super) const fn new(file: File) -> Self {
        Self {
            #[cfg(unix)]
            file,
            #[cfg(not(unix))]
            file: Mutex::new(file),
        }
    }

    /// Read exact bytes at `offset` into `buf` without mutating any shared seek cursor.
    pub(super) fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), CacheError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt as _;
            match self.file.read_exact_at(buf, offset) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == ErrorKind::UnexpectedEof => Err(CacheError::Corrupt),
                Err(_) => Err(CacheError::ReadIo),
            }
        }
        #[cfg(not(unix))]
        {
            let Ok(mut guard) = self.file.lock() else {
                return Err(CacheError::ReadIo);
            };
            map_err(guard.seek(SeekFrom::Start(offset)), CacheError::ReadIo)?;
            match guard.read_exact(buf) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == ErrorKind::UnexpectedEof => Err(CacheError::Corrupt),
                Err(_) => Err(CacheError::ReadIo),
            }
        }
    }
}

/// Lightweight on-disk entry index pointer stored in RAM instead of decoded hit vectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DiskEntryRef {
    /// Byte offset from the start of the `.ryocache` file where this entry begins.
    pub(super) offset: u64,
    /// Exact encoded byte length of this entry (key + tag + hits + diagnostics).
    pub(super) len: usize,
    /// Outcome tag (`TAG_REJECTED` or `TAG_ACCEPTED`).
    pub(super) tag: u8,
    /// Byte offset from the start of the file where the hit records begin.
    pub(super) hits_offset: u64,
    /// Exact number of encoded `DirectHit` records.
    pub(super) hit_count: u32,
    /// Byte offset from the start of the file where the diagnostic span records begin.
    pub(super) diags_offset: u64,
    /// Exact number of encoded diagnostic `ByteSpan` records.
    pub(super) diag_count: u32,
}

/// Reusable decoder accumulating validated hits and diagnostics with zero per-chunk allocation.
struct OutcomeChunkDecoder {
    /// Decoded and validated Stage-1 hits.
    hits: Vec<DirectHit>,
    /// Decoded and validated diagnostic byte spans.
    diagnostics: Vec<ByteSpan>,
}

impl OutcomeChunkDecoder {
    /// Construct a decoder pre-sized for `hit_count` hits and `diag_count` diagnostics.
    fn with_capacity(hit_count: usize, diag_count: usize) -> Self {
        Self {
            hits: Vec::with_capacity(hit_count),
            diagnostics: Vec::with_capacity(diag_count),
        }
    }

    /// Decode and validate one raw hit chunk directly into `self.hits`.
    fn push_hits(
        &mut self,
        slice: &[u8],
        domain: CacheIdentityDomain,
        source_len: u64,
    ) -> Result<(), CacheError> {
        let (chunks, _) = slice.as_chunks::<HIT_BYTES>();
        for raw in chunks {
            let rule = map_err(
                usize::try_from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
                CacheError::Corrupt,
            )?;
            let hit = DirectHit {
                rule: RuleOrdinal(rule),
                id: NodeIdentity {
                    start: Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]])),
                    end: Offset::from(u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]])),
                    kind: KindBits::from(u16::from_le_bytes([raw[12], raw[13]])),
                },
                start: Offset::from(u32::from_le_bytes([raw[14], raw[15], raw[16], raw[17]])),
                end: Offset::from(u32::from_le_bytes([raw[18], raw[19], raw[20], raw[21]])),
            };
            validate_hit(&hit, domain, source_len)?;
            self.hits.push(hit);
        }
        Ok(())
    }

    /// Decode and validate one raw diagnostic chunk directly into `self.diagnostics`.
    fn push_diags(&mut self, slice: &[u8], source_len: u64) -> Result<(), CacheError> {
        let (chunks, _) = slice.as_chunks::<DIAG_BYTES>();
        for raw in chunks {
            let start = Offset::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
            let end = Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]));
            validate_span(start, end, source_len)?;
            self.diagnostics.push(ByteSpan { start, end });
        }
        Ok(())
    }

    /// Finalize into a tagged [`CachedOutcome`].
    fn finish(self, tag: u8) -> Result<CachedOutcome, CacheError> {
        let hits: Arc<[DirectHit]> = Arc::from(self.hits);
        let diagnostics: Arc<[ByteSpan]> = Arc::from(self.diagnostics);
        match tag {
            TAG_REJECTED => Ok(CachedOutcome::Rejected { hits, diagnostics }),
            TAG_ACCEPTED => Ok(CachedOutcome::Accepted { hits, diagnostics }),
            _ => Err(CacheError::Corrupt),
        }
    }
}

/// Reusable fixed-size stack encoder for 22-byte `DirectHit` records.
pub(super) struct HitChunkEncoder {
    /// Fixed-size stack serialization buffer.
    buf: [u8; HIT_BYTES * HIT_CHUNK_COUNT],
}

impl HitChunkEncoder {
    /// Construct a zeroed hit encoder buffer.
    pub(super) const fn new() -> Self {
        Self {
            buf: [0_u8; HIT_BYTES * HIT_CHUNK_COUNT],
        }
    }

    /// Encode `chunk` into `self.buf` and return the written byte slice.
    pub(super) fn encode(&mut self, chunk: &[DirectHit]) -> Result<&[u8], CacheError> {
        let (slots, _) = self.buf.as_chunks_mut::<HIT_BYTES>();
        for (slot, hit) in slots.iter_mut().zip(chunk.iter()) {
            let rule_bytes =
                map_err(u32::try_from(hit.rule.0), CacheError::EncodingOverflow)?.to_le_bytes();
            let id_s = u32::from(hit.id.start).to_le_bytes();
            let id_e = u32::from(hit.id.end).to_le_bytes();
            let id_k = u16::from(hit.id.kind).to_le_bytes();
            let st = u32::from(hit.start).to_le_bytes();
            let en = u32::from(hit.end).to_le_bytes();
            *slot = [
                rule_bytes[0],
                rule_bytes[1],
                rule_bytes[2],
                rule_bytes[3],
                id_s[0],
                id_s[1],
                id_s[2],
                id_s[3],
                id_e[0],
                id_e[1],
                id_e[2],
                id_e[3],
                id_k[0],
                id_k[1],
                st[0],
                st[1],
                st[2],
                st[3],
                en[0],
                en[1],
                en[2],
                en[3],
            ];
        }
        let pos = chunk
            .len()
            .checked_mul(HIT_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        self.buf.get(..pos).ok_or(CacheError::EncodingOverflow)
    }
}

/// Reusable fixed-size stack encoder for 8-byte `ByteSpan` diagnostic records.
pub(super) struct DiagChunkEncoder {
    /// Fixed-size stack serialization buffer.
    buf: [u8; DIAG_BYTES * DIAG_CHUNK_COUNT],
}

impl DiagChunkEncoder {
    /// Construct a zeroed diagnostic encoder buffer.
    pub(super) const fn new() -> Self {
        Self {
            buf: [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT],
        }
    }

    /// Encode `chunk` into `self.buf` and return the written byte slice.
    pub(super) fn encode(&mut self, chunk: &[ByteSpan]) -> Result<&[u8], CacheError> {
        let (slots, _) = self.buf.as_chunks_mut::<DIAG_BYTES>();
        for (slot, diag) in slots.iter_mut().zip(chunk.iter()) {
            let st = u32::from(diag.start).to_le_bytes();
            let en = u32::from(diag.end).to_le_bytes();
            *slot = [st[0], st[1], st[2], st[3], en[0], en[1], en[2], en[3]];
        }
        let pos = chunk
            .len()
            .checked_mul(DIAG_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        self.buf.get(..pos).ok_or(CacheError::EncodingOverflow)
    }
}

impl DiskEntryRef {
    /// Estimate bytes required to materialize this entry's hit and diagnostic vectors.
    #[inline]
    pub(super) fn decoded_estimate_bytes(self) -> u64 {
        let hit_size = super::super::constants::usize_to_u64(size_of::<DirectHit>());
        let diag_size = super::super::constants::usize_to_u64(size_of::<ByteSpan>());
        u64::from(self.hit_count)
            .saturating_mul(hit_size)
            .saturating_add(u64::from(self.diag_count).saturating_mul(diag_size))
    }

    /// Decode and validate this single entry on demand via positional `pread`.
    pub(super) fn decode_outcome(
        self,
        file: &RandomAccessFile,
        source_len: u64,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<CachedOutcome, CacheError> {
        let hit_count = map_err(usize::try_from(self.hit_count), CacheError::LimitExceeded)?;
        let diag_count = map_err(usize::try_from(self.diag_count), CacheError::LimitExceeded)?;
        if hit_count > limits.hits_per_file || diag_count > limits.hits_per_file {
            return Err(CacheError::LimitExceeded);
        }
        let mut decoder = OutcomeChunkDecoder::with_capacity(hit_count, diag_count);
        let mut hit_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut remaining_hits = hit_count;
        let mut cur_offset = self.hits_offset;
        while remaining_hits > 0_usize {
            let batch = remaining_hits.min(HIT_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(HIT_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = hit_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            file.read_exact_at(cur_offset, slice)?;
            decoder.push_hits(slice, domain, source_len)?;
            cur_offset = cur_offset
                .checked_add(map_err(
                    u64::try_from(byte_len),
                    CacheError::EncodingOverflow,
                )?)
                .ok_or(CacheError::EncodingOverflow)?;
            remaining_hits = remaining_hits.saturating_sub(batch);
        }

        let mut diag_buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
        let mut remaining_diags = diag_count;
        let mut diag_offset = self.diags_offset;
        while remaining_diags > 0_usize {
            let batch = remaining_diags.min(DIAG_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(DIAG_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = diag_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            file.read_exact_at(diag_offset, slice)?;
            decoder.push_diags(slice, source_len)?;
            diag_offset = diag_offset
                .checked_add(map_err(
                    u64::try_from(byte_len),
                    CacheError::EncodingOverflow,
                )?)
                .ok_or(CacheError::EncodingOverflow)?;
            remaining_diags = remaining_diags.saturating_sub(batch);
        }

        decoder.finish(self.tag)
    }
}

/// Pointer into a temporary [`PendingSpillFile`] holding raw encoded outcome bytes
/// (`tag + hit_count + hits + diag_count + diagnostics`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpilledOutcomeRef {
    /// Outcome tag (`TAG_REJECTED` or `TAG_ACCEPTED`).
    pub(super) tag: u8,
    /// Exact byte offset inside the spill file where the raw encoded outcome starts.
    pub(super) offset: u64,
    /// Exact byte length of the raw encoded outcome (`1 + 4 + hits*22 + 4 + diags*8`).
    pub(super) byte_len: usize,
    /// Exact hit count stored in this spilled outcome.
    pub(super) hit_count: usize,
    /// Exact diagnostic count stored in this spilled outcome.
    pub(super) diag_count: usize,
}

/// Pending warm-cache update waiting to be merged on flush (in-memory or disk-spilled).
#[derive(Clone, Debug)]
pub(super) enum PendingOutcome {
    /// Small/medium update kept in memory until flush.
    InMemory(CachedOutcome),
    /// High-hit update spilled to the temporary [`PendingSpillFile`] to bound peak RAM.
    Spilled(SpilledOutcomeRef),
}

impl PendingOutcome {
    /// Return `(hit_count, diag_count)` for size and limit accounting.
    #[inline]
    pub(super) fn counts(&self) -> (usize, usize) {
        match self {
            Self::InMemory(outcome) => {
                let (_, hits, diagnostics) = outcome.parts();
                (hits.len(), diagnostics.len())
            }
            Self::Spilled(spilled) => (spilled.hit_count, spilled.diag_count),
        }
    }
}

/// Temporary binary spill file inside the cache directory keeping pending mega-hit updates
/// off the heap until atomic merge-flush completes.
pub(super) struct PendingSpillFile {
    /// Open write handle positioned at `written_bytes`.
    pub(super) writer: File,
    /// Random-access reader sharing the same underlying inode.
    reader: RandomAccessFile,
    /// Total bytes written to the spill file so far.
    pub(super) written_bytes: u64,
    /// Temporary path removed on drop on platforms that cannot unlink an open file.
    #[cfg(not(unix))]
    path: PathBuf,
}

impl PendingSpillFile {
    /// Create a fresh unique spill file inside `dir`.
    pub(super) fn create(dir: &Path) -> Result<Self, CacheError> {
        map_err(fs::create_dir_all(dir), CacheError::WriteIo)?;
        let pid = std::process::id();
        let seq = TMP_FILE_SEQ.fetch_add(1_u64, Ordering::Relaxed);
        let mut name = String::with_capacity(48_usize);
        map_err(
            write!(&mut name, ".ryocache-spill.{pid}.{seq}.tmp"),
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
        let reader_handle = map_err(writer.try_clone(), CacheError::WriteIo)?;
        // On Unix, unlink immediately so even an abrupt crash leaves zero temp files behind.
        #[cfg(unix)]
        remove_file_quiet(&path);
        Ok(Self {
            writer,
            reader: RandomAccessFile::new(reader_handle),
            written_bytes: 0_u64,
            #[cfg(not(unix))]
            path,
        })
    }

    /// Encode `outcome` directly into this spill file using fixed stack buffers.
    pub(super) fn append_outcome(
        &mut self,
        outcome: &CachedOutcome,
    ) -> Result<SpilledOutcomeRef, CacheError> {
        let (tag, hits, diagnostics) = outcome.parts();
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

        let mut hit_encoder = HitChunkEncoder::new();
        for chunk in hits.chunks(HIT_CHUNK_COUNT) {
            let slice = hit_encoder.encode(chunk)?;
            map_err(self.writer.write_all(slice), CacheError::WriteIo)?;
        }

        map_err(
            self.writer.write_all(&diag_len_u32.to_le_bytes()),
            CacheError::WriteIo,
        )?;
        let mut diag_encoder = DiagChunkEncoder::new();
        for chunk in diagnostics.chunks(DIAG_CHUNK_COUNT) {
            let slice = diag_encoder.encode(chunk)?;
            map_err(self.writer.write_all(slice), CacheError::WriteIo)?;
        }

        let byte_len = 1_usize
            .checked_add(4_usize)
            .and_then(|val| val.checked_add(hits.len().checked_mul(HIT_BYTES)?))
            .and_then(|val| val.checked_add(4_usize))
            .and_then(|val| val.checked_add(diagnostics.len().checked_mul(DIAG_BYTES)?))
            .ok_or(CacheError::EncodingOverflow)?;
        let added = map_err(u64::try_from(byte_len), CacheError::EncodingOverflow)?;
        self.written_bytes = self
            .written_bytes
            .checked_add(added)
            .ok_or(CacheError::EncodingOverflow)?;
        Ok(SpilledOutcomeRef {
            tag,
            offset: start_offset,
            byte_len,
            hit_count: hits.len(),
            diag_count: diagnostics.len(),
        })
    }

    /// Decode a previously spilled outcome back into memory (used only if queried before flush).
    pub(super) fn decode_outcome(
        &self,
        spilled: SpilledOutcomeRef,
        source_len: u64,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<CachedOutcome, CacheError> {
        let hit_count_u32 = map_err(u32::try_from(spilled.hit_count), CacheError::LimitExceeded)?;
        let diag_count_u32 = map_err(u32::try_from(spilled.diag_count), CacheError::LimitExceeded)?;
        let hits_offset = spilled
            .offset
            .checked_add(5_u64)
            .ok_or(CacheError::EncodingOverflow)?;
        let hits_bytes = u64::from(hit_count_u32)
            .checked_mul(map_err(
                u64::try_from(HIT_BYTES),
                CacheError::EncodingOverflow,
            )?)
            .ok_or(CacheError::EncodingOverflow)?;
        let diags_offset = hits_offset
            .checked_add(hits_bytes)
            .and_then(|val| val.checked_add(4_u64))
            .ok_or(CacheError::EncodingOverflow)?;
        let entry_ref = DiskEntryRef {
            offset: spilled.offset,
            len: spilled.byte_len,
            tag: spilled.tag,
            hits_offset,
            hit_count: hit_count_u32,
            diags_offset,
            diag_count: diag_count_u32,
        };
        entry_ref.decode_outcome(&self.reader, source_len, domain, limits)
    }

    /// Stream raw outcome bytes from this spill file directly into `out` using a fixed stack buffer.
    pub(super) fn copy_raw_outcome<W>(
        &self,
        spilled: SpilledOutcomeRef,
        out: &mut HashingWriter<W>,
    ) -> Result<(), CacheError>
    where
        W: Write,
    {
        let mut buf = [0_u8; 16 * 1024];
        let mut remaining = spilled.byte_len;
        let mut offset = spilled.offset;
        while remaining > 0_usize {
            let step = remaining.min(buf.len());
            let slice = buf.get_mut(..step).ok_or(CacheError::Corrupt)?;
            self.reader.read_exact_at(offset, slice)?;
            out.write_all(slice)?;
            offset = offset
                .checked_add(map_err(u64::try_from(step), CacheError::EncodingOverflow)?)
                .ok_or(CacheError::EncodingOverflow)?;
            remaining = remaining.saturating_sub(step);
        }
        Ok(())
    }
}

#[cfg(not(unix))]
impl Drop for PendingSpillFile {
    fn drop(&mut self) {
        remove_file_quiet(&self.path);
    }
}

/// Optional pending spill file state stored inside [`PendingRecorderState`].
pub(super) enum SpillFileSlot {
    /// No entries have exceeded the in-memory hit threshold yet.
    Inactive,
    /// Temporary spill file holding mega-hit pending updates until flush.
    Active(PendingSpillFile),
}

/// Synchronized state owned by [`PendingCacheRecorder`] for live per-file cache update staging.
pub(super) struct PendingRecorderState {
    /// Staged pending updates collected from workers as each file completes.
    pub(super) entries: Vec<(super::CacheKey, PendingOutcome)>,
    /// Total hits currently retained in memory across `entries`.
    pub(super) hits_in_ram: usize,
    /// Lazy spill file created only once `hits_in_ram` exceeds `PENDING_SPILL_THRESHOLD`.
    pub(super) spill: SpillFileSlot,
}

/// Thread-safe per-file cache-update recorder allowing parallel workers to stage or spill
/// newly computed outcomes immediately on file completion without holding mega-hit vectors in RAM.
pub(in super::super) struct PendingCacheRecorder {
    /// Backing cache directory for lazy spill file creation.
    pub(super) dir: PathBuf,
    /// Validated hit-identity domain `(rule_count, kind_count)`.
    pub(super) domain: CacheIdentityDomain,
    /// Enforced entry/path/hit bounds.
    pub(super) limits: CacheLimits,
    /// Guarded staging list and lazy spill file.
    pub(super) state: std::sync::Mutex<PendingRecorderState>,
}

impl PendingCacheRecorder {
    /// Create a fresh recorder targeting `dir` under `(domain, limits)`.
    pub(super) const fn new(
        dir: PathBuf,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Self {
        Self {
            dir,
            domain,
            limits,
            state: std::sync::Mutex::new(PendingRecorderState {
                entries: Vec::new(),
                hits_in_ram: 0_usize,
                spill: SpillFileSlot::Inactive,
            }),
        }
    }

    /// Record one completed file's outcome immediately, spilling to disk once total in-RAM hits
    /// exceed [`PENDING_SPILL_THRESHOLD`] so mega-hit corpora never accumulate in worker memory.
    pub(in super::super) fn record(
        &self,
        key: super::CacheKey,
        outcome: &CachedOutcome,
    ) -> Result<(), CacheError> {
        if key.path.len() > self.limits.path_bytes || key.module.len() > self.limits.path_bytes {
            return Err(CacheError::LimitExceeded);
        }
        super::validate_outcome(outcome, self.domain, key.source_len, self.limits)?;
        let (_, hits, _) = outcome.parts();
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next_in_ram = guard.hits_in_ram.saturating_add(hits.len());
        if next_in_ram > PENDING_SPILL_THRESHOLD {
            if matches!(guard.spill, SpillFileSlot::Inactive) {
                let spill = PendingSpillFile::create(&self.dir)?;
                guard.spill = SpillFileSlot::Active(spill);
            }
            if let SpillFileSlot::Active(spill) = &mut guard.spill {
                let spilled = spill.append_outcome(outcome)?;
                guard.entries.push((key, PendingOutcome::Spilled(spilled)));
                return Ok(());
            }
        }
        guard.hits_in_ram = next_in_ram;
        guard
            .entries
            .push((key, PendingOutcome::InMemory(outcome.clone())));
        Ok(())
    }

    /// Consume the recorder into its staged entries and optional spill file for atomic flush.
    pub(super) fn into_parts(self) -> (Vec<(super::CacheKey, PendingOutcome)>, SpillFileSlot) {
        let state = self
            .state
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (state.entries, state.spill)
    }
}
