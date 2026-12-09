//! Disk I/O, atomic persistence, build identification, and key/record framing for the file cache.

use super::constants::{FINDINGS_FILE, NOT_A_DIRECTORY_MESSAGE};
#[cfg(test)]
use crate::outbound::cache::constants::KEPT_KEY_BYTES;
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, Kept, KeptRecord, RecordBytes,
};
#[cfg(test)]
use crate::outbound::cache::types::{
    KeptKey, KeyField, KeyWriter, RecordNumber, RecordOffset, RecordReader, RecordTag,
    RecordTruncated, RecordWriter,
};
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
    let digest = match object::File::parse(exe_bytes.as_slice()) {
        Ok(parsed) => match parsed.build_id() {
            Ok(Some(build_id)) => blake3::hash(build_id),
            Ok(None) | Err(_) => blake3::hash(&exe_bytes),
        },
        Err(_) => blake3::hash(&exe_bytes),
    };
    Ok(BuildIdentity::from(digest.to_hex().to_string()))
}

/// Reads raw bytes from `<directory>/findings.bin`, returning `None` when the file is absent.
///
/// # Errors
///
/// Returns [`CacheError::Unreadable`] when the file cannot be read for a reason other than absence.
pub(super) fn read_raw_file(directory: &CacheDirectory) -> Result<Option<KeptRecord>, CacheError> {
    let findings_path = findings_file_path(directory);
    match read(&findings_path) {
        Ok(bytes) => Ok(Some(KeptRecord::from(bytes))),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(CacheError::Unreadable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        }),
    }
}

/// Reads existing raw bytes if readable and present; missing or unreadable returns `None` so writes rebuild.
pub(super) fn read_existing_bytes(directory: &CacheDirectory) -> Option<KeptRecord> {
    match read(findings_file_path(directory)) {
        Ok(bytes) => Some(KeptRecord::from(bytes)),
        Err(_) => None,
    }
}

/// Ensures `directory` exists on disk before atomic persistence.
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] when creating the directory fails.
pub(super) fn ensure_cache_dir(directory: &CacheDirectory) -> Result<(), CacheError> {
    create_dir_all(&directory.0).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })
}

/// Merges `updates` into `target` in order, moving updated keys to most recent and capping at 8.
pub(super) fn merge_kept(target: &mut Kept, updates: &Kept) {
    for entry in &updates.scopes {
        target.scopes.retain(|existing| existing.key != entry.key);
        target.scopes.push(entry.clone());
    }
    if target.scopes.len() > MAX_KEPT_SCOPES {
        let excess = target.scopes.len() - MAX_KEPT_SCOPES;
        let _drained = target.scopes.drain(..excess);
    }
}

/// Validates that `directory` (when present) is a directory, not a regular file.
///
/// # Errors
///
/// Returns [`CacheError::Unreadable`] when `directory` exists as a non-directory or metadata fails.
pub(super) fn validate_directory_readable(directory: &CacheDirectory) -> Result<(), CacheError> {
    match metadata(&directory.0) {
        Ok(meta) if !meta.is_dir() => Err(CacheError::Unreadable {
            directory: directory.clone(),
            reason: CacheFailure::from(NOT_A_DIRECTORY_MESSAGE),
        }),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(CacheError::Unreadable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        }),
    }
}

/// Writes `encoded` to an exclusive temp file inside `directory`, syncs, atomically renames, and syncs `directory`.
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] when temporary creation, write, sync, or atomic persist fails.
pub(super) fn persist_atomic(
    directory: &CacheDirectory,
    encoded: RecordBytes<'_>,
) -> Result<(), CacheError> {
    let findings_path = findings_file_path(directory);
    let mut temp = NamedTempFile::new_in(&directory.0).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })?;
    temp.write_all(encoded.0)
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
        .persist(&findings_path)
        .map_err(|err| CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.error.to_string()),
        })?;
    let dir_handle = File::open(&directory.0).map_err(|err| CacheError::Unwritable {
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

/// Returns `<directory>/findings.bin`.
fn findings_file_path(directory: &CacheDirectory) -> PathBuf {
    directory.0.join(FINDINGS_FILE)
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
