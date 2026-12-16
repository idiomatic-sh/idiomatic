//! Borrow the configured grouping strategy across table operations.
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;

/// Row grouping shared by this worker's operators.
pub(crate) trait GroupWorkerServicePort {
    /// Borrow the grouping policy selected for this worker.
    fn row_groups(&self) -> &impl RowGroupsServicePort;
}
