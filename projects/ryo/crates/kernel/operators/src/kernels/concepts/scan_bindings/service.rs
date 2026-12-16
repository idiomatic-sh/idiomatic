//! Retain the selected scan implementations for the lifetime of this worker.
use super::interface::ScanBindingsServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use instrumentation::Instruments;

/// The caller's physical scan bindings.
#[derive(Clone)]
pub(super) struct ScanBindingsService<I, Axis, Unary, Paired, Sets, Selection> {
    /// Recorder selected by the worker composition root.
    instruments: I,
    /// Hierarchy traversal.
    hierarchy: Axis,
    /// Single-input dispatch.
    single_source: Unary,
    /// Paired column binding.
    paired_columns: Paired,
    /// Ordered and set operations.
    sets: Sets,
    /// Selection scan.
    selection: Selection,
}
impl<I: Instruments, Axis, Unary, Paired, Sets, Selection>
    ScanBindingsService<I, Axis, Unary, Paired, Sets, Selection>
{
    /// Store each selected binder once.
    pub(super) const fn new(
        instruments: I,
        hierarchy: Axis,
        single_source: Unary,
        paired_columns: Paired,
        sets: Sets,
        selection: Selection,
    ) -> Self {
        Self {
            instruments,
            hierarchy,
            single_source,
            paired_columns,
            sets,
            selection,
        }
    }
}
impl<
    I: Instruments,
    Axis: AxisBindingServicePort + Clone + Send + Sync,
    Unary: UnaryBindingServicePort + Clone + Send + Sync,
    Paired: PairedBindingServicePort + Clone + Send + Sync,
    Sets: OrderedSetsBindingServicePort + Clone + Send + Sync,
    Selection: SelectionBindingServicePort + Clone + Send + Sync,
> ScanBindingsServicePort for ScanBindingsService<I, Axis, Unary, Paired, Sets, Selection>
{
    type Axis = Axis;
    fn hierarchy(&self) -> &Axis {
        &self.hierarchy
    }
    type Unary = Unary;
    fn single_source(&self) -> &Unary {
        self.instruments
            .measure_leaf(concat!(module_path!(), stringify!(::single_source)).into(), || {
                &self.single_source
            })
    }
    type Paired = Paired;
    fn paired_columns(&self) -> &Paired {
        &self.paired_columns
    }
    type Sets = Sets;
    fn sets(&self) -> &Sets {
        &self.sets
    }
    type Selection = Selection;
    fn selection(&self) -> &Selection {
        &self.selection
    }
}
