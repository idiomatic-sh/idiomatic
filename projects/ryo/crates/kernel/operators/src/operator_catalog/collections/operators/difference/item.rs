//! Catalog and execution behavior for the difference operator.
use crate::operands::types::StepInputs;

use crate::operator_catalog::types::SetArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::operator_catalog::concepts::columns::service::by_step;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(by_step(&arguments.written_inputs, shapes, arguments.left)?.clone())
}

item!(
    DifferenceItem,
    Difference,
    SetArguments,
    crate::operator_catalog::concepts::columns::service::bind_set_columns
);
impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::DifferenceKernelServicePort for Owner
{
    /// Keep distinct left rows missing from the right input.
    fn difference(
        &self,
        left: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        right: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        order: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as _;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.copy_matching(
                    left,
                    right,
                    order,
                    ryo_table::table::types::RowHit::Miss,
                    writer,
                )
            })
    }
}
