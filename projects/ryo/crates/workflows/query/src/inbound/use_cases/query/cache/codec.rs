//! Streaming checksum-verifying decoder and lazy index scanner for packed `.ryocache` payloads.

use super::super::errors::CacheError;
use super::super::types::CacheIdentityDomain;
#[cfg(test)]
use super::super::types::ProgramFingerprint;
#[cfg(test)]
use super::CACHE_MAGIC;
use super::CachedOutcome;
use super::disk::{DiskEntryRef, HIT_CHUNK_COUNT};
use super::{
    CHECKSUM_BYTES, CacheKey, CacheLimits, DIAG_BYTES, FIXED_ENTRY_HEADER_BYTES, HIT_BYTES,
    TAG_ACCEPTED, TAG_REJECTED, map_err, validate_hit, validate_span,
};
#[cfg(test)]
use ryo_language::ByteSpan;
use ryo_language::{Flag, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use sha2::{Digest as _, Sha256};
#[cfg(test)]
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;

/// Number of diagnostic spans read per fixed stack buffer chunk during index scanning.
const DIAG_CHUNK_COUNT: usize = 512;

/// Validate a stack-buffered chunk of encoded `DirectHit` records.
fn validate_hit_chunk(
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
    }
    Ok(())
}

/// Validate a stack-buffered chunk of encoded `ByteSpan` diagnostic records.
fn validate_diag_chunk(slice: &[u8], source_len: u64) -> Result<(), CacheError> {
    let (chunks, _) = slice.as_chunks::<DIAG_BYTES>();
    for raw in chunks {
        let start = Offset::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
        let end = Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]));
        validate_span(start, end, source_len)?;
    }
    Ok(())
}

/// Decode one wire boolean byte into [`Flag`], rejecting any value other than `0` or `1`.
#[inline]
const fn decode_flag(byte: u8) -> Result<Flag, CacheError> {
    match byte {
        0_u8 => Ok(Flag::Lowered),
        1_u8 => Ok(Flag::Raised),
        _ => Err(CacheError::Corrupt),
    }
}

/// Streaming reader folding payload body bytes into `Sha256` while enforcing `max_file_bytes`.
pub(super) struct HashingReader<R> {
    /// Underlying buffered byte stream.
    inner: R,
    /// Running SHA-256 digest over all payload body bytes read so far.
    hasher: Sha256,
    /// Total bytes consumed from `inner` so far.
    total_read: usize,
    /// Hard maximum file size permitted including the trailing checksum.
    max_file_bytes: usize,
    /// Reusable scratch buffer for length-prefixed UTF-8 strings (`path` / `module`).
    str_scratch: Vec<u8>,
}

impl<R> HashingReader<R>
where
    R: Read,
{
    /// Create a streaming reader capped at `max_file_bytes`.
    pub(super) fn new(inner: R, max_file_bytes: usize) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            total_read: 0_usize,
            max_file_bytes,
            str_scratch: Vec::with_capacity(256_usize),
        }
    }

    /// Read exact body bytes into `buf`, hashing them and enforcing `max_file_bytes`.
    pub(super) fn read_body_exact(&mut self, buf: &mut [u8]) -> Result<(), CacheError> {
        let next = self
            .total_read
            .checked_add(buf.len())
            .ok_or(CacheError::LimitExceeded)?;
        if next > self.max_file_bytes {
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

    /// Read a fixed-size body byte array of length `N`.
    pub(super) fn take_array<const N: usize>(&mut self) -> Result<[u8; N], CacheError> {
        let mut arr = [0_u8; N];
        self.read_body_exact(&mut arr)?;
        Ok(arr)
    }

    /// Read one little-endian `u32`.
    pub(super) fn take_u32(&mut self) -> Result<u32, CacheError> {
        Ok(u32::from_le_bytes(self.take_array::<4>()?))
    }

    /// Read a little-endian `u32` count as `usize` and enforce `<= cap`.
    pub(super) fn take_count(&mut self, cap: usize) -> Result<usize, CacheError> {
        let count = map_err(usize::try_from(self.take_u32()?), CacheError::LimitExceeded)?;
        if count > cap {
            return Err(CacheError::LimitExceeded);
        }
        Ok(count)
    }

    /// Read one length-prefixed UTF-8 string bounded by `cap` bytes.
    fn take_str(&mut self, cap: usize) -> Result<Arc<str>, CacheError> {
        let len = self.take_count(cap)?;
        let mut scratch = std::mem::take(&mut self.str_scratch);
        scratch.resize(len, 0_u8);
        let read_res = self.read_body_exact(&mut scratch);
        let parsed = match read_res {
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

    /// Read one v4 [`CacheKey`] including file context metadata (`executable`, `readable`, `module`).
    fn take_key(&mut self, limits: CacheLimits) -> Result<CacheKey, CacheError> {
        let path = self.take_str(limits.path_bytes)?;
        let source_len = u64::from_le_bytes(self.take_array::<8>()?);
        let source_sha256 = self.take_array::<32>()?;
        let [exec_byte, read_byte] = self.take_array::<2>()?;
        let executable = decode_flag(exec_byte)?;
        let readable = decode_flag(read_byte)?;
        let module = self.take_str(limits.path_bytes)?;
        Ok(CacheKey {
            path,
            source_len,
            source_sha256,
            executable,
            readable,
            module,
        })
    }

    /// Decode one cached file entry into memory and validate it against `(domain, limits)`.
    #[cfg(test)]
    pub(super) fn read_entry(
        &mut self,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<(CacheKey, CachedOutcome), CacheError> {
        let key = self.take_key(limits)?;
        let [tag] = self.take_array::<1>()?;
        let hit_count = self.take_count(limits.hits_per_file)?;
        let mut hits_vec = Vec::with_capacity(hit_count.min(4096_usize));
        let mut hit_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut remaining_hits = hit_count;
        while remaining_hits > 0_usize {
            let batch = remaining_hits.min(HIT_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(HIT_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = hit_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            self.read_body_exact(slice)?;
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
                validate_hit(&hit, domain, key.source_len)?;
                hits_vec.push(hit);
            }
            remaining_hits = remaining_hits.saturating_sub(batch);
        }
        let diag_count = self.take_count(limits.hits_per_file)?;
        let mut diag_vec = Vec::with_capacity(diag_count.min(1024_usize));
        let mut diag_buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
        let mut remaining_diags = diag_count;
        while remaining_diags > 0_usize {
            let batch = remaining_diags.min(DIAG_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(DIAG_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = diag_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            self.read_body_exact(slice)?;
            let (chunks, _) = slice.as_chunks::<DIAG_BYTES>();
            for raw in chunks {
                let start = Offset::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
                let end = Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]));
                validate_span(start, end, key.source_len)?;
                diag_vec.push(ByteSpan { start, end });
            }
            remaining_diags = remaining_diags.saturating_sub(batch);
        }
        let (hits, diagnostics) = (Arc::from(hits_vec), Arc::from(diag_vec));
        let outcome = match tag {
            TAG_REJECTED => CachedOutcome::Rejected { hits, diagnostics },
            TAG_ACCEPTED => CachedOutcome::Accepted { hits, diagnostics },
            _ => return Err(CacheError::Corrupt),
        };
        Ok((key, outcome))
    }

    /// Validate one encoded entry against `(domain, limits)` using fixed stack chunk buffers and
    /// return ONLY its lightweight `(CacheKey, DiskEntryRef)` with zero hit/diagnostic heap allocations.
    pub(super) fn read_entry_index(
        &mut self,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<(CacheKey, DiskEntryRef), CacheError> {
        let start_offset = self.total_read;
        let key = self.take_key(limits)?;
        let [tag] = self.take_array::<1>()?;
        if tag != TAG_REJECTED && tag != TAG_ACCEPTED {
            return Err(CacheError::Corrupt);
        }
        let hit_count_u32 = self.take_u32()?;
        let hit_count = map_err(usize::try_from(hit_count_u32), CacheError::LimitExceeded)?;
        if hit_count > limits.hits_per_file {
            return Err(CacheError::LimitExceeded);
        }
        let hits_offset = map_err(u64::try_from(self.total_read), CacheError::EncodingOverflow)?;
        let mut hit_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut remaining_hits = hit_count;
        while remaining_hits > 0_usize {
            let batch = remaining_hits.min(HIT_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(HIT_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = hit_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            self.read_body_exact(slice)?;
            validate_hit_chunk(slice, domain, key.source_len)?;
            remaining_hits = remaining_hits.saturating_sub(batch);
        }

        let diag_count_u32 = self.take_u32()?;
        let diag_count = map_err(usize::try_from(diag_count_u32), CacheError::LimitExceeded)?;
        if diag_count > limits.hits_per_file {
            return Err(CacheError::LimitExceeded);
        }
        let diags_offset = map_err(u64::try_from(self.total_read), CacheError::EncodingOverflow)?;
        let mut diag_buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
        let mut remaining_diags = diag_count;
        while remaining_diags > 0_usize {
            let batch = remaining_diags.min(DIAG_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(DIAG_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = diag_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            self.read_body_exact(slice)?;
            validate_diag_chunk(slice, key.source_len)?;
            remaining_diags = remaining_diags.saturating_sub(batch);
        }

        let len = self
            .total_read
            .checked_sub(start_offset)
            .ok_or(CacheError::Corrupt)?;
        let offset = map_err(u64::try_from(start_offset), CacheError::EncodingOverflow)?;
        Ok((
            key,
            DiskEntryRef {
                offset,
                len,
                tag,
                hits_offset,
                hit_count: hit_count_u32,
                diags_offset,
                diag_count: diag_count_u32,
            },
        ))
    }

    /// Verify the trailing 32-byte SHA-256 checksum and confirm exact EOF.
    pub(super) fn verify_trailing_checksum(mut self) -> Result<(), CacheError> {
        let next = self
            .total_read
            .checked_add(CHECKSUM_BYTES)
            .ok_or(CacheError::LimitExceeded)?;
        if next > self.max_file_bytes {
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
            Ok(_) if self.total_read >= self.max_file_bytes => {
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

/// Validate exact serialized byte size of one entry from its key and `(hit_count, diag_count)`.
pub(super) fn encoded_entry_bytes_from_counts(
    key: &CacheKey,
    hit_count: usize,
    diag_count: usize,
    limits: CacheLimits,
) -> Result<usize, CacheError> {
    if key.path.len() > limits.path_bytes || key.module.len() > limits.path_bytes {
        return Err(CacheError::LimitExceeded);
    }
    if hit_count > limits.hits_per_file || diag_count > limits.hits_per_file {
        return Err(CacheError::LimitExceeded);
    }
    FIXED_ENTRY_HEADER_BYTES
        .checked_add(key.path.len())
        .and_then(|val| val.checked_add(key.module.len()))
        .and_then(|val| val.checked_add(hit_count.checked_mul(HIT_BYTES)?))
        .and_then(|val| val.checked_add(diag_count.checked_mul(DIAG_BYTES)?))
        .ok_or(CacheError::EncodingOverflow)
}

/// Streaming writer folding all body bytes into a running `Sha256` while enforcing a byte cap.
pub(super) struct HashingWriter<W> {
    /// Underlying output sink (typically `BufWriter<File>`).
    pub(super) inner: W,
    /// Running SHA-256 digest covering all payload body bytes written so far.
    pub(super) hasher: Sha256,
    /// Total body bytes written so far.
    pub(super) written: usize,
    /// Maximum body bytes permitted before the trailing 32-byte checksum.
    pub(super) max_body_bytes: usize,
}

impl<W> HashingWriter<W>
where
    W: Write,
{
    /// Write `bytes` to `inner` while folding them into the running SHA-256 digest.
    pub(super) fn write_all(&mut self, bytes: &[u8]) -> Result<(), CacheError> {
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
    pub(super) fn write_u32_len(&mut self, len: usize) -> Result<(), CacheError> {
        self.write_all(&map_err(u32::try_from(len), CacheError::EncodingOverflow)?.to_le_bytes())
    }

    /// Write one v4 [`CacheKey`] including file context metadata.
    pub(super) fn write_key(&mut self, key: &CacheKey) -> Result<(), CacheError> {
        self.write_u32_len(key.path.len())?;
        self.write_all(key.path.as_bytes())?;
        self.write_all(&key.source_len.to_le_bytes())?;
        self.write_all(&key.source_sha256)?;
        let exec_byte = match key.executable {
            Flag::Lowered => 0_u8,
            Flag::Raised => 1_u8,
        };
        let read_byte = match key.readable {
            Flag::Lowered => 0_u8,
            Flag::Raised => 1_u8,
        };
        self.write_all(&[exec_byte, read_byte])?;
        self.write_u32_len(key.module.len())?;
        self.write_all(key.module.as_bytes())
    }

    /// Stream little-endian encoded `DirectHit` and diagnostic `ByteSpan` records.
    pub(super) fn write_outcome(&mut self, outcome: &CachedOutcome) -> Result<(), CacheError> {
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
    pub(super) fn finish(mut self) -> Result<(), CacheError> {
        let checksum: [u8; 32] = self.hasher.finalize().into();
        let res = self
            .inner
            .write_all(&checksum)
            .and_then(|()| self.inner.flush());
        map_err(res, CacheError::WriteIo)
    }
}

/// Decode and strictly validate an in-memory packed v4 `.ryocache` slice for unit tests.
#[cfg(test)]
pub(in super::super) fn decode_table(
    raw: &[u8],
    expected_fp: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<BTreeMap<CacheKey, CachedOutcome>, CacheError> {
    if raw.len() > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    let mut reader = HashingReader::new(raw, limits.file_bytes);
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
    for _ in 0_usize..count {
        let (key, outcome) = reader.read_entry(domain, limits)?;
        if entries.insert(key, outcome).is_some() {
            return Err(CacheError::DuplicateKey);
        }
    }
    reader.verify_trailing_checksum()?;
    Ok(entries)
}

/// Encode `entries` into an in-memory packed v4 `.ryocache` buffer for unit tests.
#[cfg(test)]
pub(in super::super) fn encode_table(
    entries: &BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
) -> Result<Vec<u8>, CacheError> {
    if entries.len() > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = CACHE_MAGIC.len() + 32_usize + 8_usize + CHECKSUM_BYTES;
    for (key, outcome) in entries {
        let (_, hits, diagnostics) = outcome.parts();
        let entry_bytes =
            encoded_entry_bytes_from_counts(key, hits.len(), diagnostics.len(), limits)?;
        exact_bytes = exact_bytes
            .checked_add(entry_bytes)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
    let mut buf = Vec::new();
    let mut out = HashingWriter {
        inner: &mut buf,
        hasher: Sha256::new(),
        written: 0_usize,
        max_body_bytes: limits.file_bytes.saturating_sub(CHECKSUM_BYTES),
    };
    out.write_all(CACHE_MAGIC)?;
    out.write_all(fingerprint.as_bytes())?;
    let count = map_err(u64::try_from(entries.len()), CacheError::EncodingOverflow)?;
    out.write_all(&count.to_le_bytes())?;
    for (key, outcome) in entries {
        out.write_key(key)?;
        out.write_outcome(outcome)?;
    }
    out.finish()?;
    Ok(buf)
}
