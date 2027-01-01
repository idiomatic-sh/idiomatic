//! External wire shapes, checked decoding, and streaming validation for `.ryocache` payloads.

use super::constants::{
    CHECKSUM_BYTES, DIAG_BYTES, DIAG_CHUNK_COUNT, FIXED_ENTRY_HEADER_BYTES, HEADER_PREFIX,
    HIT_BYTES, HIT_CHUNK_COUNT, STREAM_BUFFER_BYTES, TAG_ACCEPTED, TAG_REJECTED,
};
use super::types::{
    DiskByteLen, DiskEntryRef, DiskOffset, OutcomeCounts, OutcomeTag, PendingOutcome, RecordCount,
    SpilledRecordCount,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    CacheByteCount, CacheDomainBounds, CacheEntryPath, CacheFileByteCap, CacheKey, CacheLimits,
    CacheModuleId, CachePathByteCap, CacheProgramDigest, CachedOutcome, SourceSha256,
};
use ryo_language::{ByteSpan, Flag, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, ErrorKind, Read as _, Write as _};
#[cfg(not(unix))]
use std::io::{Seek as _, SeekFrom};
#[cfg(unix)]
use std::os::unix::fs::FileExt as _;
use std::sync::Arc;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Wire failure raised when decoding raw cache bytes into validated domain types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum CacheWireSchemaError {
    /// Wire bytes violated framing, prefix, checksum, tag, flag, or bounds invariants.
    #[error("wire payload failed validation")]
    Corrupt,
}

/// Convert [`CacheWireSchemaError`] into [`CacheError`].
pub(super) const fn map_wire_error(err: CacheWireSchemaError) -> CacheError {
    match err {
        CacheWireSchemaError::Corrupt => CacheError::Corrupt,
    }
}

/// Raw wire boolean byte decoded into [`Flag`].
pub(super) struct FlagByteSchema(pub(super) u8);

impl TryFrom<FlagByteSchema> for Flag {
    type Error = CacheWireSchemaError;

    fn try_from(wire: FlagByteSchema) -> Result<Self, Self::Error> {
        if wire.0 == 0_u8 {
            Ok(Self::Lowered)
        } else if wire.0 == 1_u8 {
            Ok(Self::Raised)
        } else {
            Err(CacheWireSchemaError::Corrupt)
        }
    }
}

/// Raw 22-byte wire record decoded into [`DirectHit`].
pub(super) struct DirectHitSchema(pub(super) [u8; HIT_BYTES]);

impl TryFrom<DirectHitSchema> for DirectHit {
    type Error = CacheWireSchemaError;

    fn try_from(raw: DirectHitSchema) -> Result<Self, Self::Error> {
        let b = raw.0;
        let rule = usize::try_from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .map_err(|_| CacheWireSchemaError::Corrupt)?;
        Ok(Self {
            rule: RuleOrdinal(rule),
            id: NodeIdentity {
                start: Offset::from(u32::from_le_bytes([b[4], b[5], b[6], b[7]])),
                end: Offset::from(u32::from_le_bytes([b[8], b[9], b[10], b[11]])),
                kind: KindBits::from(u16::from_le_bytes([b[12], b[13]])),
            },
            start: Offset::from(u32::from_le_bytes([b[14], b[15], b[16], b[17]])),
            end: Offset::from(u32::from_le_bytes([b[18], b[19], b[20], b[21]])),
        })
    }
}

/// Raw 8-byte wire record decoded into [`ByteSpan`].
pub(super) struct DiagSpanSchema(pub(super) [u8; DIAG_BYTES]);

impl TryFrom<DiagSpanSchema> for ByteSpan {
    type Error = CacheWireSchemaError;

    fn try_from(raw: DiagSpanSchema) -> Result<Self, Self::Error> {
        let b = raw.0;
        Ok(Self {
            start: Offset::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            end: Offset::from(u32::from_le_bytes([b[4], b[5], b[6], b[7]])),
        })
    }
}

/// Decoded outcome tag, hit count, and byte offset for one cache entry's hits section.
struct EntryHitsHeaderSchema {
    /// Wire acceptance tag (`TAG_ACCEPTED` or `TAG_REJECTED`).
    tag: OutcomeTag,
    /// Number of encoded hit records in this entry.
    hit_count: RecordCount,
    /// Absolute byte offset where encoded hits begin.
    hits_offset: DiskOffset,
}

/// Decoded diagnostic count and byte offset for one cache entry's diagnostics section.
struct EntryDiagsHeaderSchema {
    /// Number of encoded diagnostic records in this entry.
    diag_count: RecordCount,
    /// Absolute byte offset where encoded diagnostics begin.
    diags_offset: DiskOffset,
}

/// Fixed-size middle fields of a wire [`CacheKey`] between `path` and `module`.
struct KeyFixedFieldsSchema {
    /// Exact source byte length.
    source_len: CacheByteCount,
    /// SHA-256 content digest.
    source_sha256: SourceSha256,
    /// Executable file permission flag.
    executable: Flag,
    /// Readable file permission flag.
    readable: Flag,
}

/// Convert any `Result<T, E>` error into [`CacheError`].
fn map_err<T, E>(result: Result<T, E>, err: CacheError) -> Result<T, CacheError> {
    if let Ok(value) = result {
        Ok(value)
    } else {
        Err(err)
    }
}

/// Encode one [`DirectHit`] into its fixed 22-byte little-endian wire layout.
pub(super) fn encode_hit_bytes(hit: &DirectHit) -> Result<[u8; HIT_BYTES], CacheError> {
    let r = map_err(u32::try_from(hit.rule.0), CacheError::EncodingOverflow)?.to_le_bytes();
    let is = u32::from(hit.id.start).to_le_bytes();
    let ie = u32::from(hit.id.end).to_le_bytes();
    let ik = u16::from(hit.id.kind).to_le_bytes();
    let st = u32::from(hit.start).to_le_bytes();
    let en = u32::from(hit.end).to_le_bytes();
    Ok([
        r[0], r[1], r[2], r[3], is[0], is[1], is[2], is[3], ie[0], ie[1], ie[2], ie[3], ik[0],
        ik[1], st[0], st[1], st[2], st[3], en[0], en[1], en[2], en[3],
    ])
}

/// Encode one [`ByteSpan`] into its fixed 8-byte little-endian wire layout.
pub(super) fn encode_diag_bytes(diag: ByteSpan) -> [u8; DIAG_BYTES] {
    let st = u32::from(diag.start).to_le_bytes();
    let en = u32::from(diag.end).to_le_bytes();
    [st[0], st[1], st[2], st[3], en[0], en[1], en[2], en[3]]
}

/// Validate that `[start, end]` lies within `0..=source_len`.
pub(super) fn validate_span(
    start: Offset,
    end: Offset,
    source_len: CacheByteCount,
) -> Result<(), CacheError> {
    if u64::from(start.0) > u64::from(end.0) || u64::from(end.0) > source_len.0 {
        return Err(CacheError::Corrupt);
    }
    Ok(())
}

/// Validate one `DirectHit` against the sealed program identity domain and source length.
pub(super) fn validate_hit(
    hit: &DirectHit,
    domain: CacheDomainBounds,
    source_len: CacheByteCount,
) -> Result<(), CacheError> {
    if hit.rule.0 >= domain.rule_count.0
        || (domain.kind_count.0 > 0_usize
            && usize::from(u16::from(hit.id.kind)) >= domain.kind_count.0)
        || u64::from(hit.start.0) > u64::from(hit.end.0)
        || u64::from(hit.end.0) > source_len.0
        || u64::from(hit.id.start.0) > u64::from(hit.id.end.0)
        || u64::from(hit.id.end.0) > source_len.0
    {
        return Err(CacheError::Corrupt);
    }
    Ok(())
}

/// Validate every hit and diagnostic inside one [`CachedOutcome`].
pub(super) fn validate_outcome(
    outcome: &CachedOutcome,
    domain: CacheDomainBounds,
    source_len: CacheByteCount,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    let (hits, diagnostics) = match outcome {
        CachedOutcome::Rejected { hits, diagnostics }
        | CachedOutcome::Accepted { hits, diagnostics } => (hits.as_ref(), diagnostics.as_ref()),
    };
    if hits.len() > limits.hits_per_file.0 || diagnostics.len() > limits.hits_per_file.0 {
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

/// Decode and validate one raw hit slice directly into `dst`.
pub(super) fn decode_hits_into(
    slice: &[u8],
    domain: CacheDomainBounds,
    source_len: CacheByteCount,
    dst: &mut Vec<DirectHit>,
) -> Result<(), CacheError> {
    let (chunks, _) = slice.as_chunks::<HIT_BYTES>();
    for &raw in chunks {
        let hit = DirectHit::try_from(DirectHitSchema(raw)).map_err(map_wire_error)?;
        validate_hit(&hit, domain, source_len)?;
        dst.push(hit);
    }
    Ok(())
}

/// Decode and validate one raw diagnostic slice directly into `dst`.
pub(super) fn decode_diags_into(
    slice: &[u8],
    source_len: CacheByteCount,
    dst: &mut Vec<ByteSpan>,
) -> Result<(), CacheError> {
    let (chunks, _) = slice.as_chunks::<DIAG_BYTES>();
    for &raw in chunks {
        let span = ByteSpan::try_from(DiagSpanSchema(raw)).map_err(map_wire_error)?;
        validate_span(span.start, span.end, source_len)?;
        dst.push(span);
    }
    Ok(())
}

/// Reusable stack buffer encoding chunks of fixed-size `DirectHit` wire records.
struct HitChunkSchema([u8; HIT_BYTES * HIT_CHUNK_COUNT]);

impl HitChunkSchema {
    /// Encode `chunk` into `self.0` and return the populated prefix slice.
    fn encode(&mut self, chunk: &[DirectHit]) -> Result<&[u8], CacheError> {
        let (slots, _) = self.0.as_chunks_mut::<HIT_BYTES>();
        for (slot, hit) in slots.iter_mut().zip(chunk.iter()) {
            *slot = encode_hit_bytes(hit)?;
        }
        let pos = chunk
            .len()
            .checked_mul(HIT_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        self.0.get(..pos).ok_or(CacheError::EncodingOverflow)
    }
}

/// Encode `hits` into fixed-size stack chunks and write them to `file`.
pub(super) fn write_encoded_hits_to_file(
    hits: &[DirectHit],
    file: &mut File,
) -> Result<(), CacheError> {
    let mut encoder = HitChunkSchema([0_u8; HIT_BYTES * HIT_CHUNK_COUNT]);
    for chunk in hits.chunks(HIT_CHUNK_COUNT) {
        let slice = encoder.encode(chunk)?;
        map_err(file.write_all(slice), CacheError::WriteIo)?;
    }
    Ok(())
}

/// Reusable stack buffer encoding chunks of fixed-size `ByteSpan` diagnostic wire records.
struct DiagChunkSchema([u8; DIAG_BYTES * DIAG_CHUNK_COUNT]);

impl DiagChunkSchema {
    /// Encode `chunk` into `self.0` and return the populated prefix slice.
    fn encode(&mut self, chunk: &[ByteSpan]) -> Result<&[u8], CacheError> {
        let (slots, _) = self.0.as_chunks_mut::<DIAG_BYTES>();
        for (slot, &diag) in slots.iter_mut().zip(chunk.iter()) {
            *slot = encode_diag_bytes(diag);
        }
        let pos = chunk
            .len()
            .checked_mul(DIAG_BYTES)
            .ok_or(CacheError::EncodingOverflow)?;
        self.0.get(..pos).ok_or(CacheError::EncodingOverflow)
    }
}

/// Encode `diagnostics` into fixed-size stack chunks and write them to `file`.
pub(super) fn write_encoded_diags_to_file(
    diagnostics: &[ByteSpan],
    file: &mut File,
) -> Result<(), CacheError> {
    let mut encoder = DiagChunkSchema([0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT]);
    for chunk in diagnostics.chunks(DIAG_CHUNK_COUNT) {
        let slice = encoder.encode(chunk)?;
        map_err(file.write_all(slice), CacheError::WriteIo)?;
    }
    Ok(())
}

/// Validate exact serialized byte size of one entry from its key and `(hit_count, diag_count)`.
pub(super) fn encoded_entry_bytes(
    key: &CacheKey,
    counts: OutcomeCounts,
    limits: CacheLimits,
) -> Result<DiskByteLen, CacheError> {
    if key.path.0.len() > limits.path_bytes.0 || key.module.0.len() > limits.path_bytes.0 {
        return Err(CacheError::LimitExceeded);
    }
    if counts.hits.0 > limits.hits_per_file.0 || counts.diags.0 > limits.hits_per_file.0 {
        return Err(CacheError::LimitExceeded);
    }
    let len = FIXED_ENTRY_HEADER_BYTES
        .checked_add(key.path.0.len())
        .and_then(|val| val.checked_add(key.module.0.len()))
        .and_then(|val| val.checked_add(counts.hits.0.checked_mul(HIT_BYTES)?))
        .and_then(|val| val.checked_add(counts.diags.0.checked_mul(DIAG_BYTES)?))
        .ok_or(CacheError::EncodingOverflow)?;
    Ok(DiskByteLen(len))
}

/// Return outcome `(hits, diagnostics)` record counts for a [`CachedOutcome`].
pub(super) fn outcome_counts(outcome: &CachedOutcome) -> OutcomeCounts {
    match outcome {
        CachedOutcome::Rejected { hits, diagnostics }
        | CachedOutcome::Accepted { hits, diagnostics } => OutcomeCounts {
            hits: SpilledRecordCount(hits.len()),
            diags: SpilledRecordCount(diagnostics.len()),
        },
    }
}

/// Return `(hit_count, diag_count)` for a [`PendingOutcome`].
pub(super) fn pending_counts(outcome: &PendingOutcome) -> OutcomeCounts {
    match outcome {
        PendingOutcome::InMemory(cached) => outcome_counts(cached),
        PendingOutcome::Spilled(spilled) => OutcomeCounts {
            hits: spilled.hit_count,
            diags: spilled.diag_count,
        },
    }
}

/// Format a 32-byte digest as 64 lowercase hexadecimal ASCII characters.
pub(super) fn hex_digest(digest: CacheProgramDigest) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64_usize);
    for byte in digest.0 {
        let hi = usize::from(byte >> 4_u8);
        let lo = usize::from(byte & 0x0f_u8);
        if let (Some(&hi_ch), Some(&lo_ch)) = (HEX.get(hi), HEX.get(lo)) {
            out.push(char::from(hi_ch));
            out.push(char::from(lo_ch));
        }
    }
    out
}

/// Compute exact packed wire header + trailing checksum overhead bytes.
pub(super) const fn frame_overhead_bytes() -> usize {
    HEADER_PREFIX.len() + 32_usize + 8_usize + CHECKSUM_BYTES
}

/// Positional read from a concrete [`File`] without mutating any shared seek cursor.
pub(super) fn read_exact_at_file(
    file: &File,
    offset: DiskOffset,
    buf: &mut [u8],
) -> Result<(), CacheError> {
    #[cfg(unix)]
    {
        match file.read_exact_at(buf, offset.0) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => Err(CacheError::Corrupt),
            Err(_) => Err(CacheError::ReadIo),
        }
    }
    #[cfg(not(unix))]
    {
        let mut cloned = map_err(file.try_clone(), CacheError::ReadIo)?;
        map_err(cloned.seek(SeekFrom::Start(offset.0)), CacheError::ReadIo)?;
        match cloned.read_exact(buf) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => Err(CacheError::Corrupt),
            Err(_) => Err(CacheError::ReadIo),
        }
    }
}

/// Streaming reader folding payload body bytes into `Sha256` while enforcing `max_file_bytes`.
struct HashingFileReaderSchema<'a> {
    /// Buffered file stream.
    inner: BufReader<&'a File>,
    /// Running SHA-256 digest over all payload body bytes read so far.
    hasher: Sha256,
    /// Total bytes consumed from `inner` so far.
    total_read: usize,
    /// Hard maximum file size permitted including the trailing checksum.
    max_file_bytes: CacheFileByteCap,
    /// Reusable scratch buffer for length-prefixed UTF-8 strings (`path` / `module`).
    str_scratch: Vec<u8>,
}

impl<'a> HashingFileReaderSchema<'a> {
    /// Create a streaming reader over `file` capped at `max_file_bytes`.
    fn new(file: &'a File, max_file_bytes: CacheFileByteCap) -> Self {
        Self {
            inner: BufReader::with_capacity(STREAM_BUFFER_BYTES, file),
            hasher: Sha256::new(),
            total_read: 0_usize,
            max_file_bytes,
            str_scratch: Vec::with_capacity(256_usize),
        }
    }

    /// Read exact body bytes into `buf`, hashing them and enforcing `max_file_bytes`.
    fn read_body_exact(&mut self, buf: &mut [u8]) -> Result<(), CacheError> {
        let next = self
            .total_read
            .checked_add(buf.len())
            .ok_or(CacheError::LimitExceeded)?;
        if next > self.max_file_bytes.0 {
            return Err(CacheError::LimitExceeded);
        }
        match self.inner.read_exact(buf) {
            Ok(()) => {
                self.total_read = next;
                self.hasher.update(buf);
                Ok(())
            }
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => Err(CacheError::Corrupt),
            Err(_) => Err(CacheError::ReadIo),
        }
    }

    /// Validate header prefix + fingerprint and return the entry count bounded by `limits`.
    fn read_header_entry_count(
        &mut self,
        fingerprint: CacheProgramDigest,
        limits: CacheLimits,
    ) -> Result<SpilledRecordCount, CacheError> {
        let mut header = [0_u8; 48];
        self.read_body_exact(&mut header)?;
        if header.get(..8_usize) != Some(HEADER_PREFIX.as_slice())
            || header.get(8_usize..40_usize) != Some(fingerprint.0.as_slice())
        {
            return Err(CacheError::Corrupt);
        }
        let Some(count_slice) = header.get(40_usize..48_usize) else {
            return Err(CacheError::Corrupt);
        };
        let count_bytes: [u8; 8] = match count_slice.try_into() {
            Ok(arr) => arr,
            Err(_) => return Err(CacheError::Corrupt),
        };
        let count = map_err(
            usize::try_from(u64::from_le_bytes(count_bytes)),
            CacheError::LimitExceeded,
        )?;
        if count > limits.entries.0 {
            return Err(CacheError::LimitExceeded);
        }
        Ok(SpilledRecordCount(count))
    }

    /// Read one length-prefixed UTF-8 string bounded by `cap` bytes.
    fn read_utf8_str(&mut self, cap: CachePathByteCap) -> Result<Arc<str>, CacheError> {
        let mut len_buf = [0_u8; 4];
        self.read_body_exact(&mut len_buf)?;
        let len = map_err(
            usize::try_from(u32::from_le_bytes(len_buf)),
            CacheError::LimitExceeded,
        )?;
        if len > cap.0 {
            return Err(CacheError::LimitExceeded);
        }
        let mut scratch = std::mem::take(&mut self.str_scratch);
        scratch.resize(len, 0_u8);
        let parsed = match self.read_body_exact(&mut scratch) {
            Ok(()) => map_err(std::str::from_utf8(&scratch), CacheError::Corrupt).map(Arc::from),
            Err(err) => Err(err),
        };
        if scratch.capacity() > 4096_usize {
            scratch.clear();
            scratch.shrink_to(4096_usize);
        }
        self.str_scratch = scratch;
        parsed
    }

    /// Read fixed-size middle key fields (`source_len`, `source_sha256`, `executable`, `readable`).
    fn read_key_fixed_fields(&mut self) -> Result<KeyFixedFieldsSchema, CacheError> {
        let mut raw = [0_u8; 42];
        self.read_body_exact(&mut raw)?;
        let Some(len_slice) = raw.get(..8_usize) else {
            return Err(CacheError::Corrupt);
        };
        let len_bytes: [u8; 8] = match len_slice.try_into() {
            Ok(arr) => arr,
            Err(_) => return Err(CacheError::Corrupt),
        };
        let Some(sha_slice) = raw.get(8_usize..40_usize) else {
            return Err(CacheError::Corrupt);
        };
        let sha_bytes: [u8; 32] = match sha_slice.try_into() {
            Ok(arr) => arr,
            Err(_) => return Err(CacheError::Corrupt),
        };
        let exec_byte = *raw.get(40_usize).ok_or(CacheError::Corrupt)?;
        let read_byte = *raw.get(41_usize).ok_or(CacheError::Corrupt)?;
        let executable = Flag::try_from(FlagByteSchema(exec_byte)).map_err(map_wire_error)?;
        let readable = Flag::try_from(FlagByteSchema(read_byte)).map_err(map_wire_error)?;
        Ok(KeyFixedFieldsSchema {
            source_len: CacheByteCount(u64::from_le_bytes(len_bytes)),
            source_sha256: SourceSha256(sha_bytes),
            executable,
            readable,
        })
    }

    /// Read and validate one entry's acceptance tag and hit count.
    fn read_hits_header(
        &mut self,
        limits: CacheLimits,
    ) -> Result<EntryHitsHeaderSchema, CacheError> {
        let mut hdr = [0_u8; 5];
        self.read_body_exact(&mut hdr)?;
        let tag = hdr[0];
        if tag != TAG_REJECTED && tag != TAG_ACCEPTED {
            return Err(CacheError::Corrupt);
        }
        let hit_count_u32 = u32::from_le_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]);
        let hit_count = map_err(usize::try_from(hit_count_u32), CacheError::LimitExceeded)?;
        if hit_count > limits.hits_per_file.0 {
            return Err(CacheError::LimitExceeded);
        }
        let hits_offset = map_err(u64::try_from(self.total_read), CacheError::EncodingOverflow)?;
        Ok(EntryHitsHeaderSchema {
            tag: OutcomeTag(tag),
            hit_count: RecordCount(hit_count_u32),
            hits_offset: DiskOffset(hits_offset),
        })
    }

    /// Read and validate one entry's diagnostic count.
    fn read_diags_header(
        &mut self,
        limits: CacheLimits,
    ) -> Result<EntryDiagsHeaderSchema, CacheError> {
        let mut hdr = [0_u8; 4];
        self.read_body_exact(&mut hdr)?;
        let diag_count_u32 = u32::from_le_bytes(hdr);
        let diag_count = map_err(usize::try_from(diag_count_u32), CacheError::LimitExceeded)?;
        if diag_count > limits.hits_per_file.0 {
            return Err(CacheError::LimitExceeded);
        }
        let diags_offset = map_err(u64::try_from(self.total_read), CacheError::EncodingOverflow)?;
        Ok(EntryDiagsHeaderSchema {
            diag_count: RecordCount(diag_count_u32),
            diags_offset: DiskOffset(diags_offset),
        })
    }

    /// Stream-validate `count` encoded `DirectHit` records without heap allocation.
    fn validate_hits_stream(
        &mut self,
        count: RecordCount,
        domain: CacheDomainBounds,
        source_len: CacheByteCount,
    ) -> Result<(), CacheError> {
        let mut buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut remaining = map_err(usize::try_from(count.0), CacheError::LimitExceeded)?;
        while remaining > 0_usize {
            let batch = remaining.min(HIT_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(HIT_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            self.read_body_exact(slice)?;
            validate_hit_chunk(slice, domain, source_len)?;
            remaining = remaining.saturating_sub(batch);
        }
        Ok(())
    }

    /// Stream-validate `count` encoded diagnostic `ByteSpan` records without heap allocation.
    fn validate_diags_stream(
        &mut self,
        count: RecordCount,
        source_len: CacheByteCount,
    ) -> Result<(), CacheError> {
        let mut buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
        let mut remaining = map_err(usize::try_from(count.0), CacheError::LimitExceeded)?;
        while remaining > 0_usize {
            let batch = remaining.min(DIAG_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(DIAG_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            self.read_body_exact(slice)?;
            validate_diag_chunk(slice, source_len)?;
            remaining = remaining.saturating_sub(batch);
        }
        Ok(())
    }

    /// Verify the trailing 32-byte SHA-256 checksum and confirm exact EOF.
    fn verify_trailing_checksum(mut self) -> Result<(), CacheError> {
        let next = self
            .total_read
            .checked_add(CHECKSUM_BYTES)
            .ok_or(CacheError::LimitExceeded)?;
        if next > self.max_file_bytes.0 {
            return Err(CacheError::LimitExceeded);
        }
        let mut stored = [0_u8; CHECKSUM_BYTES];
        match self.inner.read_exact(&mut stored) {
            Ok(()) => self.total_read = next,
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => return Err(CacheError::Corrupt),
            Err(_) => return Err(CacheError::ReadIo),
        }
        let mut extra = [0_u8; 1];
        match self.inner.read(&mut extra) {
            Ok(0_usize) => {}
            Ok(_) if self.total_read >= self.max_file_bytes.0 => {
                return Err(CacheError::LimitExceeded);
            }
            Ok(_) => return Err(CacheError::Corrupt),
            Err(_) => return Err(CacheError::ReadIo),
        }
        let computed: [u8; 32] = self.hasher.finalize().into();
        if stored != computed {
            return Err(CacheError::Corrupt);
        }
        Ok(())
    }
}

/// Validate one encoded chunk of `DirectHit` wire records against `(domain, source_len)`.
pub(super) fn validate_hit_chunk(
    slice: &[u8],
    domain: CacheDomainBounds,
    source_len: CacheByteCount,
) -> Result<(), CacheError> {
    let (chunks, _) = slice.as_chunks::<HIT_BYTES>();
    for &raw in chunks {
        let hit = DirectHit::try_from(DirectHitSchema(raw)).map_err(map_wire_error)?;
        validate_hit(&hit, domain, source_len)?;
    }
    Ok(())
}

/// Validate one encoded chunk of `ByteSpan` wire records against `source_len`.
pub(super) fn validate_diag_chunk(
    slice: &[u8],
    source_len: CacheByteCount,
) -> Result<(), CacheError> {
    let (chunks, _) = slice.as_chunks::<DIAG_BYTES>();
    for &raw in chunks {
        let span = ByteSpan::try_from(DiagSpanSchema(raw)).map_err(map_wire_error)?;
        validate_span(span.start, span.end, source_len)?;
    }
    Ok(())
}

/// Stream-scan a packed `.ryocache` file into a validated `(CacheKey -> DiskEntryRef)` index.
pub(super) fn index_cache_file(
    file: &File,
    fingerprint: CacheProgramDigest,
    domain: CacheDomainBounds,
    limits: CacheLimits,
) -> Result<BTreeMap<CacheKey, DiskEntryRef>, CacheError> {
    let mut reader = HashingFileReaderSchema::new(file, limits.file_bytes);
    let count = reader.read_header_entry_count(fingerprint, limits)?;
    let mut map = BTreeMap::new();
    for _ in 0_usize..count.0 {
        let start_offset = reader.total_read;
        let path = reader.read_utf8_str(limits.path_bytes)?;
        let fixed = reader.read_key_fixed_fields()?;
        let module = reader.read_utf8_str(limits.path_bytes)?;
        let key = CacheKey {
            path: CacheEntryPath(path),
            source_len: fixed.source_len,
            source_sha256: fixed.source_sha256,
            executable: fixed.executable,
            readable: fixed.readable,
            module: CacheModuleId(module),
        };
        let hits_hdr = reader.read_hits_header(limits)?;
        reader.validate_hits_stream(hits_hdr.hit_count, domain, key.source_len)?;
        let diags_hdr = reader.read_diags_header(limits)?;
        reader.validate_diags_stream(diags_hdr.diag_count, key.source_len)?;
        let len = reader
            .total_read
            .checked_sub(start_offset)
            .ok_or(CacheError::Corrupt)?;
        let offset = map_err(u64::try_from(start_offset), CacheError::EncodingOverflow)?;
        let entry_ref = DiskEntryRef {
            offset: DiskOffset(offset),
            len: DiskByteLen(len),
            tag: hits_hdr.tag,
            hits_offset: hits_hdr.hits_offset,
            hit_count: hits_hdr.hit_count,
            diags_offset: diags_hdr.diags_offset,
            diag_count: diags_hdr.diag_count,
        };
        if map.insert(key, entry_ref).is_some() {
            return Err(CacheError::DuplicateKey);
        }
    }
    reader.verify_trailing_checksum()?;
    Ok(map)
}
