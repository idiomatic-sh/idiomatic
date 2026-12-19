//! Bounded session cache cap and stable measuring-point, count, and outcome literals for the
//! query execution pipeline.

/// Maximum number of admitted rule/schema groups retained in [`super::types::SessionCacheState`].
pub(crate) const SESSION_CACHE: usize = 64_usize;

/// Maximum number of per-slot physical disk observations retained in
/// [`super::types::RecordedObservations`]; exceeding this cap skips cache publication.
pub(crate) const DISK_OBSERVATION_LOG: usize = 65_536_usize;

/// Target upper bound on parallel scan shards submitted to `SchedulerOutboundPort::spread`.
pub(super) const MAX_SCAN_SHARDS: usize = 64_usize;

/// Minimum source byte length classifying a file as giant for concurrent admission bounding (`512 KiB`).
pub(super) const GIANT_FILE_BYTES: u64 = 512 * 1024;

/// Maximum number of workers permitted to expand giant files simultaneously.
pub(super) const MAX_CONCURRENT_GIANT_FILES: usize = 1_usize;

/// Display name for [`super::types::Port::Corpus`].
pub(crate) const PORT_CORPUS: &str = "corpus";
/// Display name for [`super::types::Port::Memory`].
pub(crate) const PORT_MEMORY: &str = "memory";
/// Display name for [`super::types::Port::Cache`].
pub(crate) const PORT_CACHE: &str = "cache";

/// Diagnostic message when a given corpus omits a file path.
pub(super) const MISSING_SOURCE_MESSAGE: &str = "missing source";
/// Diagnostic message when a disk entry is not a regular file.
pub(super) const NOT_A_FILE_MESSAGE: &str = "not a regular file";
/// Diagnostic message when metadata for a disk entry cannot be read.
pub(super) const UNREADABLE_ENTRY_MESSAGE: &str = "unreadable entry";
/// Domain separation prefix hashed before file-stamp fields during stat-based admission.
pub(super) const STAMP_DIGEST_DOMAIN: &[u8] = b"ryo-stamp-v1\0";
/// Exact maximum byte length of the serialized `Stamp` preimage
/// (`STAMP_DIGEST_DOMAIN` + origin tag + dev/ino/mtime/ctime + mode + size + exec).
pub(super) const STAMP_DIGEST_BUFFER_BYTES: usize = STAMP_DIGEST_DOMAIN.len() + 47_usize;

/// Diagnostic message when a deferred on-disk read does not match its admission-time content digest.
pub(super) const CHANGED_WHILE_READING_MESSAGE: &str = "file changed while reading";
/// Diagnostic message when a disk root is not a directory.
pub(super) const ROOT_NOT_DIR_MESSAGE: &str = "root is not a directory";
/// Default source-language seed tag for `SourceLanguage::Recognized`.
pub(super) const RECOGNIZED_LANGUAGE_SEED: &str = "recognized";
/// Diagnostic message when a runnable slot has no loaded programs.
pub(super) const MISSING_PROGRAMS_MESSAGE: &str = "missing loaded programs for runnable slot";
/// Diagnostic message when a batch request slot produced no result.
pub(super) const MISSING_RESULT_MESSAGE: &str = "request produced no result";
/// Fallback diagnostic when cross-file workers fail.
pub(super) const CROSS_FILE_FAILED_MESSAGE: &str = "cross-file workers failed";
/// Unread reason reported in `rows` mode when no linked language claims a non-code file.
pub(super) const UNCLAIMED_LANGUAGE_REASON: &str = "no linked language reads this file";

/// Measuring point covering one complete `query` batch execution.
pub(super) const POINT_QUERY: &[u8] = b"query.query";
/// Measuring point covering request admission.
pub(super) const POINT_QUERY_ADMIT: &[u8] = b"query.query.admit";
/// Measuring point covering glob compilation.
pub(super) const POINT_QUERY_GLOBS: &[u8] = b"query.query.globs";
/// Measuring point covering kept-run lookup.
pub(super) const POINT_QUERY_KEPT: &[u8] = b"query.query.kept";
/// Measuring point covering missing-group rule loading.
pub(super) const POINT_QUERY_LOAD: &[u8] = b"query.query.load";
/// Measuring point covering file weighting and shard packing.
pub(super) const POINT_QUERY_ROUTE: &[u8] = b"query.query.route";
/// Measuring point covering one worker shard job.
pub(super) const POINT_QUERY_JOB: &[u8] = b"query.query.job";
/// Measuring point covering one cold file read.
pub(super) const POINT_QUERY_READ: &[u8] = b"query.query.read";
/// Measuring point covering the cross-file phase.
pub(super) const POINT_QUERY_CROSS_FILE: &[u8] = b"query.query.cross_file";
/// Measuring point covering kept-run publication.
pub(super) const POINT_QUERY_KEEP: &[u8] = b"query.query.keep";
/// Measuring point covering answer decoding.
pub(super) const POINT_QUERY_DECODE: &[u8] = b"query.query.decode";

/// Count name for input rows/items.
pub(super) const COUNT_ROWS_IN: &[u8] = b"rows_in";
/// Count name for output rows/items.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Outcome recorded once per completed nonempty epoch.
pub(super) const OUTCOME_EPOCH_COMPLETE: &[u8] = b"epoch_complete";
/// Outcome recorded on a cached scope hit.
pub(super) const OUTCOME_FOUND: &[u8] = b"found";
/// Outcome recorded on a cached scope miss.
pub(super) const OUTCOME_MISSING: &[u8] = b"missing";
/// Outcome recorded when a cached scope payload failed to decode and degraded to a miss.
pub(super) const OUTCOME_CORRUPT: &[u8] = b"corrupt";
/// Outcome recorded when an admission, load, or keep step refuses a request.
pub(super) const OUTCOME_REFUSED: &[u8] = b"refused";

/// 128-bit FNV-1a offset basis matching language project dependency fingerprints.
pub(super) const FNV1A_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
/// 128-bit FNV-1a prime matching language project dependency fingerprints.
pub(super) const FNV1A_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
