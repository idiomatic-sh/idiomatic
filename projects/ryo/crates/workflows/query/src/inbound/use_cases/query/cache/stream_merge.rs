//! Zero-decode streaming merge-flush for packed `.ryocache` files.
//!
//! Validates an existing on-disk `.ryocache` table on the fly without decoding unchanged
//! `DirectHit` / `ByteSpan` arrays into heap memory, then streams raw unchanged entry bytes
//! interleaved with new pending entries in strict `CacheKey` order into an atomic temp file.

use super::codec::{HashingReader, RawEntrySpan};
use super::{
    CACHE_MAGIC, CHECKSUM_BYTES, CacheKey, CacheLimits, CachedOutcome, HashingWriter,
    STREAM_BUFFER_BYTES, TMP_FILE_SEQ, encoded_entry_bytes, map_err, write_table_atomic,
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

/// Open handle and validated raw byte index for an existing `.ryocache` file on disk.
struct ExistingCacheIndex {
    /// Open file descriptor positioned for raw entry copies during merge-flush.
    file: File,
    /// Ordered map from validated `CacheKey` to its raw encoded byte range in `file`.
    entries: BTreeMap<CacheKey, RawEntrySpan>,
}

/// Validate an existing `.ryocache` file on disk and return its open handle plus raw entry index.
fn index_existing_file(
    file: &Path,
    fingerprint: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<Option<ExistingCacheIndex>, CacheError> {
    let mut handle = match File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(CacheError::ReadIo),
    };
    if let Ok(meta) = handle.metadata()
        && usize::try_from(meta.len())
            .ok()
            .is_none_or(|len| len > limits.file_bytes)
    {
        return Err(CacheError::LimitExceeded);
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
    let mut path_scratch = Vec::with_capacity(256_usize);
    for _ in 0_usize..count {
        let (key, span) = reader.read_entry_index(&mut path_scratch, domain, limits)?;
        if index.insert(key, span).is_some() {
            return Err(CacheError::DuplicateKey);
        }
    }
    reader.verify_trailing_checksum()?;
    Ok(Some(ExistingCacheIndex {
        file: handle,
        entries: index,
    }))
}

/// Copy one raw encoded entry from `src` at `span` directly into `out` without allocating hit vecs.
fn copy_raw_entry<W>(
    src: &mut File,
    span: RawEntrySpan,
    copy_buf: &mut [u8; RAW_COPY_CHUNK_BYTES],
    out: &mut HashingWriter<W>,
) -> Result<(), CacheError>
where
    W: Write,
{
    let pos = map_err(src.seek(SeekFrom::Start(span.offset)), CacheError::ReadIo)?;
    if pos != span.offset {
        return Err(CacheError::Corrupt);
    }
    let mut remaining = span.len;
    while remaining > 0_usize {
        let step = remaining.min(copy_buf.len());
        let slice = copy_buf.get_mut(..step).ok_or(CacheError::Corrupt)?;
        match src.read_exact(slice) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => return Err(CacheError::Corrupt),
            Err(_) => return Err(CacheError::ReadIo),
        }
        out.write_all(slice)?;
        remaining = remaining.saturating_sub(step);
    }
    Ok(())
}

/// Write a single pending `(CacheKey, CachedOutcome)` entry into `out`.
fn write_pending_entry<W>(
    key: &CacheKey,
    outcome: &CachedOutcome,
    out: &mut HashingWriter<W>,
) -> Result<(), CacheError>
where
    W: Write,
{
    out.write_u32_len(key.path.len())?;
    out.write_all(key.path.as_bytes())?;
    out.write_all(&key.source_len.to_le_bytes())?;
    out.write_all(&key.source_sha256)?;
    out.write_outcome(outcome)
}

/// Stream-merge `pending` entries with any existing on-disk `.ryocache` entries into `sink`.
fn stream_merged_entries<W>(
    src: &mut File,
    existing: BTreeMap<CacheKey, RawEntrySpan>,
    pending: BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    limits: CacheLimits,
    sink: W,
) -> Result<(), CacheError>
where
    W: Write,
{
    let total_entries = existing
        .len()
        .checked_add(pending.len())
        .ok_or(CacheError::EncodingOverflow)?;
    if total_entries > limits.entries {
        return Err(CacheError::LimitExceeded);
    }
    let mut exact_bytes = CACHE_MAGIC.len() + 32_usize + 8_usize + CHECKSUM_BYTES;
    for span in existing.values() {
        exact_bytes = exact_bytes
            .checked_add(span.len)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    for (key, outcome) in &pending {
        let entry_bytes = encoded_entry_bytes(key, outcome, limits)?;
        exact_bytes = exact_bytes
            .checked_add(entry_bytes)
            .ok_or(CacheError::EncodingOverflow)?;
    }
    if exact_bytes > limits.file_bytes {
        return Err(CacheError::LimitExceeded);
    }

    let mut out = HashingWriter {
        inner: sink,
        hasher: Sha256::new(),
        written: 0_usize,
        max_body_bytes: limits.file_bytes.saturating_sub(CHECKSUM_BYTES),
    };
    out.write_all(CACHE_MAGIC)?;
    out.write_all(fingerprint.as_bytes())?;
    let count = map_err(u64::try_from(total_entries), CacheError::EncodingOverflow)?;
    out.write_all(&count.to_le_bytes())?;

    let mut copy_buf = [0_u8; RAW_COPY_CHUNK_BYTES];
    let mut left = existing.into_iter().peekable();
    let mut right = pending.into_iter().peekable();
    loop {
        match (left.peek(), right.peek()) {
            (Some((lk, _)), Some((rk, _))) => match lk.cmp(rk) {
                CmpOrdering::Less => {
                    if let Some((_, span)) = left.next() {
                        copy_raw_entry(src, span, &mut copy_buf, &mut out)?;
                    }
                }
                CmpOrdering::Greater => {
                    if let Some((key, outcome)) = right.next() {
                        write_pending_entry(&key, &outcome, &mut out)?;
                    }
                }
                CmpOrdering::Equal => return Err(CacheError::DuplicateKey),
            },
            (Some(_), None) => {
                if let Some((_, span)) = left.next() {
                    copy_raw_entry(src, span, &mut copy_buf, &mut out)?;
                }
            }
            (None, Some(_)) => {
                if let Some((key, outcome)) = right.next() {
                    write_pending_entry(&key, &outcome, &mut out)?;
                }
            }
            (None, None) => break,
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
    pending: BTreeMap<CacheKey, CachedOutcome>,
    fingerprint: ProgramFingerprint,
    domain: CacheIdentityDomain,
    limits: CacheLimits,
) -> Result<(), CacheError> {
    let Some(ExistingCacheIndex {
        file: mut src_file,
        entries: mut existing,
    }) = index_existing_file(file, fingerprint, domain, limits)?
    else {
        return write_table_atomic(dir, file, &pending, fingerprint, limits);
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
    if let Err(err) = stream_merged_entries(
        &mut src_file,
        existing,
        pending,
        fingerprint,
        limits,
        buffered,
    ) {
        remove_file_quiet(&tmp);
        return Err(err);
    }
    drop(src_file);
    if fs::rename(&tmp, file).is_err() {
        remove_file_quiet(&tmp);
        return Err(CacheError::WriteIo);
    }
    Ok(())
}
