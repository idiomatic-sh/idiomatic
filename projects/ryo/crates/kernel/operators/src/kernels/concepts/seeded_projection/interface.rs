//! A single-use seeded projection.
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
/// One projection over a driver and a previously indexed graph.
pub(crate) trait SeededProjectionServicePort {
    /// The table returned to the active worker.
    type Table;
    /// Finish the writer on success or recycle it on the first traversal fault.
    fn project_seed(self, projection: &SeedProjection<'_>) -> Result<Self::Table, OperatorFault>;
}
