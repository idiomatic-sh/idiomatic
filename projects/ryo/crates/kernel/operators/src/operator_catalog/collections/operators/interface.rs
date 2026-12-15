//! Calls on each catalog item and its own typed arguments.

use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;

use ryo_table::table::schema::Shape;

/// Row-free operations supplied by each private kernel item.
///
/// The public preparation and execution ports expose the same ownership boundaries that the item
/// implements inside the crate. A kernel must supply its execution step, including when it delegates
/// preparation to another kernel.
///
/// ```compile_fail,E0046
/// # use ryo_operators::{KernelPrepare, Kernels, OperatorFault, PlanNodeId, PreparedProgram, PreparedStep};
/// # #[derive(Clone)]
/// # struct MissingKernel<K>(K);
/// # impl<K: KernelPrepare> ryo_operators::OperatorShape<ryo_operators::OperatorCall> for MissingKernel<K> {
/// #     fn shape_of(&self, call: &ryo_operators::OperatorCall, shapes: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, OperatorFault> { self.0.shape_of(call,shapes) }
/// # }
/// # impl<K: KernelPrepare> KernelPrepare for MissingKernel<K> {
/// #     fn prepare(&self, p: &PreparedProgram, n: PlanNodeId, shapes: &[&ryo_table::table::schema::Shape],
/// #         kinds: &[ryo_table::table::types::CellWord], words: &mut ryo_symbols::intern::types::Dictionary)
/// #         -> Result<PreparedStep, OperatorFault> {
/// #         self.0.prepare(p, n, shapes, kinds, words)
/// #     }
/// # }
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort, K: KernelPrepare> Kernels<S> for MissingKernel<K> {}
/// ```
///
/// The preparation port requires a recipe even for an operator that never sees input rows.
///
/// ```compile_fail,E0046
/// #[derive(Clone)]
/// struct MissingRecipe;
/// # impl ryo_operators::OperatorShape<ryo_operators::OperatorCall> for MissingRecipe {
/// #     fn shape_of(&self, _: &ryo_operators::OperatorCall, _: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, ryo_operators::OperatorFault> { todo!() }
/// # }
/// impl ryo_operators::KernelPrepare for MissingRecipe {}
/// ```
///
/// A stored row view must expose its cells. Reporting its dimensions alone leaves a method missing.
///
/// ```compile_fail,E0046
/// # use ryo_table::{table::{schema::ColumnNumber,types::{CellKind,Count,RowCount}},stored_read::interface::StoredReadServicePort as StoredRead};
/// struct Dimensions<R>(R);
/// impl<R: StoredRead> StoredRead for Dimensions<R> {
///     fn width(&self) -> Count { self.0.width() }
///     fn kind(&self, col: ColumnNumber) -> CellKind { self.0.kind(col) }
///     fn rows(&self) -> RowCount { self.0.rows() }
/// }
/// ```
///
/// Reading a borrowed cell cannot request an additional table store.
///
/// ```compile_fail,E0050
/// # use ryo_table::{table::{schema::ColumnNumber,types::{CellKind,CellWord,Count,RowCount,RowNumber}},stored_read::interface::StoredReadServicePort as StoredRead, worker_tables::interface::WorkerTablesServicePort as Tables};
/// struct Acquiring<R, S>(R, S);
/// impl<R: StoredRead, S: Tables> StoredRead for Acquiring<R, S> {
/// #   fn width(&self) -> Count { self.0.width() }
/// #   fn kind(&self, col: ColumnNumber) -> CellKind { self.0.kind(col) }
/// #   fn rows(&self) -> RowCount { self.0.rows() }
///     fn cell(&self, row: RowNumber, col: ColumnNumber, _store: &mut S) -> CellWord {
///         self.0.cell(row, col)
///     }
/// }
/// ```
///
/// The node view borrows its worker buffers. Returning the view requires an owner that still lives.
///
/// ```compile_fail,E0515
/// use ryo_operators::{FileBuffers, NodeRows, PlanNodeId, run::service::rows};
/// fn detached<'a, S: ryo_table::worker_tables::interface::WorkerTablesServicePort + 'a>(buffers: FileBuffers<S>, node: PlanNodeId) -> NodeRows<'a, S> {
///     rows(&buffers, node)
/// }
/// ```
pub(crate) trait OperatorsItem {
    /// The stable typed operator identity.
    const NAME: OperatorName;
    /// Read the identity through an opaque item returned by the member factory.
    fn name(&self) -> OperatorName;
    /// Which producer references the caller wrote, retaining order and repetitions.
    fn inputs(&self) -> StepInputs;
    /// Output schema for this call over these source schemas.
    fn shape(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Bind the kernel's reusable recipe against this plan's names.
    fn prepare(
        &self,
        inputs: &[&Shape],
    ) -> Result<crate::operator_catalog::types::SelectedRecipe, OperatorFault>;
}

/// Bind one typed call without cloning the authored arguments.
macro_rules! item {
    ($owner:ident, $name:ident, $arguments:ident) => {
        item!(@impl $owner, $name, $arguments, |_, _| Ok(crate::kernels::concepts::recipe::types::BoundOperation::Read));
    };
    ($owner:ident, $name:ident, $arguments:ident, $bind:expr) => {
        item!(@impl $owner, $name, $arguments, $bind);
    };
    (@impl $owner:ident, $name:ident, $arguments:ident, $bind:expr) => {
        /// Operations on the arguments of this call.
        pub(super) struct $owner<'a>(pub(super) &'a $arguments);

        impl crate::operator_catalog::collections::operators::interface::OperatorsItem for $owner<'_> {
            const NAME: crate::operator_catalog::types::OperatorName = crate::operator_catalog::types::OperatorName::$name;
            fn name(&self) -> crate::operator_catalog::types::OperatorName {
                Self::NAME
            }
            fn inputs(&self) -> crate::operands::types::StepInputs {
                inputs(self.0)
            }
            fn shape(&self, inputs: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, crate::operator_catalog::errors::OperatorFault> {
                shape(self.0, inputs)
            }
            fn prepare(
                &self,
                inputs: &[&ryo_table::table::schema::Shape],
                    ) -> Result<crate::operator_catalog::types::SelectedRecipe, crate::operator_catalog::errors::OperatorFault> {
                ($bind)(self.0, inputs).map(|data| crate::operator_catalog::types::SelectedRecipe::Ready(crate::kernels::concepts::select::service::wrap_step(self.name(), data)))
            }
        }
    };
}

use super::antijoin::types::AntijoinContext;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
/// Run ordinary and restricted antijoin probes.
pub(crate) trait AntijoinKernelServicePort {
    /// Bound arguments supplied for this item.
    type Arguments;
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin(
        &self,
        arguments: &Self::Arguments,
        left: &impl TableColumns,
        right: &impl TableRead,
        shapes: crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes<
            '_,
        >,
        ctx: AntijoinContext<'_>,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

use super::union::types::{UnionColumns, UnionSource};
/// Append and deduplicate aligned materialized inputs.
pub(crate) trait UnionKernelServicePort {
    /// Append inputs in encounter order and deduplicate complete rows once.
    fn union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        sources: &[UnionSource<S::Reader<'_>>],
        layout: UnionColumns<'_>,
        numbers: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort;
}

/// Keep distinct left rows missing from the right input.
pub(crate) trait DifferenceKernelServicePort {
    /// Keep distinct left rows missing from the right input.
    fn difference(
        &self,
        left: &impl TableColumns,
        right: &impl TableColumns,
        order: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Keep distinct left rows found in the right input.
pub(crate) trait IntersectionKernelServicePort {
    /// Keep distinct left rows found in the right input.
    fn intersection(
        &self,
        left: &impl TableColumns,
        right: &impl TableColumns,
        order: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Pair each left row with its nearest eligible peers.
pub(crate) trait AsOfKernelServicePort {
    /// Authored operands of this ordered pair.
    type Arguments;
    /// Pair each left row with its nearest eligible peers.
    fn write_as_of<T>(
        &self,
        arguments: &Self::Arguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        excluded: Option<&[ryo_table::table::types::CellWord]>,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        T: TableColumns;
}

/// Consume later rows once per key in order.
pub(crate) trait OrderedMatchKernelServicePort {
    /// Authored operands of this ordered pair.
    type Arguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match<T>(
        &self,
        arguments: &Self::Arguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        dictionary: &ryo_symbols::intern::types::Dictionary,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        T: TableColumns;
}

/// Write a bound table of symbol literals.
pub(crate) trait RowsKernelServicePort {
    /// Write a bound table of symbol literals.
    fn write_rows(
        &self,
        rows: &[Box<[ryo_symbols::lookup::types::TextId]>],
        out: &mut impl RowWriteServicePort,
    );
}

/// Graph traversal implemented by the worker over its reusable adjacency and search storage.
pub(crate) trait GraphTraversalServicePort {
    /// Walk each partition toward the requested destination class.
    fn reach(
        &self,
        scratch: &mut crate::kernels::schema::GraphScratch,
        endpoints: crate::kernels::schema::Endpoints<'_>,
        partitions: &[ryo_table::table::types::ColumnName],
        input: ShapedInput<'_, impl TableColumns>,
        out: &mut impl RowWriteServicePort,
        destinations: crate::kernels::schema::Destinations,
    ) -> Result<(), OperatorFault>;
    /// Find all vertices belonging to nontrivial cycles or self-edges.
    fn cyclic_vertices(
        &self,
        scratch: &mut crate::kernels::schema::GraphScratch,
        endpoints: crate::kernels::schema::Endpoints<'_>,
        input: ShapedInput<'_, impl TableColumns>,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Classify the input rows by their ordered subtrees.
pub(crate) trait SubtreeClassKernelServicePort {
    /// Authored traversal arguments.
    type Arguments;
    /// Classify the input rows by their ordered subtrees.
    fn write_subtree_class<S>(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableRead,
        related: [&S; 3],
        shapes: &[Shape],
        out: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        S: TableRead;
}

/// Visit roots and edges in the requested depth-first order.
pub(crate) trait OrderedDfsKernelServicePort {
    /// Reusable storage owned by this worker.
    type Scratch;
    /// Authored traversal arguments.
    type Arguments;
    /// Visit roots and edges in the requested depth-first order.
    fn write_ordered_dfs(
        &self,
        arguments: &Self::Arguments,
        roots: ShapedInput<'_, impl TableColumns>,
        edges: ShapedInput<'_, impl TableColumns>,
        out: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
        walk: &mut Self::Scratch,
    ) -> Result<(), OperatorFault>;
}

/// Propagate state transitions from roots over the supplied lattice.
pub(crate) trait WorklistKernelServicePort {
    /// Reusable storage owned by this worker.
    type Scratch;
    /// Authored traversal arguments.
    type Arguments;
    /// Propagate state transitions from roots over the supplied lattice.
    fn write_worklist(
        &self,
        arguments: &Self::Arguments,
        roots: ShapedInput<'_, impl TableColumns>,
        edges: ShapedInput<'_, impl TableColumns>,
        lattice: ShapedInput<'_, impl TableColumns>,
        out: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
        scratch: &mut Self::Scratch,
    ) -> Result<(), OperatorFault>;
}

/// Publish a ready base table according to its ownership and row count.
pub(crate) trait BaseKernelServicePort {
    /// Publish a ready base table according to its ownership and row count.
    fn finish_base<T>(
        &self,
        slot: std::cell::OnceCell<T>,
        rows: ryo_table::table::types::RowCount,
        mark: ryo_table::table::types::Count,
        temporaries: ryo_table::table::types::Count,
        publish: impl FnOnce(super::base::types::BaseTable<T>),
    ) -> Result<(), OperatorFault>;
}

/// Walk a nonempty source over the supplied domain or a native tree domain.
pub(crate) trait AxisKernelServicePort {
    /// Walk a nonempty source over the supplied domain or a native tree domain.
    fn run_axis<T>(
        &self,
        source: &impl TableRead,
        domain: Option<T>,
        walk: impl FnOnce(Option<T>) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: TableRead;
}

/// Apply the bound selection to its nonempty reader set.
pub(crate) trait SelectKernelServicePort {
    /// An empty source eliminates the entire product before any candidates are visited.
    fn select_rows<T>(
        &self,
        inputs: &[T],
        scan: impl FnOnce() -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: TableRead;
}

/// Supply the bindings chosen for schema lookup to the kernel using that catalog.
pub trait OperatorSelection {
    /// The catalog's configured collection.
    type Items;
    /// Borrow the selected operators without performing an observed lookup.
    fn selected_operators(&self) -> &Self::Items;
}

/// Closed collection shared by catalog lookup, logical binding and kernel preparation.
/// Clones supplied to a catalog and kernel must preserve configured behavior. Authored
/// operator names and observation identities remain those of the query vocabulary.
pub trait OperatorBindings<Call> {
    /// Resolve the producers in authored order.
    fn sources(&self, call: &Call) -> StepInputs;
    /// Derive the result shape without entering a second observation window.
    ///
    /// # Errors
    /// Rejects incompatible source schemas or operator arguments.
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Bind a non-select operation to the prepared input schema.
    ///
    /// # Errors
    /// Returns the selected operator’s preparation fault.
    fn bind_item(
        &self,
        call: &Call,
        inputs: &[&Shape],
    ) -> Result<crate::operator_catalog::types::SelectedRecipe, OperatorFault>;
}

/// Resolve an operator schema while preparing a logical graph.
pub trait OperatorShape<Call> {
    /// Compute the output shape of the supplied call.
    ///
    /// # Errors
    /// Returns the shape fault from the selected kernel.
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
}

/// Bind a typed operator through the collection chosen by the worker.
pub(crate) trait OperatorRecipeServicePort<Call> {
    /// Materialize the selected item's exact output with this worker's dictionary.
    fn bind_selected(
        &self,
        selection: crate::operator_catalog::types::SelectedRecipe,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<crate::kernels::concepts::recipe::types::PreparedStep, OperatorFault>;

    /// Compile the recipe for an ordinary catalog call.
    fn bind_item(
        &self,
        call: &Call,
        inputs: &[&Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<crate::kernels::concepts::recipe::types::PreparedStep, OperatorFault>;
}
