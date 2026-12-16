//! Catalog and execution behavior for the difference operator.
use crate::kernels::concepts::difference_kernel::interface::DifferenceKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::StepShape;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SetArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowHit;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    <&Shape>::try_from(StepShape {
        source: (&arguments.written_inputs, arguments.left),
        shapes,
    })
    .cloned()
}

item!(
    DifferenceItem,
    Difference,
    SetArguments,
    |args: &SetArguments, shapes: &[&Shape]| {
        crate::operator_catalog::concepts::paired_columns::schema::SetAlignment::try_from((
            args, shapes,
        ))
        .map(Into::into)
    }
);
impl<'scan, Session> DifferenceKernelServicePort for Session
where
    Session: PairedColumnsServicePort<'scan, 0>,
{
    /// Keep distinct left rows missing from the right input.
    fn difference(&mut self, order: &[ColumnNumber]) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.copy_matching(order, RowHit::Miss)
            })
    }
}
