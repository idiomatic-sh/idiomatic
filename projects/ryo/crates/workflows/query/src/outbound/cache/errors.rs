//! Errors returned by the `cache` port.

use super::types::{CacheDirectory, CacheFailure};

/// Why a cache store could not be read, written, or bound to a binary build identity.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CacheError {
    /// The store directory or findings file could not be accessed or read.
    #[error("{reason}")]
    Unreadable {
        /// Store directory where the read failed.
        directory: CacheDirectory,
        /// Underlying failure diagnostic.
        reason: CacheFailure,
    },
    /// Writing, syncing, or atomically replacing the findings file failed.
    #[error("{reason}")]
    Unwritable {
        /// Store directory where the write failed.
        directory: CacheDirectory,
        /// Underlying failure diagnostic.
        reason: CacheFailure,
    },
    /// The running binary's build identity could not be determined.
    #[error("{reason}")]
    Unidentified {
        /// Underlying failure diagnostic.
        reason: CacheFailure,
    },
}
