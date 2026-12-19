//! Execute the configured hierarchy traversal.
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::prepare::types::BoundNode;

/// Walk a nonempty source over the supplied domain or a native tree domain.
pub(crate) trait AxisKernelServicePort<'scan> {
    /// Run one measured walk with the selected worker.
    fn run_axis(
        self,
        plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault>;
}
