//! Operations for intersection calls.

use crate::operands::types::StepInputs;
use crate::operator_catalog::types::SetArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::OperatorFault;
use crate::operator_catalog::concepts::columns::service::by_step;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(by_step(&arguments.written_inputs, shapes, arguments.left)?.clone())
}

item!(
    IntersectionItem,
    Intersection,
    SetArguments,
    crate::operator_catalog::concepts::columns::service::bind_set_columns
);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::IntersectionKernel for Owner
{
    /// Keep distinct left rows found in the right input.
    fn intersection(
        &self,
        left: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        right: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        order: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use super::super::interface::DifferenceKernel as _;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.members(
                    left,
                    right,
                    order,
                    ryo_table::table::types::RowHit::Hit,
                    writer,
                )
            })
    }
}
