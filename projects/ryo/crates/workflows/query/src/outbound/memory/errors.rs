//! Failures returned by the `memory` outbound port.

use super::types::{MemoryBytes, MemoryFailure};

/// Why a memory budget or process resident-memory read failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum MemoryError {
    /// The machine or process memory could not be read.
    #[error("cannot read the machine's memory: {reason}")]
    Unreadable {
        /// Diagnostic text from the operating system or memory backend.
        reason: MemoryFailure,
    },
    /// The system reports no available memory.
    #[error("the system reports no available memory")]
    NoneAvailable,
    /// More memory was requested than the machine has available.
    #[error("{asked} bytes asked for, {available} available")]
    MoreThanAvailable {
        /// The memory budget requested.
        asked: MemoryBytes,
        /// The memory available on the host.
        available: MemoryBytes,
    },
}
