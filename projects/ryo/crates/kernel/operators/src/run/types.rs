//! Input refusal and rendering details returned by the worker.
use crate::compare::types::{AnswerBank, Function};
use crate::file_resources::types::OpenFileBytes;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::errors::{OperatorFault, WithheldInput};
use crate::operator_catalog::types::OperatorName;
use crate::prefix::types::PrefixScratch;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::steps::types::{PlanNodeId, RelationInput};
use crate::stops::types::StopAnswer;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::types::{CellWord, Count, RowNumber, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::types::FileColumns;
use std::collections::BTreeMap;
use std::sync::Arc;

/// File-local state saved with its store, even if a kernel moves the whole buffer.
pub(crate) struct FrameSnapshot<T> {
    /// Caller-owned bindings restored on exit.
    pub(super) coloring: FrameColoring,
    /// The caller's protected nodes, saved on the first change.
    pub(super) protection: FrameProtection,
    /// Suspended file-local results.
    pub(crate) original: Vec<FrameSlotEntry<T>>,
    /// Suspended list of live slots.
    pub(super) original_dirty: Vec<FrameSlot>,
    /// Debug history of released slots.
    #[cfg(debug_assertions)]
    pub(super) original_released: FxHashSet<PlanNodeId>,
    /// Cached decisions belonging to the caller.
    pub(super) known: Vec<KnownStop>,
    /// Epoch of the caller's cached decisions.
    pub(super) known_epoch: StopEpoch,
    /// Initial epoch used to detect changes to shared request seeds.
    pub(super) entry_epoch: StopEpoch,
}

/// A unit test can inspect the original driver while lending the matching frame.
#[cfg(test)]
#[derive(Debug)]
pub struct TestFrame<'a, D, S: WorkerTablesServicePort> {
    /// Configured driver on the borrowed worker.
    pub(crate) driver: &'a D,
    /// Scratch owned by the same worker.
    pub(crate) buffers: &'a mut FileBuffers<S>,
}

/// Worker counters across operator evaluations.
#[derive(Clone, Copy, Debug)]
pub struct RunCounts {
    /// Number of step executions.
    pub step_runs: StepCount,
    /// Number of node tables made.
    pub nodes_made: StepCount,
}

/// A completed result that an installer may forward without changing table ownership.
///
/// Only the producer can distinguish a borrowed table from a releasable one.
///
/// ```compile_fail,E0423
/// use ryo_operators::run::types::{NodeTable, Publication};
/// fn forge() { let _ = Publication::<()>(NodeTable::Empty); }
/// ```
#[derive(Debug)]
pub struct Publication<T>(pub(crate) NodeTable<TableHandle<T>>);

/// Storage responsibility of a materialized result in the worker.
#[derive(Debug)]
pub(crate) enum TableHandle<T> {
    /// The worker may return its table to the store.
    Owned(T),
    /// A provider or another node retains the original table.
    Lent(T),
}

/// Number of step runs or completed node materializations observed by a worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepCount(u64);
impl From<u64> for StepCount {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl From<StepCount> for u64 {
    fn from(value: StepCount) -> Self {
        value.0
    }
}

/// A node's rows in a file's buffers.
pub enum NodeRows<R> {
    /// The node was not run in this file, or its rows were released.
    Absent,
    /// The node was determined to have no rows.
    Empty,
    /// The node was run and its rows are held.
    Materialized(R),
}

/// Ownership state of a worker result table.
#[derive(Debug)]
pub enum NodeTable<T> {
    /// No result is retained for this node.
    Absent,
    /// The node was determined to have no rows.
    Empty,
    /// The store owns a completed result table.
    Materialized(T),
}

/// Distinguishes the per-file and cross-file phases.
#[derive(Debug)]
pub enum RunPhase<'a> {
    /// The worker is evaluating rows for this open file.
    File(CellWord),
    /// All file handoffs are available.
    AfterLastFile(AdmittedSubjects<'a>),
}

/// Subjects admitted by the cross-file owner.
#[derive(Debug)]
pub struct AdmittedSubjects<'a>(pub &'a [CellWord]);

/// Field words supplied for the current traversal.
#[derive(Debug)]
pub enum TraversalFieldWords<'a> {
    /// Words common to all files.
    Fixed(&'a [CellWord]),
    /// Field words allocated in the current file dictionary.
    File(&'a [CellWord]),
}

/// Native coverage of a catalog relation.
#[derive(Clone, Copy, Debug)]
pub enum NativeExtent {
    /// The caller supplies an ordinary filled table.
    Filled,
    /// Only elements owned by this file.
    Own,
    /// All elements in the tree.
    Whole,
}

/// Whether this node kind carries source text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum TextCarriage {
    /// The node retains its text.
    Carries,
    /// The node omits text.
    Omitted,
}

/// Borrowed per-file inputs supplied to one single-pass syntax prefix execution.
#[derive(Clone, Copy, Debug)]
pub struct PrefixPassInput<'a> {
    /// Finished syntax tree for the open file.
    pub tree: &'a FileColumns,
    /// Raw UTF-8 source bytes of the open file.
    pub source: OpenFileBytes<'a>,
    /// Dictionary words indexed by grammar `KindBits`.
    pub kind_words: &'a [CellWord],
    /// Dictionary words indexed by grammar `FieldCode`.
    pub field_words: &'a [CellWord],
    /// Per-kind text carriage flags indexed by `KindBits`.
    pub text_kinds: &'a [TextCarriage],
}

/// Result of asking the engine for a fact table.
#[derive(Debug)]
pub enum FactRows<R> {
    /// Borrowed fact rows.
    Lent(R),
    /// Original error from the relation provider.
    Refused(OperatorFault),
}

/// Result of reading a held cross-file input.
#[derive(Debug)]
pub enum HeldRows<R> {
    /// The caller supplied the table.
    Held(R),
    /// The caller withheld this input.
    Withheld(WithheldInput),
}

/// Physical slot index inside a worker's slot-colored [`FileBuffers`] frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FrameSlot(pub u32);

/// Deterministic content fingerprint identifying a [`SlotColoring`] in O(1) without pointer identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ColoringFingerprint(pub u64);

/// Deterministic static liveness coloring mapping each `PlanNodeId` to a reusable [`FrameSlot`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotColoring {
    /// Deterministic hash over `slot_count` and `node_to_slot` for O(1) equality checks.
    pub fingerprint: ColoringFingerprint,
    /// Dense mapping indexed by `PlanNodeId` ordinal (`u32::MAX` sentinel means uncolored).
    pub node_to_slot: Box<[FrameSlot]>,
    /// Number of physical frame slots required across all colored per-file nodes.
    pub slot_count: Count,
}

/// Whether a worker frame uses static slot coloring or identity `PlanNodeId` indexing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FrameColoring {
    /// Identity indexing (`frame[NodeAddress::from(node).0]`) for uncolored or non-canonical runs.
    #[default]
    Identity,
    /// Shared static liveness slot coloring for canonical binding order.
    Colored(Arc<SlotColoring>),
}

/// Whether a physical frame slot is already queued in `WorkerStorage::frame_dirty` for the active file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotDirty {
    /// Slot is not currently listed in `frame_dirty`.
    Clean,
    /// Slot is already listed in `frame_dirty` and will be cleared on file reset.
    Queued,
}

/// One slot inside a worker's file-local frame tagged with its current owner `PlanNodeId`.
#[derive(Debug)]
pub(crate) struct FrameSlotEntry<T> {
    /// Plan node that last populated this slot (`PlanNodeId::from(u32::MAX)` when empty).
    pub owner: PlanNodeId,
    /// Stored table or empty marker for `owner`.
    pub value: NodeTable<TableHandle<T>>,
    /// Whether this physical slot is already tracked in `frame_dirty`.
    pub dirty: SlotDirty,
}

/// One worker's tables, request memo and retained per-node shape preparation.
///
/// Build a worker with [the frame factory](crate::frame_owner::factory::new)
/// using the selected store and instruments. Import
/// `worker_write::interface::WorkerWriteServicePort` and call `worker.writes()`
/// for preparation, writing, packing, population and release. Finish a fill with
/// `FillWriterServicePort::filled`. Prepare a reduced shape to write a prefix.
/// Pass the write loan to callers doing packing instead of treating the worker
/// itself as a `PackTablesServicePort`.
///
/// Use the configured runner for shared store operations. A binding can borrow this
/// opaque state during construction but cannot create or replace it independently.
///
/// ```compile_fail,E0277
/// use ryo_operators::run::types::FileBuffers;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn bypass_owner<S: WorkerTablesServicePort>(store: S) -> FileBuffers<S> {
///     store.into()
/// }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_operators::run::types::FileBuffers;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn extract_store<S: WorkerTablesServicePort>(frame: &FileBuffers<S>) -> &S {
///     AsRef::<S>::as_ref(frame)
/// }
/// ```
pub struct FileBuffers<S: WorkerTablesServicePort> {
    /// The selected store, opened once on this worker thread.
    pub(crate) store: S,
    /// Retained data and scratch belonging to this store.
    pub(crate) scratch: WorkerStorage<S::Table, S::Prepared>,
    /// Saved callers travel with the store. Capacity is reused across restrictions.
    pub(crate) suspended: Vec<FrameSnapshot<S::Table>>,
}

/// Whether this worker has counted this node before, including earlier files.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Materialization {
    /// No prior evaluation counted this node.
    Unseen,
    /// A previous evaluation counted its first materialization.
    Counted,
}

/// Temporary copy when source bytes and dictionary need overlapping access to one resource.
#[derive(Debug, Default)]
pub struct SourceSpelling(pub(crate) Vec<u8>);

/// Output and input projections may have different names, kinds and column counts.
#[derive(Clone, Copy, Debug)]
pub enum WriterSlot {
    /// A node's declared output, also used by a Base forwarding its native source.
    Output(PlanNodeId),
    /// A source projection deduplicated by canonical `Shape`.
    Source,
}

/// Generation stamp invalidating worker stop-answer entries in O(1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StopEpoch(pub u32);

/// Bitmask of `RelationInput` ordinals (`< 64`) that filled with zero rows in this file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EmptyRelationMask(pub u64);

/// Per-file generation bumped when a `RelationInput` ordinal `>= 64` fills with zero rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverflowEpoch(pub u16);

/// Stamped row-free stop answer cached for one plan node in the current file epoch (16 bytes).
#[derive(Clone, Copy)]
pub(crate) struct KnownStop {
    /// Snapshot of `WorkerStorage::empty_fills_mask` observed when caching `Proceed`.
    pub seen_empty_mask: EmptyRelationMask,
    /// Epoch matching `WorkerStorage::known_epoch` when valid.
    pub epoch: StopEpoch,
    /// Snapshot of `WorkerStorage::empty_fills_overflow` observed when caching `Proceed`.
    pub seen_overflow: OverflowEpoch,
    /// Cached stop decision for this node.
    pub answer: StopAnswer,
}

/// Deduplicated index into `WorkerStorage::prepared_shapes` for one canonical `Shape`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PreparedShapeId(pub(crate) usize);

/// Protection is inherited by restricted frames. Save it only on the first
/// change in each scope so ordinary restricted reads copy no node sets.
pub(crate) enum FrameProtection {
    /// The current frame has no caller.
    Root,
    /// The current frame still uses the caller's set.
    Inherited,
    /// Restore the caller's set when the current frame closes.
    Saved(FxHashSet<PlanNodeId>),
}

/// Bitmask of logical columns read by a downstream selection (bit `i` = column `i`; all bits set for `>= 64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColumnMask(pub u64);

impl ColumnMask {
    /// Every column is required.
    pub const ALL: Self = Self(u64::MAX);
    /// No columns are required.
    pub const EMPTY: Self = Self(0);
}

/// Cached grammar-kind bounds summary for the active file's syntax tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TreeKindsValidity {
    /// Not yet scanned on the active file.
    #[default]
    Unchecked,
    /// The active tree contains no grammar kinds.
    Empty,
    /// The highest grammar kind code present in the active tree.
    MaxKind(u16),
}

/// Cached source-span bounds validation for text-carrying nodes of the active file's tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TreeSpanValidity {
    /// Not yet validated for this extent on the active file.
    #[default]
    Unchecked,
    /// Every `AsWritten` text-carrying node span in this extent lies within `source`.
    Valid,
    /// At least one `AsWritten` text-carrying node span in this extent is invalid.
    Invalid,
}

/// Retained execution state. Table and schema values belong to the worker's store.
/// Monotonic file-scoped epoch for O(1) invalidation of cached element text words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileTextEpoch(pub(crate) u32);

/// One epoch-stamped interned text word slot in [`ElementWordCache`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElementWordSlot {
    /// File text epoch when `word` was populated.
    pub(crate) epoch: FileTextEpoch,
    /// Cached interned dictionary word for this AST position.
    pub(crate) word: CellWord,
}

/// Per-file cache of interned AST element text words indexed by `Position`.
#[derive(Debug, Default)]
pub(crate) struct ElementWordCache {
    /// Active epoch (starts at 1; bumped on each file transition without clearing `slots`).
    pub(crate) epoch: FileTextEpoch,
    /// Cached `(epoch, word)` pairs indexed by element ordinal.
    pub(crate) slots: Vec<ElementWordSlot>,
}

/// Per-worker storage for one active file frame, retained scratch buffers, and request constants.
pub struct WorkerStorage<T, P> {
    /// Published tables for the open file, indexed by physical [`FrameSlot`] when colored.
    pub(crate) frame: Vec<FrameSlotEntry<T>>,
    /// Physical frame slots written during the current file for sparse O(touched) reset.
    pub(crate) frame_dirty: Vec<FrameSlot>,
    /// Active frame slot coloring (shared `Arc<SlotColoring>` in canonical order, or `Identity`).
    pub(crate) coloring: FrameColoring,
    /// Debug-only tracker catching any use-after-release of a statically released per-file node.
    #[cfg(debug_assertions)]
    pub(crate) released_nodes: FxHashSet<PlanNodeId>,
    /// Epoch-stamped row-free stop answers by plan node.
    pub(crate) known: Vec<KnownStop>,
    /// Active epoch stamp for `known` (advanced in O(1) on file/seed resets).
    pub(crate) known_epoch: StopEpoch,
    /// Bitmask of `RelationInput` ordinals (`< 64`) that filled with zero rows in this file.
    pub(crate) empty_fills_mask: EmptyRelationMask,
    /// Generation bumped whenever a `RelationInput` ordinal `>= 64` fills with zero rows in this file.
    pub(crate) empty_fills_overflow: OverflowEpoch,
    /// Relations populated for this file.
    pub(crate) fills: FxHashSet<RelationInput>,
    /// Successful fills whose first table loan failed. Allocated only on the error path.
    pub(crate) pending_loans: Vec<RelationInput>,
    /// Request-lifetime results kept across file transitions (sparse deterministic map).
    pub(crate) constants: BTreeMap<PlanNodeId, NodeTable<TableHandle<T>>>,
    /// Nodes whose consumers require a full materialized result (sparse set).
    pub(crate) protected: FxHashSet<PlanNodeId>,
    /// Protection to restore along with the original physical slots.
    pub(crate) frame_protection: FrameProtection,
    /// Observable node and kernel execution totals.
    pub(crate) counts: RunCounts,
    /// Nodes counted as produced by this worker, across files.
    pub(crate) made: Vec<Materialization>,
    /// Worker-local forks of prepared matchers, retained between files.
    pub(crate) steps: Vec<Option<Arc<PreparedStep>>>,
    /// Lock-free 2-bit-per-`TextId` answer pages for worker-retained regex and glob matchers.
    pub(crate) answers: AnswerBank,
    /// Lazy byte offsets of physical line starts in this file.
    pub(crate) lines: Vec<Count>,
    /// Cached empty-string dictionary word for the active file (avoids repeated `intern_word(&[])`).
    pub(crate) empty_word: Option<CellWord>,
    /// Per-file epoch-stamped cache of interned AST element text words indexed by `Position`.
    pub(crate) element_words: ElementWordCache,
    /// Cached grammar-kind bounds check for the active file's syntax tree.
    pub(crate) tree_kinds_valid: TreeKindsValidity,
    /// Cached token-span bounds check per visible extent (`[Own, Whole]`) on the active file.
    pub(crate) tree_spans_valid: [TreeSpanValidity; 2],
    /// Cached `Places` coordinate-span bounds check per visible extent (`[Own, Whole]`) on the active file.
    pub(crate) places_spans_valid: [TreeSpanValidity; 2],
    /// Reusable physical source bytes for native text extraction.
    pub(crate) spelling: SourceSpelling,
    /// Project compares its column keys against the original rows.
    pub(crate) projected: DistinctRows,
    /// Scratch row ordinals for indexed gathers.
    pub(crate) numbers: Vec<RowNumber>,
    /// Reusable finite-lattice evaluation scratch.
    pub(crate) worklist: WorkQueue,
    /// Reusable depth-first traversal scratch.
    pub(crate) ordered_walk: Walk,
    /// Worker-local adjacency and reachability scratch.
    pub(crate) graph: GraphScratch,
    /// Deduplicated store-specific prepared writer schemas keyed by canonical `Shape`.
    pub(crate) prepared_shapes: Vec<P>,
    /// Canonical column-list key to deduplicated `PreparedShapeId` index (~20-80 unique schemas per worker).
    pub(crate) shape_index: FxHashMap<Box<[ShapeColumn]>, PreparedShapeId>,
    /// Sparse mapping from prepared plan node to its deduplicated `PreparedShapeId`.
    pub(crate) prepared: FxHashMap<PlanNodeId, PreparedShapeId>,
    /// Kernel-owned input materializations awaiting release when their readers leave scope.
    pub(crate) temporaries: Vec<T>,
    /// Lazily boxed worker-local scratch for fused single-pass syntax prefix execution.
    /// Remains `None` (8 bytes) on host buffers and non-syntax runs with zero prefix matchers.
    pub(crate) prefix: Option<Box<PrefixScratch>>,
}

/// Closed set of measurement points emitted by the operators crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OperatorsPoint {
    /// Around one `prepare` call.
    Prepare,
    /// Preparing one operator step.
    PrepareStep(OperatorName),
    /// Binding one scalar comparison function.
    Bind(Function),
    /// Deriving an operator's output shape.
    Shape,
    /// One external request, including its recursive producers.
    WorkerRun,
    /// Suspend the caller's file-local tables for a restricted evaluation.
    WorkerRestrict,
    /// Installing an external request table in the worker frame.
    WorkerFrame,
    /// Publishing a dictionary into a previously unbound slot.
    WorkerWords,
    /// Around a node asked of `run`.
    Run,
    /// Publish a finished table into its frame or request scope.
    Install,
    /// Borrow the active file and bind its stop policy.
    StopBinding,
    /// Pair a decision policy with the worker prefix matcher.
    StopPolicy,
    /// Around one `StopFileServicePort::stopped` decision.
    Stop,
    /// Around `PlanInputsServicePort::fill`.
    Fill,
    /// Executing one kernel.
    Kernel(OperatorName),
    /// Probing the keyed partner of an antijoin.
    Probe,
    /// Probing a partner during select.
    Band,
    /// Building reachable adjacency for a seeded join or closure.
    Adjacency,
    /// Rendering syntax rows.
    Render,
}

/// Closed set of measurement count names emitted by the operators crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OperatorsCount {
    /// Rows read by one kernel invocation or logical nodes presented for binding.
    RowsIn,
    /// Rows returned by a kernel, provider, or bound nodes returned.
    RowsOut,
}

/// Closed set of measurement outcome names emitted by the operators crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OperatorsOutcome {
    /// The node can be skipped on this file.
    Empty,
    /// The worker must continue with this node.
    Proceed,
}
