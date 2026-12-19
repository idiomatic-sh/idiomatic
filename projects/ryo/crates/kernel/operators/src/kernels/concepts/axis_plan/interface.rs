//! Native coverage and domain requirements of one hierarchy operation.
use crate::kernels::concepts::axis::schema::TreeDomainCoverage;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::NativeExtent;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Plan the required physical inputs against an open file.
pub trait AxisPlanServicePort<S: Tables> {
    /// Determine whether the domain needs to be materialized.
    fn coverage(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        args: &AxisArguments,
        extent: NativeExtent,
    ) -> TreeDomainCoverage;
    /// Identify the edge relation's admitted native extent.
    ///
    /// # Errors
    /// Returns an error for an unresolved producer.
    fn extent(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
    ) -> Result<NativeExtent, OperatorFault>;
}
