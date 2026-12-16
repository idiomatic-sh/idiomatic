//! Reader and writer bindings for the live worker.
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;

/// Select the service that opens each kind of physical scan.
pub trait ScanBindingsServicePort: Clone + Send + Sync {
    /// Grouping for selection paths.
    type Groups: RowGroupsServicePort;
    /// Retain one grouping strategy across scans.
    fn row_groups(&self) -> &Self::Groups;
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
}
