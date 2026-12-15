//! Parse-memory contracts shared by providers.

use super::errors::{ParseMemoryError, ScratchShrinkError};
use super::types::{
    HeapBytes, ParseMemoryReport, ParseMemorySample, ScratchShrinkReport, ScratchShrinkSample,
};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Checks syntax-only parse budgets and worker scratch retention.
pub trait ParseMemory<Tree: TreeReadServicePort> {
    /// Check the larger of the in-visit and post-visit heap peaks against the source size.
    ///
    /// # Errors
    /// Returns the sample, walk, completeness or budget error from [`super::service::check_parse_memory_multiplier`].
    fn check_multiplier<P>(
        &self,
        linked: &LanguageConnection<Tree>,
        sample: ParseMemorySample<'_>,
        peak_heap_bytes: P,
    ) -> Result<ParseMemoryReport, ParseMemoryError>
    where
        P: FnMut() -> HeapBytes;

    /// Runs a large file (`>= MIN_PARSE_MEMORY_SAMPLE_BYTES`) followed by a tiny file through a single
    /// reused worker reader (`notes = Wanted`, `words = Wanted`, `fields = Wanted`) and verifies that
    /// retained reader scratch heap bytes (`live_heap_bytes`) shrink back below `sample.max_retained_bytes`.
    ///
    /// An initial warm-up walk of `sample.tiny_source` establishes the baseline so one-time lazy parser
    /// initialization is excluded. Per-visit `FileTree` and `Symbols` are dropped before sampling so the
    /// delta isolates retained reader/adapter scratch.
    ///
    /// # Errors
    ///
    /// Returns [`ScratchShrinkError`] if the samples are invalid, any walk fails or produces an empty
    /// tree, or retained reader heap bytes exceed `sample.max_retained_bytes`.
    fn check_scratch_high_water_shrink<L>(
        &self,
        linked: &LanguageConnection<Tree>,
        sample: ScratchShrinkSample<'_>,
        live_heap_bytes: L,
    ) -> Result<ScratchShrinkReport, ScratchShrinkError>
    where
        L: FnMut() -> HeapBytes;
}
