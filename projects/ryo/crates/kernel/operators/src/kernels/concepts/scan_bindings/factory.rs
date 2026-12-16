//! Keep the scan implementations selected at the edge.
use super::interface::ScanBindingsServicePort;
use super::service::ScanBindingsService;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;

/// Use the supplied bindings for all file and step loans on this worker.
pub fn new<Axis, Unary, Paired, Sets, Selection, G>(
    hierarchy: Axis,
    single_source: Unary,
    paired_columns: Paired,
    sets: Sets,
    selection: Selection,
    groups: G,
) -> impl ScanBindingsServicePort
where
    Axis: AxisBindingServicePort + Clone + Send + Sync,
    Unary: UnaryBindingServicePort + Clone + Send + Sync,
    Paired: PairedBindingServicePort + Clone + Send + Sync,
    Sets: OrderedSetsBindingServicePort + Clone + Send + Sync,
    Selection: SelectionBindingServicePort + Clone + Send + Sync,
    G: RowGroupsServicePort + Clone + Send + Sync,
{
    ScanBindingsService::new(
        hierarchy,
        single_source,
        paired_columns,
        sets,
        selection,
        groups,
    )
}
