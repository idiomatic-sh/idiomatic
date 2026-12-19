//! Disk I/O, binary build identification, atomic `.ryopack` writes, and bounded mtime eviction.

#[cfg(unix)]
use super::constants::SHARED_PACK_FILE_MODE;
use super::constants::{
    BUILD_HASH_BUFFER_BYTES, MAX_CACHED_PACKS, MAX_PACK_FILE_BYTES, PACK_FILE_EXTENSION,
    PACK_TEMP_PREFIX, PACK_TEMP_SUFFIX, PACKS_SUBDIR,
};
use super::types::{PackFileName, PackFrameBytes};
use crate::outbound::load::types::{
    LoadBuildIdentity, LoadGroupKey, LoadPackBytes, PackBuild, PackCacheDirectory,
};
use blake3::Hasher;
use object::{File as ObjectFile, Object as _, ReadCache};
use std::fs;
use std::fs::File;
#[cfg(unix)]
use std::fs::Permissions;
use std::io::{Error, ErrorKind, Read as _, Result as IoResult, Seek as _, Write as _};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use tempfile::Builder;

/// One `.ryopack` entry observed during cache eviction.
struct PackEntry<M> {
    /// Filesystem modification timestamp when readable.
    modified: Option<M>,
    /// Full path to the cached pack file.
    path: PathBuf,
}

/// Applies shared-readable POSIX file mode (`0o644`) to `builder` on Unix hosts.
#[cfg(unix)]
fn apply_shared_permissions(builder: &mut Builder<'_, '_>) {
    let _: &mut Builder<'_, '_> =
        builder.permissions(Permissions::from_mode(SHARED_PACK_FILE_MODE));
}

/// Leaves default platform permissions on non-Unix hosts.
#[cfg(not(unix))]
fn apply_shared_permissions(_builder: &mut Builder<'_, '_>) {}

/// Best-effort directory `fsync` on Unix hosts so an atomic rename is durable across power loss.
#[cfg(unix)]
fn sync_packs_dir(directory: &Path) {
    if let Ok(dir_handle) = File::open(directory) {
        drop(dir_handle.sync_all());
    }
}

/// Directory `fsync` is unsupported on non-Unix hosts.
#[cfg(not(unix))]
fn sync_packs_dir(_directory: &Path) {}

/// Resolves the build identity once from `build`, inspecting the running executable if requested.
#[must_use = "use the resolved pack build identity"]
pub(super) fn resolve_pack_build(build: &PackBuild) -> Option<LoadBuildIdentity> {
    match build {
        PackBuild::Running => running_pack_build(),
        PackBuild::Explicit(identity) => Some(identity.clone()),
        PackBuild::Unavailable => None,
    }
}

/// Identifies the running executable via its ELF/Mach-O build id without buffering the whole binary
/// in memory, falling back to a streaming BLAKE3 digest when no embedded build id is present.
fn running_pack_build() -> Option<LoadBuildIdentity> {
    let exe_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(_err) => return None,
    };
    let file = match File::open(&exe_path) {
        Ok(file) => file,
        Err(_err) => return None,
    };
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
        if reader.rewind().is_err() {
            return None;
        }
        let mut hasher = Hasher::new();
        let mut buf = [0_u8; BUILD_HASH_BUFFER_BYTES];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(n) => n,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_err) => return None,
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
    Some(LoadBuildIdentity::from(digest.to_hex().to_string()))
}

/// Returns `<cache_dir>/packs`.
pub(super) fn packs_dir(directory: &PackCacheDirectory) -> PathBuf {
    directory.0.join(PACKS_SUBDIR)
}

/// Returns `<cache_dir>/packs/<key_hex>.ryopack`.
pub(super) fn pack_file_path(directory: &PackCacheDirectory, key: LoadGroupKey) -> PathBuf {
    let mut name = PackFileName::from(key).0;
    name.push_str(PACK_FILE_EXTENSION);
    packs_dir(directory).join(name)
}

/// Reads raw `.ryopack` bytes for `key`, rejecting files larger than [`MAX_PACK_FILE_BYTES`].
pub(super) fn read_pack_bytes(
    directory: &PackCacheDirectory,
    key: LoadGroupKey,
) -> IoResult<LoadPackBytes> {
    let file = File::open(pack_file_path(directory, key))?;
    let meta = file.metadata()?;
    if meta.len() > MAX_PACK_FILE_BYTES {
        return Err(Error::from(ErrorKind::InvalidData));
    }
    let capacity = usize::try_from(meta.len()).unwrap_or(0_usize);
    let mut bytes = Vec::with_capacity(capacity);
    let _read = file
        .take(MAX_PACK_FILE_BYTES.saturating_add(1_u64))
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_PACK_FILE_BYTES {
        return Err(Error::from(ErrorKind::InvalidData));
    }
    Ok(LoadPackBytes(bytes))
}

/// Best-effort removal of a corrupt `.ryopack` file when recompilation cannot overwrite it.
pub(super) fn remove_pack_file(directory: &PackCacheDirectory, key: LoadGroupKey) {
    drop(fs::remove_file(pack_file_path(directory, key)));
}

/// Atomically persists `frame` to `<cache_dir>/packs/<key_hex>.ryopack` and prunes old entries.
///
/// Failures (read-only cache directory, concurrent deletion, etc.) are silently ignored because
/// caching is strictly an optimization over deterministic compilation.
pub(super) fn write_pack_atomic(
    directory: &PackCacheDirectory,
    key: LoadGroupKey,
    frame: PackFrameBytes<'_>,
) {
    let dir = packs_dir(directory);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }

    let mut builder = Builder::new();
    let _: &mut Builder<'_, '_> = builder.prefix(PACK_TEMP_PREFIX).suffix(PACK_TEMP_SUFFIX);
    apply_shared_permissions(&mut builder);

    let Ok(mut temp_file) = builder.tempfile_in(&dir) else {
        return;
    };
    if temp_file.write_all(frame.0).is_err() {
        return;
    }
    if temp_file.as_file().sync_all().is_err() {
        return;
    }
    let destination = pack_file_path(directory, key);
    if temp_file.persist(&destination).is_err() {
        return;
    }
    sync_packs_dir(&dir);
    prune_old_packs(&dir, &destination);
}

/// Evicts the oldest `.ryopack` files in `dir` whenever count exceeds [`MAX_CACHED_PACKS`].
fn prune_old_packs(dir: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut packs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !file_name.ends_with(PACK_FILE_EXTENSION) {
            continue;
        }
        let modified = if let Ok(meta) = entry.metadata()
            && let Ok(stamp) = meta.modified()
        {
            Some(stamp)
        } else {
            None
        };
        packs.push(PackEntry { modified, path });
    }
    if packs.len() <= MAX_CACHED_PACKS {
        return;
    }
    // Order newest first; keep the just-written pack even if filesystem mtime resolution ties.
    packs.sort_by(|left, right| {
        let left_keep = left.path == keep;
        let right_keep = right.path == keep;
        right_keep
            .cmp(&left_keep)
            .then_with(|| right.modified.cmp(&left.modified))
            .then_with(|| right.path.cmp(&left.path))
    });
    for stale in packs.into_iter().skip(MAX_CACHED_PACKS) {
        drop(fs::remove_file(stale.path));
    }
}
