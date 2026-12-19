//! Failures returned by the `corpus` outbound port.

use super::types::{FileSize, ReadFailure};
use ryo_language::author::types::FilePath;

/// Why a corpus inventory, read, or stat operation failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CorpusError {
    /// The file is absent; known from the read itself, with the host's text.
    #[error("cannot read `{}`: {reason}", path.as_ref())]
    Missing {
        /// The path asked for.
        path: FilePath,
        /// The host's text.
        reason: ReadFailure,
    },
    /// The file or root is present or requested but cannot be read.
    #[error("cannot read `{}`: {reason}", path.as_ref())]
    Unreadable {
        /// The path asked for.
        path: FilePath,
        /// The host's text.
        reason: ReadFailure,
    },
    /// The observed byte count or the existing entry stamp disagreed with the single `fstat`.
    #[error("`{}` changed while it was read", path.as_ref())]
    Unstable {
        /// The path asked for.
        path: FilePath,
    },
    /// An offset consumer cannot represent the file's byte size.
    #[error(
        "`{}` is {size} bytes, more than the four-byte offsets of the engine can name",
        path.as_ref()
    )]
    TooLarge {
        /// The path asked for.
        path: FilePath,
        /// Its observed byte size.
        size: FileSize,
    },
}
