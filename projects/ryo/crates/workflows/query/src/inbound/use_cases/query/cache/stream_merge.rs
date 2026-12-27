//! Zero-decode streaming merge-flush for packed `.ryocache` files.
//!
//! Validates an existing on-disk `.ryocache` table on the fly without decoding unchanged
//! `DirectHit` / `ByteSpan` arrays into heap memory, then streams raw unchanged entry bytes
//! interleaved with new pending entries (both in-memory and spill-file-backed) in strict
//! `CacheKey` order into an atomic temp file.

use super::codec::HashingReader;
use super::disk::{DiskEntryRef, PendingOutcome, PendingSpillFile};
use super::{
    CACHE_MAGIC, CHECKSUM_BYTES, CacheKey, CacheLimits, HashingWriter, STREAM_BUFFER_BYTES,
    TMP_FILE_SEQ, encoded_entry_bytes_from_counts, map_err,
};
use crate::inbound::use_cases::query::cache_lock::remove_file_quiet;
use crate::inbound::use_cases::query::errors::CacheError;
use crate::inbound::use_cases::query::types::{CacheIdentityDomain, ProgramFingerprint};
use sha2::{Digest as _, Sha256};
use std::cmp::Ordering as CmpOrdering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, ErrorKind, Read as _, Seek as _, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::Ordering;

/// Stack chunk size used when raw-copying unchanged entries from the existing `.ryocache` file.
const RAW_COPY_CHUNK_BYTES: usize = 16 * 1024;

/// Optional reference to an active pending spill file without using bare `Option`.
pub(super) enum SpillSource<'a> {
    /// No pending entries were spilled to disk.
    Absent,
    /// One or more pending entries reside in this spill file.
    Active(&'a PendingSpillFile),
}

/// Open handle and validated raw byte index for an existing `.ryocache` file on disk.
struct ExistingCacheIndex {
    /// Open file descriptor positioned for raw entry copies during merge-flush.
    file: File,
    /// Ordered map from validated `CacheKey` to its raw encoded byte range in `file`.
    entries: BTreeMap<CacheKey, DiskEntryRef>,
}

/// Result of opening and scanning an existing `.ryocache` file on disk.
enum ExistingScan {
    /// No `.ryocache` file exists on disk yet.
    ColdMissing,
    /// Existing `.ryocache` file validated cleanly and indexed into raw byte spans.
    Indexed(ExistingCacheIndex),
}

/// Validate an existing `.ryocache` file on disk and return its open handle plus raw entry index.
fn index_existing_file(
    file: &Path,
    fingerprint: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<ExistingScan, CacheError> {
    let mut handle = match File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(ExistingScan::ColdMissing),
        Err(_) => return Err(CacheError::ReadIo),
    };
    if let Ok(meta) = handle.metadata() {
        match usize::try_from(meta.len()) {
            Ok(len) if len <= limits.file_bytes => {}
            Ok(_) | Err(_) => return Err(CacheError::LimitExceeded),
        }
    }
    let mut reader = HashingReader::new(
        BufReader::with_capacity(STREAM_BUFFER_BYTES, &mut handle),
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
    let mut index = BTreeMap::new();
    for _ in 0_usize..count {
        let (key, entry_ref) = reader.read_entry_index(domain, limits)?;
        if index.insert(key, entry_ref).is_some() {
            return Err(CacheError::DuplicateKey);
        }
    }
    reader.verify_trailing_checksum()?;
    Ok(ExistingScan::Indexed(ExistingCacheIndex {
        file: handle,
        entries: index,
    }))
}

/// Streaming merger interleaving raw unchanged on-disk entries with newly encoded pending entries.
struct StreamMerger<'a, W> {
    /// Open existing `.ryocache` source file positioned for raw entry reads.
    src: File,
    /// Fixed stack transfer buffer reused across raw entry copies.
    copy_buf: [u8; RAW_COPY_CHUNK_BYTES],
    /// Checksummed output writer enforcing the maximum serialized body byte cap.
    out: HashingWriter<W>,
    /// Optional spill backing for mega-hit pending updates.
    spill: SpillSource<'a>,
}

impl<'a, W> StreamMerger<'a, W>
where
    W: Write,
{
    /// Write a single pending `(CacheKey, PendingOutcome)` into `self.out`.
    fn write_pending(
        &mut self,
        key: &CacheKey,
        outcome: &PendingOutcome,
    ) -> Result<(), CacheError> {
        self.out.write_key(key)?;
        match outcome {
            PendingOutcome::InMemory(cached) => self.out.write_outcome(cached),
            PendingOutcome::Spilled(spilled) => match self.spill {
                SpillSource::Active(spill_file) => {
                    spill_file.copy_raw_outcome(*spilled, &mut self.out)
                }
                SpillSource::Absent => Err(CacheError::Corrupt),
            },
        }
    }

    /// Copy one raw encoded entry from `self.src` at `entry_ref` directly into `self.out`.
    fn copy_raw_entry(&mut self, entry_ref: DiskEntryRef) -> Result<(), CacheError> {
        let pos = map_err(
            self.src.seek(SeekFrom::Start(entry_ref.offset)),
            CacheError::ReadIo,
        )?;
        if pos != entry_ref.offset {
            return Err(CacheError::Corrupt);
        }
        let mut remaining = entry_ref.len;
        let chunks = remaining.div_ceil(self.copy_buf.len());
        for _ in 0_usize..chunks {
            let step = remaining.min(self.copy_buf.len());
            let slice = self.copy_buf.get_mut(..step).ok_or(CacheError::Corrupt)?;
            match self.src.read_exact(slice) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::UnexpectedEof => {
                    return Err(CacheError::Corrupt);
                }
                Err(_) => return Err(CacheError::ReadIo),
            }
            self.out.write_all(slice)?;
            remaining = remaining.saturating_sub(step);
        }
        Ok(())
    }

    /// Stream-merge `pending` entries with existing on-disk `.ryocache` entries into `sink`.
    fn run(
        src: File,
        existing: BTreeMap<CacheKey, DiskEntryRef>,
        pending: BTreeMap<CacheKey, PendingOutcome>,
        spill: SpillSource<'a>,
        fingerprint: ProgramFingerprint,
        limits: CacheLimits,
        sink: W,
    ) -> Result<(), CacheError> {
        let total_entries = existing
            .len()
            .checked_add(pending.len())
            .ok_or(CacheError::EncodingOverflow)?;
        if total_entries > limits.entries {
            return Err(CacheError::LimitExceeded);
        }
        let mut exact_bytes = CACHE_MAGIC.len() + 32_usize + 8_usize + CHECKSUM_BYTES;
        for entry_ref in existing.values() {
            exact_bytes = exact_bytes
                .checked_add(entry_ref.len)
                .ok_or(CacheError::EncodingOverflow)?;
        }
        for (key, outcome) in &pending {
            let (hit_count, diag_count) = outcome.counts();
            let entry_bytes = encoded_entry_bytes_from_counts(key, hit_count, diag_count, limits)?;
            exact_bytes = exact_bytes
                .checked_add(entry_bytes)
                .ok_or(CacheError::EncodingOverflow)?;
        }
        if exact_bytes > limits.file_bytes {
            return Err(CacheError::LimitExceeded);
        }

        let mut merger = Self {
            src,
            copy_buf: [0_u8; RAW_COPY_CHUNK_BYTES],
            out: HashingWriter {
                inner: sink,
                hasher: Sha256::new(),
                written: 0_usize,
                max_body_bytes: limits.file_bytes.saturating_sub(CHECKSUM_BYTES),
            },
            spill,
        };
        merger.out.write_all(CACHE_MAGIC)?;
        merger.out.write_all(fingerprint.as_bytes())?;
        let count = map_err(u64::try_from(total_entries), CacheError::EncodingOverflow)?;
        merger.out.write_all(&count.to_le_bytes())?;

        let mut left = existing.into_iter().peekable();
        let mut right = pending.into_iter().peekable();
        loop {
            match (left.peek(), right.peek()) {
                (Some((lk, _)), Some((rk, _))) => match lk.cmp(rk) {
                    CmpOrdering::Less => {
                        if let Some((_, entry_ref)) = left.next() {
                            merger.copy_raw_entry(entry_ref)?;
                        }
                    }
                    CmpOrdering::Greater => {
                        if let Some((key, outcome)) = right.next() {
                            merger.write_pending(&key, &outcome)?;
                        }
                    }
                    CmpOrdering::Equal => return Err(CacheError::DuplicateKey),
                },
                (Some(_), None) => {
                    if let Some((_, entry_ref)) = left.next() {
                        merger.copy_raw_entry(entry_ref)?;
                    }
                }
                (None, Some(_)) => {
                    if let Some((key, outcome)) = right.next() {
                        merger.write_pending(&key, &outcome)?;
                    }
                }
                (None, None) => break,
            }
        }
        merger.out.finish()
    }
}

/// Write a fresh packed `.ryocache` file atomically from `pending` (cold creation).
fn write_pending_atomic(
    dir: &Path,
    file: &Path,
    pending: &BTreeMap<CacheKey, PendingOutcome>,
    spill: &SpillSource<'_>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    if pending.len() > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = CACHE_MAGIC.len() + 32_usize + 8_usize + CHECKSUM_BYTES;
    for (key, outcome) in pending {
        let (hit_count, diag_count) = outcome.counts();
        let entry_bytes = encoded_entry_bytes_from_counts(key, hit_count, diag_count, limits)?;
        exact_bytes = exact_bytes
            .checked_add(entry_bytes)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }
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
    let mut out = HashingWriter {
        inner: buffered,
        hasher: Sha256::new(),
        written: 0_usize,
        max_body_bytes: limits.file_bytes.saturating_sub(CHECKSUM_BYTES),
    };
    let write_res = (|| -> Result<(), CacheError> {
        out.write_all(CACHE_MAGIC)?;
        out.write_all(fingerprint.as_bytes())?;
        let count = map_err(u64::try_from(pending.len()), CacheError::EncodingOverflow)?;
        out.write_all(&count.to_le_bytes())?;
        for (key, outcome) in pending {
            out.write_key(key)?;
            match outcome {
                PendingOutcome::InMemory(cached) => out.write_outcome(cached)?,
                PendingOutcome::Spilled(spilled) => match spill {
                    SpillSource::Active(spill_file) => {
                        spill_file.copy_raw_outcome(*spilled, &mut out)?;
                    }
                    SpillSource::Absent => return Err(CacheError::Corrupt),
                },
            }
        }
        out.finish()
    })();
    if let Err(err) = write_res {
        remove_file_quiet(&tmp);
        return Err(err);
    }
    if fs::rename(&tmp, file).is_err() {
        remove_file_quiet(&tmp);
        return Err(CacheError::WriteIo);
    }
    Ok(())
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

/// Atomically merge `pending` into `dir`/`file` without decoding unchanged on-disk hits into RAM.
pub(super) fn flush_streaming_merge(
    dir: &Path,
    file: &Path,
    pending: BTreeMap<CacheKey, PendingOutcome>,
    spill: SpillSource<'_>,
    fingerprint: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    let ExistingCacheIndex {
        file: src_file,
        entries: mut existing,
    } = match index_existing_file(file, fingerprint, domain, limits)? {
        ExistingScan::ColdMissing => {
            return write_pending_atomic(dir, file, &pending, &spill, fingerprint, limits);
        }
        ExistingScan::Indexed(indexed) => indexed,
    };

    let updated_paths: BTreeSet<&str> = pending.keys().map(|key| key.path.as_ref()).collect();
    existing.retain(|existing_key, _| {
        path_status(&updated_paths, existing_key.path.as_ref()) == PathStatus::Current
    });
    drop(updated_paths);

    let mut excess = existing
        .len()
        .saturating_add(pending.len())
        .saturating_sub(limits.entries);
    while excess > 0_usize && existing.pop_first().is_some() {
        excess = excess.saturating_sub(1_usize);
    }
    if excess > 0_usize {
        return Err(CacheError::LimitExceeded);
    }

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
    if let Err(err) = StreamMerger::run(
        src_file,
        existing,
        pending,
        spill,
        fingerprint,
        limits,
        buffered,
    ) {
        remove_file_quiet(&tmp);
        return Err(err);
    }
    if fs::rename(&tmp, file).is_err() {
        remove_file_quiet(&tmp);
        return Err(CacheError::WriteIo);
    }
    Ok(())
}
