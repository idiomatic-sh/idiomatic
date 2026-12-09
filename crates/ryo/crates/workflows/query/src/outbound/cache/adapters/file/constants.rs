//! Wire constants and filenames for the on-disk `cache` adapter.

/// Findings binary filename stored inside the configured cache directory.
pub(super) const FINDINGS_FILE: &str = "findings.bin";

/// Byte length of the leading `blake3` integrity digest.
pub(super) const CHECKSUM_BYTES: usize = 32;

/// Byte length of an encoded `u64` count or length prefix.
pub(super) const U64_BYTES: usize = 8;

/// Diagnostic message when the configured cache directory is not a directory.
pub(super) const NOT_A_DIRECTORY_MESSAGE: &str = "cache location is not a directory";
