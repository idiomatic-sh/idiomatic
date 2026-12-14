//! Operations for group max calls.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::types::GroupOrderArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::OperatorFault;
use crate::operator_catalog::concepts::columns::service::first;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

item!(GroupMaxItem, GroupMax, GroupOrderArguments);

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
        use super::super::interface::GroupMinKernel as _;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.extreme(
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
