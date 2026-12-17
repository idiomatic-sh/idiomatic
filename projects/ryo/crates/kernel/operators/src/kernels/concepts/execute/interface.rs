//! Methods that dispatch a prepared step to its physical kernels.
use super::schema::PullRequest;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::operator_catalog::types::RenderSyntaxArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Execute a standard prepared row-kernel step.
pub trait ExecuteSessionServicePort<'frame> {
    /// Verify that `step` matches the node's operation and that the worker has prepared its output shape.
    ///
    /// # Errors
    /// Rejects a mismatched operation or unprepared worker.
    fn check_step_ready(&mut self, step: &PreparedStep)
    -> Result<&'frame BoundNode, OperatorFault>;
    /// Decide the next input pull needed for a standard operator given `primary` and `extras`.
    ///
    /// # Errors
    /// Rejects inconsistent input ordinals.
    fn next_pull(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
    ) -> Result<PullRequest, OperatorFault>;
    /// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
    ///
    /// # Errors
    /// Returns a fault for missing schemas or failed rendering.
    fn run_render(
        &mut self,
        node: &BoundNode,
        args: &RenderSyntaxArguments,
    ) -> Result<(), OperatorFault>;

    /// Run a unary operator over its already-opened primary `source` reader and publish its result.
    ///
    /// # Errors
    /// Rejects missing inputs and invalid unary bindings.
    fn run_unary(&mut self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault>;
    /// Execute a standard operator over its already-opened `primary` and stack-held `extras` readers.
    ///
    /// # Errors
    /// Reports input, execution or publication failures.
    fn run_standard(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        step: &PreparedStep,
    ) -> Result<(), OperatorFault>;
    /// Run `Axis` over its already-opened primary `source` and optional `domain` / `edge_rows`.
    ///
    /// # Errors
    /// Rejects missing edge data and invalid axis bindings.
    fn publish_axis(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault>;
}

/// Select standard dispatch before binding any physical inputs.
pub trait ExecuteServicePort: Clone + Send + Sync {
    /// State selected before the first pull.
    type Policy<'a>
    where
        Self: 'a;
    /// Retain the caller's recorder and traversal policy across transitions.
    fn step_policy(&self) -> Self::Policy<'_>;
    /// Exclusive loan for one transition of the standard pull loop.
    type Session<'a, 'p, 'r, 'frame, T, D, S, P, R>: ExecuteSessionServicePort<'frame>
        + From<(
            Self::Policy<'a>,
            &'a T,
            &'a mut Evaluation<'frame, D, S, P, R>,
            Option<&'a S::Reader<'p>>,
            [Option<S::Reader<'r>>; 3],
        )> + 'a
    where
        Self: 'a,
        'frame: 'a,
        T: PhysicalBindingsServicePort + 'a,
        D: 'frame,
        S: Tables + 'frame + 'p + 'r,
        'p: 'a,
        'r: 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}
