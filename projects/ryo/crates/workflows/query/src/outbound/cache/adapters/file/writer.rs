//! Disk I/O, advisory file locking, atomic persistence, and build identification for the file cache.
#[cfg(unix)]
use super::constants::SHARED_CACHE_FILE_MODE;
use super::constants::{
    BUILD_HASH_BUFFER_BYTES, FINDINGS_FILE, LOCK_FILE, NOT_A_DIRECTORY_MESSAGE, TEMP_FILE_PREFIX,
    TEMP_FILE_SUFFIX,
};
use super::types::RawReadOutcome;
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, Kept, KeptRecord, RecordBytes,
};
use blake3::Hasher;
use object::{File as ObjectFile, Object as _, ReadCache};
use std::fs;
#[cfg(unix)]
use std::fs::Permissions;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read as _, Seek as _, Write as _};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use tempfile::Builder;

/// Applies shared-readable POSIX file mode (`0o644`) to `builder` on Unix hosts.
#[cfg(unix)]
fn apply_shared_permissions(builder: &mut Builder<'_, '_>) {
    let _: &mut Builder<'_, '_> =
        builder.permissions(Permissions::from_mode(SHARED_CACHE_FILE_MODE));
}

/// Leaves default platform permissions on non-Unix hosts.
#[cfg(not(unix))]
fn apply_shared_permissions(_builder: &mut Builder<'_, '_>) {}

/// Syncs `directory` on Unix hosts so the atomic rename is durable across power loss.
#[cfg(unix)]
fn sync_cache_dir(directory: &CacheDirectory) -> Result<(), CacheError> {
    let dir_handle = File::open(&directory.0).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })?;
    dir_handle.sync_all().map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })
}

/// Directory `fsync` is unsupported on non-Unix hosts; treat as a no-op after atomic persist.
#[cfg(not(unix))]
fn sync_cache_dir(_directory: &CacheDirectory) -> Result<(), CacheError> {
    Ok(())
}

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

/// Identifies the running executable via its ELF/Mach-O build id without buffering the whole binary
/// in memory, falling back to a streaming BLAKE3 digest when no embedded build id is present.
///
/// # Errors
///
/// Returns [`CacheError::Unidentified`] when the executable path or bytes cannot be read.
pub(super) fn running_build() -> Result<BuildIdentity, CacheError> {
    let exe_path = std::env::current_exe().map_err(|err| CacheError::Unidentified {
        reason: CacheFailure::from(err.to_string()),
    })?;
    let file = File::open(&exe_path).map_err(|err| CacheError::Unidentified {
        reason: CacheFailure::from(err.to_string()),
    })?;
    let cache = ReadCache::new(file);
    let build_id_digest = match ObjectFile::parse(&cache) {
        Ok(parsed) => match parsed.build_id() {
            Ok(Some(build_id)) => Some(blake3::hash(build_id)),
            Ok(None) | Err(_) => None,
        },
        Err(_) => None,
    };
    let digest = if let Some(digest) = build_id_digest {
        digest
    } else {
        let mut reader = cache.into_inner();
        reader.rewind().map_err(|err| CacheError::Unidentified {
            reason: CacheFailure::from(err.to_string()),
        })?;
        let mut hasher = Hasher::new();
        let mut buf = [0_u8; BUILD_HASH_BUFFER_BYTES];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(n) => n,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => {
                    return Err(CacheError::Unidentified {
                        reason: CacheFailure::from(err.to_string()),
                    });
                }
            };
            let Some(chunk) = buf.get(..n) else {
                break;
            };
            if chunk.is_empty() {
                break;
            }
            let _hasher = hasher.update(chunk);
        }
        hasher.finalize()
    };
    Ok(BuildIdentity::from(digest.to_hex().to_string()))
}

/// Reads raw bytes from `<directory>/findings.bin`, distinguishing absence from read failures so
/// callers can degrade unreadable files to an empty cache snapshot with distinct telemetry.
pub(super) fn read_raw_file(directory: &CacheDirectory) -> RawReadOutcome {
    let findings_path = findings_file_path(directory);
    match fs::read(&findings_path) {
        Ok(bytes) => RawReadOutcome::Found(KeptRecord::from(bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => RawReadOutcome::Missing,
        Err(_) => RawReadOutcome::Unreadable,
    }
}

/// Reads existing raw bytes if present, returning `Ok(None)` only when absent and propagating
/// filesystem read errors as [`CacheError::Unwritable`].
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] when an existing `findings.bin` cannot be read.
pub(super) fn read_existing_bytes(
    directory: &CacheDirectory,
) -> Result<Option<KeptRecord>, CacheError> {
    match fs::read(findings_file_path(directory)) {
        Ok(bytes) => Ok(Some(KeptRecord::from(bytes))),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        }),
    }
}

/// Ensures `directory` exists on disk before atomic persistence.
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] when creating the directory fails.
pub(super) fn ensure_cache_dir(directory: &CacheDirectory) -> Result<(), CacheError> {
    fs::create_dir_all(&directory.0).map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })
}

/// Acquires an exclusive advisory lock on `<directory>/findings.lock` for the duration of the
/// returned [`File`] guard, serializing concurrent read-merge-write cycles across processes.
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] if the lock file cannot be opened or locked.
pub(super) fn acquire_write_lock(directory: &CacheDirectory) -> Result<File, CacheError> {
    let lock_path = directory.0.join(LOCK_FILE);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|err| CacheError::Unwritable {
            directory: directory.clone(),
            reason: CacheFailure::from(err.to_string()),
        })?;
    file.lock().map_err(|err| CacheError::Unwritable {
        directory: directory.clone(),
        reason: CacheFailure::from(err.to_string()),
    })?;
    Ok(file)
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
    match fs::metadata(&directory.0) {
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

/// Writes `encoded` to an exclusive temp file inside `directory`, sets shared-readable mode, syncs,
/// atomically renames over `findings.bin`, and syncs `directory` on Unix.
///
/// # Errors
///
/// Returns [`CacheError::Unwritable`] when temporary creation, write, sync, or atomic persist fails.
pub(super) fn persist_atomic(
    directory: &CacheDirectory,
    encoded: RecordBytes<'_>,
) -> Result<(), CacheError> {
    let findings_path = findings_file_path(directory);
    let mut builder = Builder::new();
    let _: &mut Builder<'_, '_> = builder.prefix(TEMP_FILE_PREFIX).suffix(TEMP_FILE_SUFFIX);
    apply_shared_permissions(&mut builder);
    let mut temp = builder
        .tempfile_in(&directory.0)
        .map_err(|err| CacheError::Unwritable {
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
    sync_cache_dir(directory)?;
    Ok(())
}

/// Returns `<directory>/findings.bin`.
fn findings_file_path(directory: &CacheDirectory) -> PathBuf {
    directory.0.join(FINDINGS_FILE)
}
