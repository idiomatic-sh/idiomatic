//! Compute the stop dependencies of a prepared program.
use crate::prepare::types::PreparedProgram;

/// Precompute emptiness checks before execution.
pub(in crate::prepare) trait StopMetaServicePort {
    /// Precompute static `StopFlags` and `StopDeps` for every bound node once at `prepare` time.
    fn populate_stop_metadata(&self, graph: &mut PreparedProgram);
}
