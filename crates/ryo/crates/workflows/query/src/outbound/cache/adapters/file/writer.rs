//! Disk I/O, atomic persistence, build identification, and key/record framing for the file cache.

use super::constants::{
    CACHE_DIR_NOT_DIRECTORY_MESSAGE, CACHE_SUBDIR, FINDINGS_FILE, NOT_A_DIRECTORY_MESSAGE,
};
use super::schemas::{CacheFileBytesSchema, decode_file_schema, encode_file_schema};
use super::types::WriteOutcome;
#[cfg(test)]
use crate::outbound::cache::constants::KEPT_KEY_BYTES;
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, CachePoint, Kept,
};
#[cfg(test)]
use crate::outbound::cache::types::{
    KeptKey, KeptRecord, KeyField, KeyWriter, RecordBytes, RecordNumber, RecordOffset,
    RecordReader, RecordTag, RecordTruncated, RecordWriter,
};
use instrumentation::{Instruments, PointName};
use object::Object as _;
use std::fs::{File, create_dir_all, metadata, read};
use std::io::{ErrorKind, Write as _};
use std::path::PathBuf;
use tempfile::NamedTempFile;

/// Resolves the build identity once from `build`, inspecting the running executable if requested.
///
/// # Errors
///
/// Returns [`CacheError::Unidentified`] when the running executable cannot be found or read, or
/// when `build` carries an explicit [`CacheBuild::Unavailable`] failure.
pub(super) fn resolve_build(build: &CacheBuild) -> Result<BuildIdentity, CacheError> {
    match build {
        CacheBuild::Running => running_build(),
        CacheBuild::Explicit(identity) => Ok(identity.clone()),
        CacheBuild::Unavailable(reason) => Err(CacheError::Unidentified {
            reason: reason.clone(),
        }),
    }
}

/// Identifies the running executable via its ELF/Mach-O build id, falling back to its full digest.
///
/// # Errors
///
/// Returns [`CacheError::Unidentified`] when the executable path or bytes cannot be read.
pub(super) fn running_build() -> Result<BuildIdentity, CacheError> {
    let exe_path = std::env::current_exe().map_err(|err| CacheError::Unidentified {
        reason: CacheFailure::from(err.to_string()),
    })?;
    let exe_bytes = read(&exe_path).map_err(|err| CacheError::Unidentified {
        reason: CacheFailure::from(err.to_string()),
    })?;
    let digest = object::File::parse(exe_bytes.as_slice())
        .ok()
        .and_then(|parsed| parsed.build_id().ok().flatten())
        .map_or_else(|| blake3::hash(&exe_bytes), blake3::hash);
    Ok(BuildIdentity::from(digest.to_hex().to_string()))
}

/// Reads and decodes `.ryo_cache/findings.bin` inside `directory` under `build`.
///
/// Missing, corrupt, or other-build files answer an empty [`Kept`]. Unusable directories return
/// [`CacheError::Unreadable`].
///
/// # Errors
///
/// Returns [`CacheError::Unreadable`] if `directory` or `.ryo_cache` is not a directory or if an
/// I/O error other than `NotFound` occurs while reading the findings file.
pub(super) fn read_file_store<I>(
    directory: &CacheDirectory,
    build: &BuildIdentity,
    instruments: &I,
) -> Result<Kept, CacheError>
where
    I: Instruments,
{
    validate_directory_readable(directory)?;
    let findings_path = findings_file_path(directory);

    let io_start = instruments.enter(PointName::from(CachePoint::ReadIo));
    let raw_result = read(&findings_path);
    instruments.leave(io_start, &[]);

    let raw_bytes = match raw_result {
        Ok(bytes) => CacheFileBytesSchema(bytes),
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Kept::default()),
        Err(err) => {
            return Err(CacheError::Unreadable {
                directory: directory.clone(),
                reason: CacheFailure::from(err.to_string()),
            });
        }
    };

    let decode_start = instruments.enter(PointName::from(CachePoint::ReadDecode));
    let decoded = decode_file_schema(&raw_bytes, build)
        .and_then(Kept::try_from)
        .unwrap_or_default();
    instruments.leave(decode_start, &[]);
    Ok(decoded)
}

/// Merges `updates` into any valid on-disk snapshot and atomically replaces `.ryo_cache/findings.bin`.
///
/// If the encoded bytes match the existing file byte for byte, no write is performed.
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] when creating `.ryo_cache`, writing or syncing the temporary
/// file, persisting it into place, or syncing `.ryo_cache` fails.
pub(super) fn write_file_store<I>(
    directory: &CacheDirectory,
    build: &BuildIdentity,
    updates: &Kept,
    instruments: &I,
) -> Result<WriteOutcome, CacheError>
where
    I: Instruments,
{
    let cache_dir = cache_dir_path(directory);
    create_dir_all(&cache_dir).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })?;

    let findings_path = findings_file_path(directory);
    let existing_raw = read(&findings_path).ok().map(CacheFileBytesSchema);
    let mut merged = existing_raw
        .as_ref()
        .and_then(|bytes| decode_file_schema(bytes, build).ok())
        .and_then(|schema| Kept::try_from(schema).ok())
        .unwrap_or_default();
    merge_kept(&mut merged, updates);

    let encode_start = instruments.enter(PointName::from(CachePoint::KeepEncode));
    let encoded = encode_file_schema(build, &merged);
    instruments.leave(encode_start, &[]);

    if existing_raw.as_ref() == Some(&encoded) {
        return Ok(WriteOutcome::Unchanged);
    }

    let io_start = instruments.enter(PointName::from(CachePoint::KeepIo));
    let write_result = persist_atomic(directory, &cache_dir, &findings_path, &encoded);
    instruments.leave(io_start, &[]);
    write_result?;
    Ok(WriteOutcome::Written)
}

/// Appends one length-prefixed field into `writer`.
#[cfg(test)]
pub(super) fn write_key_field(writer: &mut KeyWriter, field: KeyField<'_>) {
    let length = u64::try_from(field.0.len()).unwrap_or(u64::MAX);
    writer.0.extend_from_slice(&length.to_le_bytes());
    writer.0.extend_from_slice(field.0);
}

/// Hashes all framed fields in `writer` with `blake3` and returns the 16-byte [`KeptKey`].
#[cfg(test)]
#[must_use = "use the computed 16-byte KeptKey digest"]
pub(super) fn finish_key(writer: &KeyWriter) -> KeptKey {
    let digest = blake3::hash(&writer.0);
    let mut key = [0_u8; KEPT_KEY_BYTES];
    if let Some(prefix) = digest.as_bytes().get(..KEPT_KEY_BYTES) {
        key.copy_from_slice(prefix);
    }
    KeptKey(key)
}

/// Appends an 8-byte little-endian [`RecordNumber`] to `writer`.
#[cfg(test)]
pub(super) fn write_record_number(writer: &mut RecordWriter, number: RecordNumber) {
    writer.0.extend_from_slice(&number.0.to_le_bytes());
}

/// Appends a single [`RecordTag`] discriminant byte to `writer`.
#[cfg(test)]
pub(super) fn write_record_tag(writer: &mut RecordWriter, tag: RecordTag) {
    writer.0.push(tag.0);
}

/// Appends a length-prefixed byte slice to `writer`.
#[cfg(test)]
pub(super) fn write_record_bytes(writer: &mut RecordWriter, bytes: RecordBytes<'_>) {
    let length = u64::try_from(bytes.0.len()).unwrap_or(u64::MAX);
    writer.0.extend_from_slice(&length.to_le_bytes());
    writer.0.extend_from_slice(bytes.0);
}

/// Finalizes `writer` into an owned [`KeptRecord`].
#[cfg(test)]
#[must_use = "use the finalized KeptRecord bytes"]
pub(super) fn finish_record(writer: RecordWriter) -> KeptRecord {
    KeptRecord::from(writer.0)
}

/// Reads one [`RecordTag`] byte from `reader`.
#[cfg(test)]
pub(super) fn read_record_tag(reader: &mut RecordReader<'_>) -> Result<RecordTag, RecordTruncated> {
    let Some(&byte) = reader.bytes.0.get(reader.offset.0) else {
        return Err(RecordTruncated);
    };
    reader.offset = RecordOffset(reader.offset.0 + 1_usize);
    Ok(RecordTag(byte))
}

/// Reads an 8-byte little-endian [`RecordNumber`] from `reader`.
#[cfg(test)]
pub(super) fn read_record_number(
    reader: &mut RecordReader<'_>,
) -> Result<RecordNumber, RecordTruncated> {
    let end = reader
        .offset
        .0
        .checked_add(8_usize)
        .ok_or(RecordTruncated)?;
    let slice = reader
        .bytes
        .0
        .get(reader.offset.0..end)
        .ok_or(RecordTruncated)?;
    let array: [u8; 8] = slice.try_into().map_err(|_err| RecordTruncated)?;
    reader.offset = RecordOffset(end);
    Ok(RecordNumber(u64::from_le_bytes(array)))
}

/// Reads a length-prefixed [`RecordBytes`] slice in place from `reader`.
#[cfg(test)]
pub(super) fn read_record_bytes<'r>(
    reader: &mut RecordReader<'r>,
) -> Result<RecordBytes<'r>, RecordTruncated> {
    let length = usize::try_from(read_record_number(reader)?.0).map_err(|_err| RecordTruncated)?;
    let end = reader.offset.0.checked_add(length).ok_or(RecordTruncated)?;
    let slice = reader
        .bytes
        .0
        .get(reader.offset.0..end)
        .ok_or(RecordTruncated)?;
    reader.offset = RecordOffset(end);
    Ok(RecordBytes(slice))
}

/// Merges `updates` into `target` in order, moving updated keys to most recent and capping at 8.
fn merge_kept(target: &mut Kept, updates: &Kept) {
    for entry in &updates.scopes {
        target.scopes.retain(|existing| existing.key != entry.key);
        target.scopes.push(entry.clone());
    }
    if target.scopes.len() > MAX_KEPT_SCOPES {
        let excess = target.scopes.len() - MAX_KEPT_SCOPES;
        let _drained = target.scopes.drain(..excess);
    }
}

/// Validates that `directory` and `.ryo_cache` (when present) are directories, not regular files.
fn validate_directory_readable(directory: &CacheDirectory) -> Result<(), CacheError> {
    match metadata(&directory.0) {
        Ok(meta) if !meta.is_dir() => {
            return Err(CacheError::Unreadable {
                directory: directory.clone(),
                reason: CacheFailure::from(NOT_A_DIRECTORY_MESSAGE),
            });
        }
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(CacheError::Unreadable {
                directory: directory.clone(),
                reason: CacheFailure::from(err.to_string()),
            });
        }
    }

    let cache_dir = cache_dir_path(directory);
    match metadata(&cache_dir) {
        Ok(meta) if !meta.is_dir() => Err(CacheError::Unreadable {
            directory: directory.clone(),
            reason: CacheFailure::from(CACHE_DIR_NOT_DIRECTORY_MESSAGE),
        }),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(CacheError::Unreadable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        }),
    }
}

/// Writes `encoded` to an exclusive temp file inside `cache_dir`, syncs, atomically renames, and syncs `cache_dir`.
fn persist_atomic(
    directory: &CacheDirectory,
    cache_dir: &PathBuf,
    findings_path: &PathBuf,
    encoded: &CacheFileBytesSchema,
) -> Result<(), CacheError> {
    let mut temp = NamedTempFile::new_in(cache_dir).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })?;
    temp.write_all(&encoded.0)
        .map_err(|err| CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        })?;
    temp.as_file()
        .sync_all()
        .map_err(|err| CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        })?;
    let _persisted = temp
        .persist(findings_path)
        .map_err(|err| CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.error.to_string()),
        })?;
    let dir_handle = File::open(cache_dir).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })?;
    dir_handle
        .sync_all()
        .map_err(|err| CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        })?;
    Ok(())
}

/// Returns `<directory>/.ryo_cache`.
fn cache_dir_path(directory: &CacheDirectory) -> PathBuf {
    directory.0.join(CACHE_SUBDIR)
}

/// Returns `<directory>/.ryo_cache/findings.bin`.
fn findings_file_path(directory: &CacheDirectory) -> PathBuf {
    cache_dir_path(directory).join(FINDINGS_FILE)
}
