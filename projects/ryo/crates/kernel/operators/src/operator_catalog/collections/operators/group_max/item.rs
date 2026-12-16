//! Operations for group max calls.
use crate::kernels::concepts::group_max_kernel::interface::GroupMaxKernelServicePort;
use crate::kernels::concepts::group_min_kernel::interface::GroupMinKernelServicePort as _;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::operands::types::{FileDomain, SortDirection, StepInputs};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::InputShapes;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::GroupOrderArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(<&Shape>::try_from(InputShapes(shapes))?.clone())
}

item!(GroupMaxItem, GroupMax, GroupOrderArguments);

impl<'scan, Session> GroupMaxKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the maximum signed order in its group.
    fn group_max(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();

        owner
            .operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.extreme(shape, arguments, SortDirection::Descending, file_domain)
            })
    }
}
