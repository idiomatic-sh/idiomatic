//! Pure scheduling contract for LPT work ordering and deterministic result ordering.

use super::types::{EntryWeight, IndexedQueryOutcomes, OrderedQueries, PlannedBatch};
use ryo_bindings::binding::errors::BindingError;

/// Pure domain service planning LPT execution order and re-assembling deterministic query lists.
pub(crate) trait ScheduleServicePort: Send + Sync {
    /// Compute descending-weight LPT work order and bounded worker count for `weights`.
    fn plan_batch(&self, weights: &[EntryWeight]) -> PlannedBatch;

    /// Sort `outcomes` by original slot and return ordered queries or the lowest-index error.
    ///
    /// # Errors
    /// Returns the [`BindingError`] from the lowest-indexed failing [`super::types::IndexedQueryResult`].
    fn collect_queries(
        &self,
        outcomes: IndexedQueryOutcomes,
    ) -> Result<OrderedQueries, BindingError>;
}
