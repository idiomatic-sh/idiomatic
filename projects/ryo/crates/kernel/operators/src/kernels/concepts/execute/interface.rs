//! Methods that dispatch a prepared step to its physical kernels.
use super::schema::PullRequest;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::operator_catalog::types::RenderSyntaxArguments;
use crate::prepare::types::BoundNode;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Execute a standard prepared row-kernel step.
pub(crate) trait ExecuteServicePort<'scope, 'frame, S: Tables> {
    /// Verify that `step` matches the node's operation and that the worker has prepared its output shape.
    fn check_step_ready(&mut self, step: &PreparedStep)
    -> Result<&'frame BoundNode, OperatorFault>;
    /// Decide the next input pull needed for a standard operator given `primary` and `extras`.
    fn next_pull(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        primary: Option<&S::Reader<'_>>,
        extras: &[Option<S::Reader<'_>>; 3],
    ) -> Result<Option<PullRequest>, OperatorFault>;
    /// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
    fn run_render(
        &mut self,
        node: &BoundNode,
        args: &RenderSyntaxArguments,
        source: &S::Reader<'_>,
    ) -> Result<(), OperatorFault>;

    /// Run a unary operator over its already-opened primary `source` reader and publish its result.
    fn run_unary(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        primary: Option<&S::Reader<'_>>,
    ) -> Result<(), OperatorFault>;
    /// Execute a standard operator over its already-opened `primary` and stack-held `extras` readers.
    fn run_standard<'r>(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        step: &PreparedStep,
        primary: Option<&S::Reader<'_>>,
        extras: [Option<S::Reader<'r>>; 3],
    ) -> Result<(), OperatorFault>
    where
        S: 'r;
    /// Run `Axis` over its already-opened primary `source` and optional `domain` / `edge_rows`.
    fn publish_axis<'r>(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
        source: &S::Reader<'_>,
        domain: Option<S::Reader<'r>>,
        edge_rows: Option<S::Reader<'r>>,
    ) -> Result<(), OperatorFault>
    where
        S: 'r;
}
