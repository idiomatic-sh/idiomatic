//! Persist and validate prepared plans using one encoding.
use super::types::{PreparedRestoreFault, PreparedSnapshot};
use crate::prepare::types::PreparedProgram;
/// Both directions of the prepared plan format.
pub trait SnapshotServicePort {
    /// Extract a portable snapshot.
    #[must_use = "persist or restore the snapshot"]
    fn snapshot_prepared(&self, program: &PreparedProgram) -> PreparedSnapshot;
    /// Rebuild the compiled plan, validating references and patterns.
    /// # Errors
    /// Returns the first invalid pool entry, node or prefix.
    fn restore_prepared(
        &self,
        snapshot: PreparedSnapshot,
    ) -> Result<PreparedProgram, PreparedRestoreFault>;
}
