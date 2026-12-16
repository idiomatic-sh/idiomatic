//! Keep the scan implementations selected at the edge.
use super::interface::ScanBindingsServicePort;
use super::interface::TraversalPolicies;
use super::service::ScanBindingsService;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use instrumentation::Instruments;

/// Use the supplied bindings for all file and step loans on this worker.
pub fn new<I, Axis, Unary, Paired, Sets, Selection, Partitions, Worklist>(
    instruments: I,
    traversals: TraversalPolicies<Axis, Worklist>,
    single_source: Unary,
    paired_columns: Paired,
    sets: Sets,
    selection: Selection,
    partitions: Partitions,
) -> impl ScanBindingsServicePort<
    Axis = Axis,
    Unary = Unary,
    Paired = Paired,
    Sets = Sets,
    Selection = Selection,
    Partitions = Partitions,
    Worklist = Worklist,
>
where
    I: Instruments,
    Axis: AxisBindingServicePort + Clone + Send + Sync,
    Unary: UnaryBindingServicePort + Clone + Send + Sync,
    Paired: PairedBindingServicePort + Clone + Send + Sync,
    Sets: OrderedSetsBindingServicePort + Clone + Send + Sync,
    Selection: SelectionBindingServicePort + Clone + Send + Sync,
    Partitions: PartitionBindingServicePort + Clone + Send + Sync,
    Worklist: WorklistKernelServicePort,
{
    ScanBindingsService::new(
        instruments,
        traversals,
        single_source,
        paired_columns,
        sets,
        selection,
        partitions,
    )
}
