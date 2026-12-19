//! Plan the projection and the candidate path against the graph's bound expressions.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::Shape;

/// Internal compiler keeps bound expressions private.
pub(crate) trait SelectionCompilerServicePort {
    /// Preserve the original condition, expressions and deferred fault.
    fn build_selection(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: Scalar,
        values: Vec<Scalar>,
        admission: Option<Box<OperatorFault>>,
    ) -> Selection;
}
