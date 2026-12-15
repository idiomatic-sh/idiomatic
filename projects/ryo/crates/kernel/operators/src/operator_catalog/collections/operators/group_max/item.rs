//! Operations for group max calls.
use crate::operands::types::StepInputs;
use crate::operator_catalog::types::GroupOrderArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::OperatorFault;
use crate::operator_catalog::concepts::columns::service::first;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

item!(GroupMaxItem, GroupMax, GroupOrderArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::GroupMaxKernelServicePort for Owner
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the maximum signed order in its group.
    fn group_max(
        &self,
        source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: crate::operands::types::FileDomain,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    ) -> Result<(), OperatorFault> {
        use super::super::interface::GroupMinKernelServicePort as _;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.extreme(
                    source,
                    shape,
                    arguments,
                    crate::operands::types::SortDirection::Descending,
                    file_domain,
                    writer,
                )
            })
    }
}
