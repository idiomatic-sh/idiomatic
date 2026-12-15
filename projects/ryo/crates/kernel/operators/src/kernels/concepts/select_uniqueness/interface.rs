//! Choose `Multiplicity::Distinct` or `Multiplicity::All` for a bound `Select`.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Multiplicity;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::Shape;

/// Planning decision made once when binding a selection.
pub(crate) trait SelectUniquenessServicePort {
    /// Choose `Multiplicity::Distinct` or `Multiplicity::All` for a bound `Select`.
    fn select_multiplicity(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: &Scalar,
        values: &[Scalar],
    ) -> Multiplicity;
}
