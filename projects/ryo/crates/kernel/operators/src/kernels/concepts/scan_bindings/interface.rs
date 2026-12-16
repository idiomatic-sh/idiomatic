//! Reader and writer bindings for the live worker.
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::keyed::interface::KeyedServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelServicePort;

/// Select the service that opens each kind of physical scan.
pub trait ScanBindingsServicePort: Clone + Send + Sync {
    /// Hierarchy traversal.
    type Axis: AxisBindingServicePort;
    /// Borrow the caller-selected hierarchy traversal.
    fn hierarchy(&self) -> &Self::Axis;
    /// Single-input dispatch.
    type Unary: UnaryBindingServicePort;
    /// Borrow the caller-selected single-input dispatch.
    fn single_source(&self) -> &Self::Unary;
    /// Paired column binding.
    type Paired: PairedBindingServicePort;
    /// Borrow the caller-selected paired column binding.
    fn paired_columns(&self) -> &Self::Paired;
    /// Ordered and set operations.
    type Sets: OrderedSetsBindingServicePort;
    /// Borrow the caller-selected ordered and set operations.
    fn sets(&self) -> &Self::Sets;
    /// Selection scan.
    type Selection: SelectionBindingServicePort;
    /// Borrow the caller-selected selection scan.
    fn selection(&self) -> &Self::Selection;
    /// Recognition policy for restricted producer probes.
    type Keyed: KeyedServicePort;
    /// Use the same policy when a suspended probe resumes.
    fn keyed(&self) -> &Self::Keyed;
    /// Policy for consulting and restricting a closed partition.
    type Partitions: PartitionBindingServicePort;
    /// Borrow the same policy when a suspended probe resumes.
    fn partitions(&self) -> &Self::Partitions;
    /// Ordered traversal over roots and edges.
    type Ordered: OrderedDfsKernelServicePort;
    /// Borrow the traversal configured for this worker.
    fn ordered(&self) -> &Self::Ordered;
    /// Finite lattice, frontier and column bindings.
    type Worklist: WorklistKernelServicePort;
    /// Retain the selected propagation strategy for the worker.
    fn worklist(&self) -> &Self::Worklist;
}

/// Traversal algorithms chosen independently of the per-file readers.
#[derive(Clone, Debug)]
pub struct TraversalPolicies<Axis, Ordered, Worklist> {
    /// Follow a hierarchy axis.
    pub hierarchy: Axis,
    /// Visit children in edge order.
    pub ordered: Ordered,
    /// Propagate state transitions.
    pub worklist: Worklist,
}

/// Policies for recognizing a restricted producer and reading its partitions.
#[derive(Clone, Debug)]
pub struct ProbePolicies<Keyed, Partitions> {
    /// Decide whether keys can restrict the producer.
    pub keyed: Keyed,
    /// Consult and materialize closed partitions.
    pub partitions: Partitions,
}
