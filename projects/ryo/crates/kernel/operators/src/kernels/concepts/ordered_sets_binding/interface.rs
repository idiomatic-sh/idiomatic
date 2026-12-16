//! Temporarily borrow the executing frame for set operations.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
/// Bind a single live frame to the worker's selected ordered and set kernels.
pub trait OrderedSetsBindingServicePort {
    /// Keep exclusive frame access through publication or rollback.
    fn bind_sets<'scan, 'frame, D, S, P, R>(
        &'scan self,
        frame: &'scan mut Evaluation<'frame, D, S, P, R>,
    ) -> impl OrderedSetsServicePort<'scan, 'frame, S> + 'scan
    where
        S: Tables + 'frame,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
