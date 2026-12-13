//! Operations for intersection calls.
use super::super::difference::item::SetArguments;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::interface::FilteredRows;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::step_lookup::interface::StepLookup as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(arguments
        .written_inputs
        .by_step(shapes, arguments.left)?
        .clone())
}

use crate::operator_catalog::collections::operators::difference::item::bind_recipe;
item!(Intersection, SetArguments, bind_recipe);

impl<Owner: OperationInstruments + FilteredRows> super::super::interface::IntersectionKernel
    for Owner
{
    /// Keep distinct left rows found in the right input.
    fn intersection(
        &self,
        left: &impl ryo_table::TableColumns,
        right: &impl ryo_table::TableColumns,
        order: &[ryo_table::ColumnNumber],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                super::super::difference::item::members(
                    self,
                    left,
                    right,
                    order,
                    ryo_table::RowHit::Hit,
                    writer,
                )
            })
    }
}
