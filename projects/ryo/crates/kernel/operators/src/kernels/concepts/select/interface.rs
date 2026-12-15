//! Assemble a bound `Selection` from its bound condition, values, and deferred pattern fault.
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::Shape;

/// Planning decision made once when binding a selection.
pub(crate) trait SelectServicePort {
    /// Assemble a bound `Selection` from its bound condition, values, and deferred pattern fault.
    fn build_selection(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: crate::compare::types::Scalar,
        values: Vec<crate::compare::types::Scalar>,
        admission: Option<Box<OperatorFault>>,
    ) -> Selection;
}
