//! Operations for group max calls.
use super::super::group_min::item::GroupOrderArguments;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes.primary()?.clone())
}

item!(GroupMax, GroupOrderArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::GroupMaxKernel for Owner
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the maximum signed order in its group.
    fn group_max(
        &self,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                super::super::group_min::item::extreme(
                    source,
                    shape,
                    arguments,
                    crate::operator_catalog::types::SortDirection::Descending,
                    file_domain,
                    writer,
                )
            })
    }
}
