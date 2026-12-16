//! Temporarily borrow the executing frame for set operations.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
/// Bind a single live frame to the worker's selected ordered and set kernels.
pub trait OrderedSetsBindingServicePort {
    /// Base, literal and union publication selected with the set policy.
    type Outputs: OutputBindingServicePort;
    /// Use the same output implementation for ordinary and restricted runs.
    fn outputs(&self) -> &Self::Outputs;
    /// Policy retained before any frame is opened.
    type Policy;
    /// Keep the same caller choice when the operation resumes.
    fn set_policy(&self) -> &Self::Policy;
    /// Borrow exactly one evaluation when the session is constructed.
    type Session<'scan, 'frame, D, S, P, R>: OrderedSetsServicePort<'scan, 'frame, S>
        + From<(
            &'scan Self::Policy,
            &'scan mut Evaluation<'frame, D, S, P, R>,
        )> + 'scan
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    /// Lend the selected set policy to a union while its ordered readers are live.
    type UnionSession<'scan, 'frame, 'table, D, S, P, R>: OrderedUnionServicePort
        + From<(
            &'scan Self::Policy,
            (
                &'scan mut Evaluation<'frame, D, S, P, R>,
                &'scan [UnionSource<S::Reader<'table>>],
            ),
        )> + 'scan
    where
        Self: 'scan,
        'table: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'table,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

/// A union retains the authored ordinals and readers chosen by the executing worker.
pub trait OrderedUnionServicePort {
    /// Publish the first occurrence of each aligned row in input order.
    ///
    /// # Errors
    /// Returns a fault if the recipe or prepared output does not match the union.
    fn union_many(self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault>;
}
