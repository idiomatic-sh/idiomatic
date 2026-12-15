//! Stable measuring-point, outcome, and count names for the `corpus` port.

/// Measuring point covering `CorpusOutboundPort::inventory`.
pub(crate) const POINT_CORPUS_INVENTORY: &[u8] = b"corpus.inventory";

/// Measuring point covering the parallel filesystem walk in `CorpusOutboundPort::inventory`.
pub(crate) const POINT_CORPUS_INVENTORY_WALK: &[u8] = b"corpus.inventory.walk";

/// Measuring point covering `CorpusOutboundPort::read`.
pub(crate) const POINT_CORPUS_READ: &[u8] = b"corpus.read";

/// Measuring point covering `CorpusOutboundPort::root`.
pub(crate) const POINT_CORPUS_ROOT: &[u8] = b"corpus.root";

/// Measuring point covering `CorpusOutboundPort::stat`.
pub(crate) const POINT_CORPUS_STAT: &[u8] = b"corpus.stat";

/// Measuring point covering `CorpusOutboundPort::executable`.
pub(crate) const POINT_CORPUS_EXECUTABLE: &[u8] = b"corpus.executable";

/// Measuring point covering `CorpusOutboundPort::observe_entry`.
pub(crate) const POINT_CORPUS_OBSERVE_ENTRY: &[u8] = b"corpus.observe_entry";

/// Measuring point covering `CorpusOutboundPort::observed`.
pub(crate) const POINT_CORPUS_OBSERVED: &[u8] = b"corpus.observed";

/// Measuring point covering `CorpusOutboundPort::missing_contribution`.
pub(crate) const POINT_CORPUS_MISSING_CONTRIBUTION: &[u8] = b"corpus.missing_contribution";

/// Count name for entries produced by `inventory` or `observed`.
pub(crate) const COUNT_ENTRIES_OUT: &[u8] = b"entries_out";

/// Outcome name for a successful inventory call.
pub(crate) const OUTCOME_OK: &[u8] = b"ok";

/// Outcome name for a failed inventory or stat call.
pub(crate) const OUTCOME_ERROR: &[u8] = b"error";

/// Outcome name for a successful file read.
pub(crate) const OUTCOME_READ: &[u8] = b"read";

/// Outcome name for a missing file.
pub(crate) const OUTCOME_MISSING: &[u8] = b"missing";

/// Outcome name for an unreadable file.
pub(crate) const OUTCOME_UNREADABLE: &[u8] = b"unreadable";

/// Outcome name for an unstable file read.
pub(crate) const OUTCOME_UNSTABLE: &[u8] = b"unstable";

/// Outcome name for a usable project root.
pub(crate) const OUTCOME_USABLE: &[u8] = b"usable";

/// Outcome name for a non-directory project root.
pub(crate) const OUTCOME_NOT_A_DIRECTORY: &[u8] = b"not_a_directory";

/// Outcome name for an unavailable project root.
pub(crate) const OUTCOME_UNAVAILABLE: &[u8] = b"unavailable";

/// Outcome name for a regular file found by `stat`.
pub(crate) const OUTCOME_FOUND: &[u8] = b"found";

/// Outcome name for a non-file entry found by `stat`.
pub(crate) const OUTCOME_NOT_A_FILE: &[u8] = b"not_a_file";

/// Outcome name for observing a regular file.
pub(crate) const OUTCOME_FILE: &[u8] = b"file";

/// Outcome name for observing a directory.
pub(crate) const OUTCOME_DIRECTORY: &[u8] = b"directory";

/// Outcome name for observing another filesystem kind.
pub(crate) const OUTCOME_OTHER: &[u8] = b"other";

/// Outcome name for observing an unknown entry state.
pub(crate) const OUTCOME_UNKNOWN: &[u8] = b"unknown";

/// Outcome name for a missing-contribution reopen that succeeded unexpectedly.
pub(crate) const OUTCOME_OPENED: &[u8] = b"opened";

/// Outcome name for a missing-contribution reopen that failed with a host error.
pub(crate) const OUTCOME_OPEN_ERROR: &[u8] = b"open_error";

/// Fallback refusal text when reopening a missing contribution succeeds.
pub(crate) const CANNOT_READ_FILE: &str = "cannot read the file";

/// Refusal text when a root path is not a directory during a walked inventory.
pub(crate) const ROOT_NOT_DIRECTORY: &str = "it is a file, not a directory";

/// Maximum byte length readable into four-byte engine offsets (`u32::MAX`).
pub(crate) const MAX_READ_FILE_BYTES: u64 = 4_294_967_295_u64;

/// Refusal text when an in-memory corpus has no entry for a requested path.
pub(crate) const FILE_NOT_IN_CORPUS: &str = "file not found in memory corpus";
