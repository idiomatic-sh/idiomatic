//! Retain the selected scan implementations for the lifetime of this worker.
use super::interface::ScanBindingsServicePort;
use super::interface::{ProbePolicies, TraversalPolicies};
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::keyed::interface::KeyedServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelServicePort;
use instrumentation::Instruments;

/// The caller's physical scan bindings.
#[derive(Clone)]
pub(super) struct ScanBindingsService<
    I,
    Axis,
    Unary,
    Paired,
    Sets,
    Selection,
    Keyed,
    Partitions,
    Ordered,
    Worklist,
> {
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
    /// Binding for keyed probes and ordered gather operations.
    probes: ProbePolicies<Keyed, Partitions>,
    /// Ordered traversal chosen at construction.
    ordered: Ordered,
    /// Worklist algorithms bound at worker construction.
    worklist: Worklist,
}
impl<I: Instruments, Axis, Unary, Paired, Sets, Selection, Keyed, Partitions, Ordered, Worklist>
    ScanBindingsService<
        I,
        Axis,
        Unary,
        Paired,
        Sets,
        Selection,
        Keyed,
        Partitions,
        Ordered,
        Worklist,
    >
{
    /// Store each selected binder once.
    pub(super) fn new(
        instruments: I,
        traversals: TraversalPolicies<Axis, Ordered, Worklist>,
        single_source: Unary,
        paired_columns: Paired,
        sets: Sets,
        selection: Selection,
        probes: ProbePolicies<Keyed, Partitions>,
    ) -> Self {
        Self {
            instruments,
            hierarchy: traversals.hierarchy,
            single_source,
            paired_columns,
            sets,
            selection,
            probes,
            ordered: traversals.ordered,
            worklist: traversals.worklist,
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
    Keyed: KeyedServicePort + Clone + Send + Sync,
    Partitions: PartitionBindingServicePort + Clone + Send + Sync,
    Ordered: OrderedDfsKernelServicePort,
    Worklist: WorklistKernelServicePort,
> ScanBindingsServicePort
    for ScanBindingsService<
        I,
        Axis,
        Unary,
        Paired,
        Sets,
        Selection,
        Keyed,
        Partitions,
        Ordered,
        Worklist,
    >
{
    type Axis = Axis;
    fn hierarchy(&self) -> &Axis {
        &self.hierarchy
    }
    type Unary = Unary;
    fn single_source(&self) -> &Unary {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::single_source)).into(),
            || &self.single_source,
        )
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
    type Keyed = Keyed;
    fn keyed(&self) -> &Keyed {
        &self.probes.keyed
    }
    type Partitions = Partitions;
    fn partitions(&self) -> &Self::Partitions {
        &self.probes.partitions
    }
    type Ordered = Ordered;
    fn ordered(&self) -> &Ordered {
        &self.ordered
    }
    type Worklist = Worklist;
    fn worklist(&self) -> &Worklist {
        &self.worklist
    }
}
