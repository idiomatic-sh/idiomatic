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
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
/// Run ordinary and restricted antijoin probes.
pub(crate) trait AntijoinKernelServicePort {
    /// Bound arguments supplied for this item.
    type Arguments;
    /// Exclude a left row when the right-hand store finds its complete key.
    fn antijoin(
        &self,
        arguments: &Self::Arguments,
        left: &impl TableColumns,
        right: &impl TableRead,
        left_shape: &Shape,
        right_shape: &Shape,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
    /// Exclude a left row when the right-hand store finds its complete key, with optional `File` elision.
    fn antijoin_with_elision(
        &self,
        arguments: &Self::Arguments,
        left: &impl TableColumns,
        right: &impl TableRead,
        shapes: crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes<
            '_,
        >,
        file_domain: FileDomain,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin_with_context(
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

use crate::run::concepts::resources::interface::Resources;
/// Expand pattern captures on a materialized source.
pub(crate) trait CaptureKernelServicePort {
    /// Execution phase supplied by the worker.
    type Phase<'a>;
    /// Bound arguments supplied for this item.
    type Arguments;
    /// Enumerate capture slots and intern the matching spellings for this file.
    fn capture(
        &self,
        arguments: &Self::Arguments,
        source: &impl TableColumns,
        shape: &Shape,
        phase: &Self::Phase<'_>,
        resources: &mut impl Resources,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Project and deduplicate rows from a bound input.
pub(crate) trait ProjectKernelServicePort {
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project<W>(
        &self,
        source: &impl TableColumns,
        selected: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut W,
        seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
        kept: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<(), OperatorFault>
    where
        W: RowWriteServicePort;
}

use super::union::types::UnionSource;
/// Append and deduplicate aligned materialized inputs.
pub(crate) trait UnionKernelServicePort {
    /// Append both inputs in encounter order and deduplicate complete rows in the store.
    fn union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        lhs: &impl TableColumns,
        rhs: &impl TableColumns,
        right_columns: &[ryo_table::table::schema::ColumnNumber],
        numbers: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// Append all non-empty union inputs in encounter order and deduplicate complete rows once.
    fn append_union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        width: ryo_table::table::types::Count,
        sources: &[UnionSource<&S::Reader<'_>>],
        column_mappings: &[ryo_table::table::schema::ColumnNumber],
        numbers: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort;
}

/// Append authored constants to the existing row columns.
pub(crate) trait ExtendKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append authored constants to the existing row columns.
    fn extend(
        &self,
        arguments: &Self::Arguments,
        count: ryo_table::table::types::RowCount,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Compute per-partition rank and change in positional order, then emit rows in source order.
pub(crate) trait OrderKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Compute per-partition rank and change in positional order, then emit rows in source order.
    fn order(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Append the interval between the two spans in the caller’s written order.
pub(crate) trait SpanBetweenKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append the interval between the two spans in the caller’s written order.
    fn span_between(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        source_len: ryo_table::table::types::Count,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Append both endpoints; splitting a stored span does not need the original file.
pub(crate) trait SpanBoundsKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append both endpoints; splitting a stored span does not need the original file.
    fn span_bounds(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Append rewritten text IDs through the current worker dictionary.
pub(crate) trait ReplaceKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append rewritten text IDs through the current worker dictionary.
    fn replace(
        &self,
        arguments: &Self::Arguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Count in first-encounter group order, optionally counting distinct raw values.
pub(crate) trait GroupCountKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Count in first-encounter group order, optionally counting distinct raw values.
    fn group_count(
        &self,
        source: &impl TableColumns,
        shape: &Shape,
        arguments: &Self::Arguments,
        file_domain: FileDomain,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// For each first distinct row, append the number of distinct rows in its group at a lower order.
pub(crate) trait GroupOrdinalKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// For each first distinct row, append the number of distinct rows in its group at a lower order.
    fn group_ordinal(
        &self,
        source: &impl TableColumns,
        shape: &Shape,
        arguments: &Self::Arguments,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
pub(crate) trait GroupDigestKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
    fn group_digest(
        &self,
        source: &impl TableColumns,
        shape: &Shape,
        arguments: &Self::Arguments,
        resources: &mut impl Resources,
        file: ryo_table::table::types::CellWord,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Write each segment prefix in the order it occurs in the spelling.
pub(crate) trait PrefixesKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Write each segment prefix in the order it occurs in the spelling.
    fn prefixes(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Emit the requested word forms for each text or path in encounter order.
pub(crate) trait WordsKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Emit the requested word forms for each text or path in encounter order.
    fn words(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Publish rows with a known spelling and append their first matching rank.
pub(crate) trait RankKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Publish rows with a known spelling and append their first matching rank.
    fn rank(
        &self,
        arguments: &Self::Arguments,
        ranks: &Result<super::rank::types::RankLayers, OperatorFault>,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Search the checked span in each input row and publish matches in physical order.
pub(crate) trait SourceMatchesKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Search the checked span in each input row and publish matches in physical order.
    fn source_matches(
        &self,
        arguments: &Self::Arguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        source: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Render each row at its source position and forward rows within the configured display width.
pub(crate) trait FitsRenderedKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Render each row at its source position and forward rows within the configured display width.
    fn fits_rendered(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Retain every row tied for the minimum signed order in its group.
pub(crate) trait GroupMinKernelServicePort {
    /// Select every tied row at the requested end of each group.
    fn extreme(
        &self,
        source: &impl TableColumns,
        shape: &Shape,
        arguments: &Self::Arguments,
        order_by: crate::operands::types::SortDirection,
        file_domain: FileDomain,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
    /// Grouping keys and signed order column.
    type Arguments;
    /// Retain every row tied for the minimum signed order in its group.
    fn group_min(
        &self,
        source: &impl TableColumns,
        shape: &Shape,
        arguments: &Self::Arguments,
        file_domain: FileDomain,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Retain every row tied for the maximum signed order in its group.
pub(crate) trait GroupMaxKernelServicePort {
    /// Grouping keys and signed order column.
    type Arguments;
    /// Retain every row tied for the maximum signed order in its group.
    fn group_max(
        &self,
        source: &impl TableColumns,
        shape: &Shape,
        arguments: &Self::Arguments,
        file_domain: FileDomain,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Keep distinct left rows missing from the right input.
pub(crate) trait DifferenceKernelServicePort {
    /// Keep left rows according to a membership probe.
    fn members(
        &self,
        left: &impl TableColumns,
        right: &impl TableColumns,
        order: &[ryo_table::table::schema::ColumnNumber],
        expected: ryo_table::table::types::RowHit,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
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

/// Emit all reachable endpoints per graph partition.
pub(crate) trait ClosureKernelServicePort {
    /// Endpoints and graph keys supplied by the caller.
    type Arguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(
        &self,
        arguments: &Self::Arguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        source: &impl TableColumns,
        shape: &Shape,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Emit reachable fixed points per graph partition.
pub(crate) trait FollowKernelServicePort {
    /// Endpoints and graph keys supplied by the caller.
    type Arguments;
    /// Emit reachable fixed points per graph partition.
    fn follow(
        &self,
        arguments: &Self::Arguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        source: &impl TableColumns,
        shape: &Shape,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
}

/// Emit the members of cyclic components.
pub(crate) trait CyclesKernelServicePort {
    /// Endpoints and graph keys supplied by the caller.
    type Arguments;
    /// Emit the members of cyclic components.
    fn cycles(
        &self,
        arguments: &Self::Arguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        source: &impl TableColumns,
        shape: &Shape,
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

/// Execute a single batch against the worker's syntax renderer.
pub(crate) trait RenderSyntaxKernelServicePort {
    /// Authored node, context and output field.
    type Arguments;
    /// Request syntax renderings as a batch, keeping their input row order.
    fn render_syntax(
        &self,
        arguments: &Self::Arguments,
        input: &impl TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>;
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
