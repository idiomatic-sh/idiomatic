//! Validate and persist program catalogs and their shared plans.
use super::types::{ProgramsRestoreFault, ProgramsSnapshot, ProgramsSnapshotFault};
use crate::load::types::Programs;
use instrumentation::Instruments;

/// Conversion in both directions for one chosen program format.
pub trait ProgramSnapshotServicePort {
    /// Recorder installed at composition.
    type Instruments: Instruments;
    /// Extract a portable catalog and its pooled plans.
    /// # Errors
    /// Refused and unplanned rules cannot be persisted.
    fn snapshot_programs(
        &self,
        programs: &Programs,
    ) -> Result<ProgramsSnapshot, ProgramsSnapshotFault>;
    /// Restore dictionaries, catalogs and shared plans.
    /// # Errors
    /// Invalid references and malformed plans are rejected.
    fn restore_programs(
        &self,
        snapshot: ProgramsSnapshot,
    ) -> Result<Programs, ProgramsRestoreFault>;
}
