//! Bounded-RAM streaming warm-cache staging and chunked `pread` replay for mega-hit files.

use super::super::errors::{CacheError, QueryError};
use super::super::types::CacheIdentityDomain;
use super::disk::{
    DIAG_CHUNK_COUNT, DiagChunkEncoder, DiskEntryRef, HIT_CHUNK_COUNT, HitChunkEncoder,
    PendingCacheRecorder, PendingOutcome, PendingSpillFile, RandomAccessFile, SpillFileSlot,
    SpilledOutcomeRef,
};
use super::{
    CacheKey, CacheLimits, DIAG_BYTES, HIT_BYTES, TAG_ACCEPTED, TAG_REJECTED, TMP_FILE_SEQ,
    map_err, validate_hit, validate_span,
};
use crate::inbound::use_cases::query::cache_lock::remove_file_quiet;
use ryo_language::{ByteSpan, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;
#[cfg(not(unix))]
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Maximum `DirectHit` count decoded per chunk during warm-cache replay (`<= 512 KiB` RAM).
const REPLAY_STREAM_CHUNK_HITS: usize = 16_384;

/// Stack transfer buffer size when copying raw encoded hits from per-file temp spill to cache spill.
const STREAM_COPY_BUF_BYTES: usize = 16 * 1024;

/// Per-file temporary spill file collecting encoded 22-byte `DirectHit` records as chunks stream
/// out of a mega-hit live evaluation without retaining hit vectors in worker RAM.
pub(in super::super) struct StreamedHitsSpill {
    /// Open read/write handle holding contiguous little-endian 22-byte `DirectHit` records.
    file: File,
    /// Total number of `DirectHit` records encoded into `file`.
    hit_count: usize,
    /// Temporary path removed on drop on platforms that cannot unlink an open file.
    #[cfg(not(unix))]
    path: PathBuf,
}

impl StreamedHitsSpill {
    /// Create a fresh unique per-file hit-spill file inside `dir`.
    pub(in super::super) fn create(dir: &Path) -> Result<Self, CacheError> {
        map_err(fs::create_dir_all(dir), CacheError::WriteIo)?;
        let pid = std::process::id();
        let seq = TMP_FILE_SEQ.fetch_add(1_u64, Ordering::Relaxed);
        let mut name = String::with_capacity(48_usize);
        map_err(
            write!(&mut name, ".ryocache-hits.{pid}.{seq}.tmp"),
            CacheError::WriteIo,
        )?;
        let path = dir.join(name);
        let file = map_err(
            OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path),
            CacheError::WriteIo,
        )?;
        #[cfg(unix)]
        remove_file_quiet(&path);
        Ok(Self {
            file,
            hit_count: 0_usize,
            #[cfg(not(unix))]
            path,
        })
    }

    /// Validate and append one bounded chunk of `DirectHit`s directly to disk.
    pub(in super::super) fn append_hits(
        &mut self,
        hits: &[DirectHit],
        domain: CacheIdentityDomain,
        source_len: u64,
        limits: CacheLimits,
    ) -> Result<(), CacheError> {
        let next_count = self
            .hit_count
            .checked_add(hits.len())
            .ok_or(CacheError::LimitExceeded)?;
        if next_count > limits.hits_per_file {
            return Err(CacheError::LimitExceeded);
        }
        for hit in hits {
            validate_hit(hit, domain, source_len)?;
        }
        let mut encoder = HitChunkEncoder::new();
        for chunk in hits.chunks(HIT_CHUNK_COUNT) {
            let raw_slice = encoder.encode(chunk)?;
            map_err(self.file.write_all(raw_slice), CacheError::WriteIo)?;
        }
        self.hit_count = next_count;
        Ok(())
    }

    /// Rewind to byte 0 and return mutable reader plus exact encoded hit count.
    fn rewind(&mut self) -> Result<(&mut File, usize), CacheError> {
        let pos = map_err(self.file.seek(SeekFrom::Start(0_u64)), CacheError::ReadIo)?;
        if pos != 0_u64 {
            return Err(CacheError::ReadIo);
        }
        Ok((&mut self.file, self.hit_count))
    }
}

#[cfg(not(unix))]
impl Drop for StreamedHitsSpill {
    fn drop(&mut self) {
        remove_file_quiet(&self.path);
    }
}

/// Stream pre-encoded 22-byte hit records from `raw_hits` directly into `pending_spill` using
/// a fixed 16 KiB stack buffer, followed by `diagnostics`.
fn append_streamed_hits(
    pending_spill: &mut PendingSpillFile,
    tag: u8,
    raw_hits: &mut File,
    hit_count: usize,
    diagnostics: &[ByteSpan],
) -> Result<SpilledOutcomeRef, CacheError> {
    let start_offset = pending_spill.written_bytes;
    let hit_len_u32 = map_err(u32::try_from(hit_count), CacheError::EncodingOverflow)?;
    let diag_len_u32 = map_err(
        u32::try_from(diagnostics.len()),
        CacheError::EncodingOverflow,
    )?;
    let mut header = [0_u8; 5];
    header[0] = tag;
    header[1..5].copy_from_slice(&hit_len_u32.to_le_bytes());
    map_err(pending_spill.writer.write_all(&header), CacheError::WriteIo)?;

    let hits_bytes = hit_count
        .checked_mul(HIT_BYTES)
        .ok_or(CacheError::EncodingOverflow)?;
    let mut buf = [0_u8; STREAM_COPY_BUF_BYTES];
    let mut remaining = hits_bytes;
    while remaining > 0_usize {
        let step = remaining.min(buf.len());
        let slice = buf.get_mut(..step).ok_or(CacheError::Corrupt)?;
        map_err(raw_hits.read_exact(slice), CacheError::ReadIo)?;
        map_err(pending_spill.writer.write_all(slice), CacheError::WriteIo)?;
        remaining = remaining.saturating_sub(step);
    }

    map_err(
        pending_spill.writer.write_all(&diag_len_u32.to_le_bytes()),
        CacheError::WriteIo,
    )?;
    let mut diag_encoder = DiagChunkEncoder::new();
    for chunk in diagnostics.chunks(DIAG_CHUNK_COUNT) {
        let slice = diag_encoder.encode(chunk)?;
        map_err(pending_spill.writer.write_all(slice), CacheError::WriteIo)?;
    }

    let byte_len = 1_usize
        .checked_add(4_usize)
        .and_then(|val| val.checked_add(hits_bytes))
        .and_then(|val| val.checked_add(4_usize))
        .and_then(|val| val.checked_add(diagnostics.len().checked_mul(DIAG_BYTES)?))
        .ok_or(CacheError::EncodingOverflow)?;
    let added = map_err(u64::try_from(byte_len), CacheError::EncodingOverflow)?;
    pending_spill.written_bytes = pending_spill
        .written_bytes
        .checked_add(added)
        .ok_or(CacheError::EncodingOverflow)?;
    Ok(SpilledOutcomeRef {
        tag,
        offset: start_offset,
        byte_len,
        hit_count,
        diag_count: diagnostics.len(),
    })
}

/// Return backing cache directory, identity domain, and configured limits for live hit spilling.
pub(in super::super) fn recorder_spill_params(
    recorder: &PendingCacheRecorder,
) -> (&Path, CacheIdentityDomain, CacheLimits) {
    (recorder.dir.as_path(), recorder.domain, recorder.limits)
}

/// Record a completed mega-hit file whose hits were streamed into `spill` with zero hit-vector RAM.
pub(in super::super) fn record_streamed_outcome(
    recorder: &PendingCacheRecorder,
    key: CacheKey,
    acceptance: SyntaxAcceptance,
    mut spill: StreamedHitsSpill,
    diagnostics: &[ByteSpan],
) -> Result<(), CacheError> {
    if key.path.len() > recorder.limits.path_bytes || key.module.len() > recorder.limits.path_bytes
    {
        return Err(CacheError::LimitExceeded);
    }
    if diagnostics.len() > recorder.limits.hits_per_file {
        return Err(CacheError::LimitExceeded);
    }
    for &diag in diagnostics {
        validate_span(diag.start, diag.end, key.source_len)?;
    }
    let tag = match acceptance {
        SyntaxAcceptance::Accepted => TAG_ACCEPTED,
        SyntaxAcceptance::Rejected => TAG_REJECTED,
        SyntaxAcceptance::Undetermined => return Err(CacheError::Corrupt),
    };
    let (raw_hits, hit_count) = spill.rewind()?;
    let mut guard = recorder
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if matches!(guard.spill, SpillFileSlot::Inactive) {
        let pending_spill = PendingSpillFile::create(&recorder.dir)?;
        guard.spill = SpillFileSlot::Active(pending_spill);
    }
    if let SpillFileSlot::Active(pending_spill) = &mut guard.spill {
        let spilled = append_streamed_hits(pending_spill, tag, raw_hits, hit_count, diagnostics)?;
        guard.entries.push((key, PendingOutcome::Spilled(spilled)));
        return Ok(());
    }
    Err(CacheError::WriteIo)
}

/// Decoded streaming warm-cache replay outcome (tail hits + diagnostics + acceptance).
pub(in super::super) struct StreamedCacheHit {
    /// Honest syntax acceptance stored in the cache entry.
    pub(in super::super) acceptance: SyntaxAcceptance,
    /// Remaining tail hits (`<= REPLAY_STREAM_CHUNK_HITS` elements; empty if all chunks streamed).
    pub(in super::super) tail_hits: Vec<DirectHit>,
    /// Decoded diagnostic spans.
    pub(in super::super) diagnostics: Vec<ByteSpan>,
}

/// Outcome of streaming warm-cache lookup for one file key.
pub(in super::super) enum StreamCacheLookup {
    /// Exact key hit whose hits were streamed in bounded chunks into `on_chunk` plus tail.
    Hit(StreamedCacheHit),
    /// No cached entry matched this key.
    Miss,
}

/// Decode one raw 22-byte-aligned hit slice into `dst`, validating each hit against `(domain, source_len)`.
fn decode_hit_slice_into(
    slice: &[u8],
    domain: CacheIdentityDomain,
    source_len: u64,
    dst: &mut Vec<DirectHit>,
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
        dst.push(hit);
    }
    Ok(())
}

/// Stream-decode one on-disk cache entry via positional `pread` in bounded `<= 16,384`-hit
/// chunks into `on_chunk`, returning acceptance, remaining tail hits, and diagnostics.
pub(super) fn stream_entry_outcome(
    entry_ref: DiskEntryRef,
    file: &RandomAccessFile,
    source_len: u64,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
    on_chunk: &mut impl FnMut(&[DirectHit]) -> Result<(), QueryError>,
) -> Result<StreamedCacheHit, QueryError> {
    let hit_count = map_err(
        usize::try_from(entry_ref.hit_count),
        CacheError::LimitExceeded,
    )
    .map_err(QueryError::Cache)?;
    let diag_count = map_err(
        usize::try_from(entry_ref.diag_count),
        CacheError::LimitExceeded,
    )
    .map_err(QueryError::Cache)?;
    if hit_count > limits.hits_per_file || diag_count > limits.hits_per_file {
        return Err(QueryError::Cache(CacheError::LimitExceeded));
    }
    let acceptance = match entry_ref.tag {
        TAG_ACCEPTED => SyntaxAcceptance::Accepted,
        TAG_REJECTED => SyntaxAcceptance::Rejected,
        _ => return Err(QueryError::Cache(CacheError::Corrupt)),
    };

    let mut hit_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
    let mut chunk_hits: Vec<DirectHit> =
        Vec::with_capacity(hit_count.min(REPLAY_STREAM_CHUNK_HITS));
    let mut remaining_hits = hit_count;
    let mut cur_offset = entry_ref.hits_offset;
    while remaining_hits > 0_usize {
        let batch = remaining_hits.min(HIT_CHUNK_COUNT);
        let byte_len = batch
            .checked_mul(HIT_BYTES)
            .ok_or(QueryError::Cache(CacheError::EncodingOverflow))?;
        let slice = hit_buf
            .get_mut(..byte_len)
            .ok_or(QueryError::Cache(CacheError::Corrupt))?;
        file.read_exact_at(cur_offset, slice)
            .map_err(QueryError::Cache)?;
        decode_hit_slice_into(slice, domain, source_len, &mut chunk_hits)
            .map_err(QueryError::Cache)?;
        cur_offset = cur_offset
            .checked_add(
                map_err(u64::try_from(byte_len), CacheError::EncodingOverflow)
                    .map_err(QueryError::Cache)?,
            )
            .ok_or(QueryError::Cache(CacheError::EncodingOverflow))?;
        remaining_hits = remaining_hits.saturating_sub(batch);
        if chunk_hits.len() >= REPLAY_STREAM_CHUNK_HITS && remaining_hits > 0_usize {
            on_chunk(&chunk_hits)?;
            chunk_hits.clear();
        }
    }

    let mut diagnostics = Vec::with_capacity(diag_count);
    let mut diag_buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
    let mut remaining_diags = diag_count;
    let mut diag_offset = entry_ref.diags_offset;
    while remaining_diags > 0_usize {
        let batch = remaining_diags.min(DIAG_CHUNK_COUNT);
        let byte_len = batch
            .checked_mul(DIAG_BYTES)
            .ok_or(QueryError::Cache(CacheError::EncodingOverflow))?;
        let slice = diag_buf
            .get_mut(..byte_len)
            .ok_or(QueryError::Cache(CacheError::Corrupt))?;
        file.read_exact_at(diag_offset, slice)
            .map_err(QueryError::Cache)?;
        let (chunks, _) = slice.as_chunks::<DIAG_BYTES>();
        for raw in chunks {
            let start = Offset::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
            let end = Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]));
            validate_span(start, end, source_len).map_err(QueryError::Cache)?;
            diagnostics.push(ByteSpan { start, end });
        }
        diag_offset = diag_offset
            .checked_add(
                map_err(u64::try_from(byte_len), CacheError::EncodingOverflow)
                    .map_err(QueryError::Cache)?,
            )
            .ok_or(QueryError::Cache(CacheError::EncodingOverflow))?;
        remaining_diags = remaining_diags.saturating_sub(batch);
    }

    Ok(StreamedCacheHit {
        acceptance,
        tail_hits: chunk_hits,
        diagnostics,
    })
}
