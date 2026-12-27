//! Streaming checksum-verifying decoder for packed `.ryocache` payloads.

use super::super::errors::CacheError;
use super::super::types::CacheIdentityDomain;
use super::{
    CHECKSUM_BYTES, CacheKey, CacheLimits, CachedOutcome, DIAG_BYTES, HIT_BYTES, TAG_ACCEPTED,
    TAG_REJECTED, map_err, validate_hit, validate_span,
};
use ryo_language::{ByteSpan, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use sha2::{Digest as _, Sha256};
use std::io::{ErrorKind, Read};
use std::sync::Arc;

/// Exact byte range of one raw encoded entry inside an on-disk `.ryocache` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RawEntrySpan {
    /// Byte offset from the start of the `.ryocache` file.
    pub(super) offset: u64,
    /// Exact encoded byte length of the entry (key + outcome).
    pub(super) len: usize,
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

    /// Decode one cached file entry and validate it against `(domain, limits)`.
    pub(super) fn read_entry(
        &mut self,
        path_scratch: &mut Vec<u8>,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<(CacheKey, CachedOutcome), CacheError> {
        let path_len = self.take_count(limits.path_bytes)?;
        path_scratch.resize(path_len, 0_u8);
        self.read_body_exact(path_scratch)?;
        let path: Arc<str> = Arc::from(map_err(
            std::str::from_utf8(path_scratch),
            CacheError::Corrupt,
        )?);
        if path_scratch.capacity() > 4096_usize {
            path_scratch.clear();
            path_scratch.shrink_to(4096_usize);
        }
        let source_len = u64::from_le_bytes(self.take_array::<8>()?);
        let source_sha256 = self.take_array::<32>()?;
        let [tag] = self.take_array::<1>()?;
        let hit_count = self.take_count(limits.hits_per_file)?;
        let mut hits_vec = Vec::with_capacity(hit_count.min(4096_usize));
        for _ in 0_usize..hit_count {
            let raw = self.take_array::<HIT_BYTES>()?;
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
            hits_vec.push(hit);
        }
        let diag_count = self.take_count(limits.hits_per_file)?;
        let mut diag_vec = Vec::with_capacity(diag_count.min(1024_usize));
        for _ in 0_usize..diag_count {
            let raw = self.take_array::<DIAG_BYTES>()?;
            let start = Offset::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
            let end = Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]));
            validate_span(start, end, source_len)?;
            diag_vec.push(ByteSpan { start, end });
        }
        let (hits, diagnostics) = (Arc::from(hits_vec), Arc::from(diag_vec));
        let outcome = match tag {
            TAG_REJECTED => CachedOutcome::Rejected { hits, diagnostics },
            TAG_ACCEPTED => CachedOutcome::Accepted { hits, diagnostics },
            _ => return Err(CacheError::Corrupt),
        };
        Ok((
            CacheKey {
                path,
                source_len,
                source_sha256,
            },
            outcome,
        ))
    }

    /// Validate one encoded entry against `(domain, limits)` and return only its `(CacheKey, RawEntrySpan)`
    /// without allocating `DirectHit` or diagnostic vectors.
    pub(super) fn read_entry_index(
        &mut self,
        path_scratch: &mut Vec<u8>,
        domain: CacheIdentityDomain,
        limits: CacheLimits,
    ) -> Result<(CacheKey, RawEntrySpan), CacheError> {
        let start_offset = self.total_read;
        let path_len = self.take_count(limits.path_bytes)?;
        path_scratch.resize(path_len, 0_u8);
        self.read_body_exact(path_scratch)?;
        let path: Arc<str> = Arc::from(map_err(
            std::str::from_utf8(path_scratch),
            CacheError::Corrupt,
        )?);
        if path_scratch.capacity() > 4096_usize {
            path_scratch.clear();
            path_scratch.shrink_to(4096_usize);
        }
        let source_len = u64::from_le_bytes(self.take_array::<8>()?);
        let source_sha256 = self.take_array::<32>()?;
        let [tag] = self.take_array::<1>()?;
        if tag != TAG_REJECTED && tag != TAG_ACCEPTED {
            return Err(CacheError::Corrupt);
        }
        let hit_count = self.take_count(limits.hits_per_file)?;
        for _ in 0_usize..hit_count {
            let raw = self.take_array::<HIT_BYTES>()?;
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
        let diag_count = self.take_count(limits.hits_per_file)?;
        for _ in 0_usize..diag_count {
            let raw = self.take_array::<DIAG_BYTES>()?;
            let start = Offset::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
            let end = Offset::from(u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]));
            validate_span(start, end, source_len)?;
        }
        let len = self
            .total_read
            .checked_sub(start_offset)
            .ok_or(CacheError::Corrupt)?;
        let offset = map_err(u64::try_from(start_offset), CacheError::EncodingOverflow)?;
        Ok((
            CacheKey {
                path,
                source_len,
                source_sha256,
            },
            RawEntrySpan { offset, len },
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
