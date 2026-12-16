//! Temporarily borrow the executing frame for set operations.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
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
}
