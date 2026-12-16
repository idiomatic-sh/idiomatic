//! Borrow the configured grouping strategy across table operations.
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;

/// Row grouping shared by this worker's operators.
pub trait GroupWorkerServicePort {
    /// Grouping policy installed at worker construction.
    type Groups: RowGroupsServicePort;
    /// Borrow the grouping policy selected for this worker.
    fn row_groups(&self) -> &Self::Groups;
}

/// Open the key projection associated with this worker without selecting a new policy.
pub(crate) type ProjectedKeys<'a, W, C> =
    <<W as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys<'a, C>;
