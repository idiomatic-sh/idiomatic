//! Default bounds for content-addressed warm-cache entries.

/// Default maximum serialized cache file size in bytes (1 GiB).
pub(crate) const DEFAULT_MAX_FILE_BYTES: usize = 1024 * 1024 * 1024;
/// Default maximum retained entries per packed cache file.
pub(crate) const DEFAULT_MAX_ENTRIES: usize = 262_144;
/// Default maximum decoded hits permitted per single source file.
pub(crate) const DEFAULT_MAX_HITS_PER_FILE: usize = 4_194_304;
/// Default maximum UTF-8 path or module length in bytes.
pub(crate) const DEFAULT_MAX_PATH_BYTES: usize = 65_536;
/// Maximum `DirectHit` count decoded per chunk during warm-cache replay (`<= 512 KiB` RAM).
pub(crate) const REPLAY_STREAM_CHUNK_HITS: usize = 16_384;
