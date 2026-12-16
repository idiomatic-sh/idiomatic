//! Retain the selected scan implementations for the lifetime of this worker.
use super::interface::ScanBindingsServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;

/// The caller's physical scan bindings.
#[derive(Clone)]
pub(super) struct ScanBindingsService<Axis, Unary, Paired, Sets, Selection, G> {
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
    /// Grouping for selections.
    groups: G,
}
impl<Axis, Unary, Paired, Sets, Selection, G>
    ScanBindingsService<Axis, Unary, Paired, Sets, Selection, G>
{
    /// Store each selected binder once.
    pub(super) const fn new(
        hierarchy: Axis,
        single_source: Unary,
        paired_columns: Paired,
        sets: Sets,
        selection: Selection,
        groups: G,
    ) -> Self {
        Self {
            hierarchy,
            single_source,
            paired_columns,
            sets,
            selection,
            groups,
        }
    }
}
impl<
    Axis: AxisBindingServicePort + Clone + Send + Sync,
    Unary: UnaryBindingServicePort + Clone + Send + Sync,
    Paired: PairedBindingServicePort + Clone + Send + Sync,
    Sets: OrderedSetsBindingServicePort + Clone + Send + Sync,
    Selection: SelectionBindingServicePort + Clone + Send + Sync,
    G: RowGroupsServicePort + Clone + Send + Sync,
> ScanBindingsServicePort for ScanBindingsService<Axis, Unary, Paired, Sets, Selection, G>
{
    type Groups = G;
    fn row_groups(&self) -> &G {
        &self.groups
    }
    type Axis = Axis;
    fn hierarchy(&self) -> &Axis {
        &self.hierarchy
    }
    type Unary = Unary;
    fn single_source(&self) -> &Unary {
        &self.single_source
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
