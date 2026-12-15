//! Operations for intersection calls.
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;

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

impl<'scan, Session>
    crate::kernels::concepts::intersection_kernel::interface::IntersectionKernelServicePort
    for Session
where
    Session: ColumnsServicePort<'scan, 0>,
{
    /// Keep distinct left rows found in the right input.
    fn intersection(
        &mut self,
        order: &[ryo_table::table::schema::ColumnNumber],
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.copy_matching(order, ryo_table::table::types::RowHit::Hit)
            })
    }
}
