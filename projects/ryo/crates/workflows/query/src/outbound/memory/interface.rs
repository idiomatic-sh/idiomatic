//! What the `memory` outbound port promises to the query workflow.

use super::errors::MemoryError;
use super::types::MemoryBytes;

/// Resolves the configured run memory budget and reads the current process resident memory.
pub(crate) trait MemoryOutboundPort: Send + Sync {
    /// Resolves the maximum memory budget permitted for the run.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError`] if host memory cannot be read, reports zero available memory, or
    /// the configured budget exceeds available host memory.
    fn budget(&self) -> Result<MemoryBytes, MemoryError>;

    /// Reads the resident memory currently held by this process.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::Unreadable`] if the current process cannot be queried.
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError>;
}
