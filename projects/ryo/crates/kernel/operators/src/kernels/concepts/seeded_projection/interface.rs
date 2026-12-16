//! A single-use seeded projection.
use crate::kernels::concepts::storage::schema::GraphFault;
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{CellWord, Count};
/// One projection over a driver and a previously indexed graph.
pub(crate) trait SeededProjectionServicePort {
    /// The table returned to the active worker.
    type Table;
    /// Finish the writer on success or recycle it on the first traversal fault.
    fn project_seed(self, projection: &SeedProjection<'_>) -> Result<Self::Table, OperatorFault>;
}

/// Lend a traversal of the indexed graph to each driving row's projection.
pub(crate) trait SeededWalkBindingServicePort {
    /// The projection sink lives only for this origin.
    type Walk<'a, F: FnMut(CellWord)>: SeededWalkServicePort + From<(&'a mut Self, F)>
    where
        Self: 'a;
}

/// One origin projected directly into the bound sink.
pub(crate) trait SeededWalkServicePort {
    /// Emit each reachable endpoint once in discovery order. Return the number of
    /// visited slots reset for the walk, zero when it can reuse a cached answer.
    fn reachable_from(self, partition: &[CellWord], origin: CellWord) -> Result<Count, GraphFault>;
}
