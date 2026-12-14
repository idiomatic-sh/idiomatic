//! Operations for intersection calls.
use super::super::interface::OperatorsItem as _;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::types::SetArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::OperatorFault;
use crate::operator_catalog::concepts::columns::service::by_step;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(by_step(&arguments.written_inputs, shapes, arguments.left)?.clone())
}

/// Both set operations use the same column mapping.
fn bind_recipe(
    arguments: &SetArguments,
    inputs: &[&Shape],
    symbols: &mut impl ryo_symbols::Intern,
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault> {
    super::super::difference::factory::new(arguments).prepare(inputs, symbols)
}
item!(IntersectionItem, Intersection, SetArguments, bind_recipe);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::IntersectionKernel for Owner
{
    /// Keep distinct left rows found in the right input.
    fn intersection(
        &self,
        left: &impl ryo_table::TableColumns,
        right: &impl ryo_table::TableColumns,
        order: &[ryo_table::ColumnNumber],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use super::super::interface::DifferenceKernel as _;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.members(left, right, order, ryo_table::RowHit::Hit, writer)
            })
    }
}
