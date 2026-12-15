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

impl<'scan, Session>
    crate::kernels::concepts::group_max_kernel::interface::GroupMaxKernelServicePort for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the maximum signed order in its group.
    fn group_max(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: crate::operands::types::FileDomain,
    ) -> Result<(), OperatorFault> {
        use crate::kernels::concepts::group_min_kernel::interface::GroupMinKernelServicePort as _;
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use instrumentation::Instruments as _;
        let owner = self.worker();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                self.extreme(
                    shape,
                    arguments,
                    crate::operands::types::SortDirection::Descending,
                    file_domain,
                )
            },
        )
    }
}
