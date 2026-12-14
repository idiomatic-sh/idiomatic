//! Input refusal and rendering details returned by the worker.

use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::errors::WithheldInput;

/// Worker counters across operator evaluations.
#[derive(Clone, Copy, Debug)]
pub struct RunCounts {
    /// Number of step executions.
    pub step_runs: StepCount,
    /// Number of node tables made.
    pub nodes_made: StepCount,
}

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
pub enum NodeRows<'b, S: ryo_table::Tables + 'b> {
    /// The node was not run in this file, or its rows were released.
    Absent,
    /// The node was determined to have no rows.
    Empty,
    /// The node was run and its rows are held.
    Materialized(S::Reader<'b>),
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
    File(ryo_table::CellWord),
    /// All file handoffs are available.
    AfterLastFile(AdmittedSubjects<'a>),
}

/// Subjects admitted by the cross-file owner.
#[derive(Debug)]
pub struct AdmittedSubjects<'a>(pub &'a [ryo_table::CellWord]);

/// Field words supplied for the current traversal.
#[derive(Debug)]
pub enum FieldWords<'a> {
    /// Words common to all files.
    Fixed(&'a [ryo_table::CellWord]),
    /// Field words allocated in the current file dictionary.
    File(&'a [ryo_table::CellWord]),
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
pub struct PrefixPassInput<'a, T> {
    /// Finished syntax tree for the open file.
    pub tree: &'a T,
    /// Raw UTF-8 source bytes of the open file.
    pub source: OpenFileBytes<'a>,
    /// Dictionary words indexed by grammar `KindBits`.
    pub kind_words: &'a [ryo_table::CellWord],
    /// Dictionary words indexed by grammar `FieldCode`.
    pub field_words: &'a [ryo_table::CellWord],
    /// Per-kind text carriage flags indexed by `KindBits`.
    pub text_kinds: &'a [TextCarriage],
}

/// Result of asking the engine for a fact table.
#[derive(Debug)]
pub enum FactRows<R> {
    /// Borrowed fact rows.
    Lent(R),
    /// Original error from the relation provider.
    Refused(crate::operator_catalog::errors::OperatorFault),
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
    pub slot_count: ryo_table::Count,
}

/// Whether a worker frame uses static slot coloring or identity `PlanNodeId` indexing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FrameColoring {
    /// Identity indexing (`frame[plan_index(node)]`) for uncolored or non-canonical runs.
    #[default]
    Identity,
    /// Shared static liveness slot coloring for canonical binding order.
    Colored(std::sync::Arc<SlotColoring>),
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
    pub owner: crate::steps::types::PlanNodeId,
    /// Stored table or empty marker for `owner`.
    pub value: NodeTable<TableHandle<T>>,
    /// Whether this physical slot is already tracked in `frame_dirty`.
    pub dirty: SlotDirty,
}

/// One worker's tables, request memo and retained per-node shape preparation.
pub struct FileBuffers<S: ryo_table::Tables>(WorkerStorage<S>);

/// Whether this worker has counted this node before, including earlier files.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Materialization {
    /// No prior evaluation counted this node.
    Unseen,
    /// A previous evaluation counted its first materialization.
    Counted,
}

/// Temporary copy when source bytes and dictionary need overlapping access to one resource.
#[derive(Default)]
pub(crate) struct SourceSpelling(pub Vec<u8>);

/// Output and input projections may have different names, kinds and column counts.
#[derive(Clone, Copy)]
pub(crate) enum WriterSlot {
    /// A node's declared output, also used by a Base forwarding its native source.
    Output(crate::steps::types::PlanNodeId),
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
    pub answer: crate::stops::types::StopAnswer,
}

/// Deduplicated index into `WorkerStorage::prepared_shapes` for one canonical `Shape`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PreparedShapeId(pub usize);

/// Table representation and scratch lent to the active worker operation.
pub(crate) struct WorkerStorage<S: ryo_table::Tables> {
    /// Worker-owned representation and reusable table memory.
    pub store: S,
    /// Published tables for the open file, indexed by physical [`FrameSlot`] when colored.
    pub frame: Vec<FrameSlotEntry<S::Table>>,
    /// Physical frame slots written during the current file for sparse O(touched) reset.
    pub frame_dirty: Vec<FrameSlot>,
    /// Active frame slot coloring (shared `Arc<SlotColoring>` in canonical order, or `Identity`).
    pub coloring: FrameColoring,
    /// Debug-only tracker catching any use-after-release of a statically released per-file node.
    #[cfg(debug_assertions)]
    pub released_nodes: rustc_hash::FxHashSet<crate::steps::types::PlanNodeId>,
    /// Epoch-stamped row-free stop answers by plan node.
    pub known: Vec<KnownStop>,
    /// Active epoch stamp for `known` (advanced in O(1) on file/seed resets).
    pub known_epoch: StopEpoch,
    /// Bitmask of `RelationInput` ordinals (`< 64`) that filled with zero rows in this file.
    pub empty_fills_mask: EmptyRelationMask,
    /// Generation bumped whenever a `RelationInput` ordinal `>= 64` fills with zero rows in this file.
    pub empty_fills_overflow: OverflowEpoch,
    /// Relations populated for this file.
    pub fills: rustc_hash::FxHashSet<crate::steps::types::RelationInput>,
    /// Request-lifetime results kept across file transitions (sparse deterministic map).
    pub constants: std::collections::BTreeMap<
        crate::steps::types::PlanNodeId,
        NodeTable<TableHandle<S::Table>>,
    >,
    /// Nodes whose consumers require a full materialized result (sparse set).
    pub protected: rustc_hash::FxHashSet<crate::steps::types::PlanNodeId>,
    /// Observable node and kernel execution totals.
    pub counts: RunCounts,
    /// Nodes counted as produced by this worker, across files.
    pub made: Vec<Materialization>,
    /// Worker-local forks of prepared matchers, retained between files.
    pub steps: Vec<Option<std::sync::Arc<crate::kernels::concepts::recipe::types::PreparedStep>>>,
    /// Lock-free 2-bit-per-`TextId` answer pages for worker-retained regex and glob matchers.
    pub answers: crate::compare::types::AnswerBank,
    /// Lazy byte offsets of physical line starts in this file.
    pub lines: Vec<ryo_table::Count>,
    /// Reusable physical source bytes for native text extraction.
    pub spelling: SourceSpelling,
    /// Project compares its column keys against the original rows.
    pub projected: crate::run::concepts::row_groups::schema::DistinctRows,
    /// Scratch row ordinals for indexed gathers.
    pub numbers: Vec<ryo_table::RowNumber>,
    /// Reusable finite-lattice evaluation scratch.
    pub worklist: WorkQueue,
    /// Reusable depth-first traversal scratch.
    pub ordered_walk: crate::operator_catalog::collections::operators::ordered_dfs::types::Walk,
    /// Worker-local adjacency and reachability scratch.
    pub graph: crate::kernels::schema::GraphScratch,
    /// Deduplicated store-specific prepared writer schemas keyed by canonical `Shape`.
    pub prepared_shapes: Vec<S::Prepared>,
    /// Canonical column-list key to deduplicated `PreparedShapeId` index (~20-80 unique schemas per worker).
    pub shape_index: rustc_hash::FxHashMap<Box<[ryo_table::ShapeColumn]>, PreparedShapeId>,
    /// Sparse mapping from prepared plan node to its deduplicated `PreparedShapeId`.
    pub prepared: rustc_hash::FxHashMap<crate::steps::types::PlanNodeId, PreparedShapeId>,
    /// Kernel-owned input materializations awaiting release when their readers leave scope.
    pub temporaries: Vec<S::Table>,
    /// Lazily boxed worker-local scratch for fused single-pass syntax prefix execution.
    /// Remains `None` (8 bytes) on host buffers and non-syntax runs with zero prefix matchers.
    pub prefix: Option<Box<crate::run::concepts::prefix::types::PrefixScratch>>,
}

impl<S: ryo_table::Tables> From<S> for FileBuffers<S> {
    /// Own the store opened on this worker's thread and start with an empty frame and memo.
    fn from(store: S) -> Self {
        Self(WorkerStorage {
            store,
            frame: Vec::new(),
            frame_dirty: Vec::new(),
            coloring: FrameColoring::Identity,
            #[cfg(debug_assertions)]
            released_nodes: rustc_hash::FxHashSet::default(),
            fills: rustc_hash::FxHashSet::default(),
            known: Vec::new(),
            known_epoch: StopEpoch(1),
            empty_fills_mask: EmptyRelationMask(0),
            empty_fills_overflow: OverflowEpoch(0),
            constants: std::collections::BTreeMap::new(),
            protected: rustc_hash::FxHashSet::default(),
            made: Vec::new(),
            prepared_shapes: Vec::new(),
            shape_index: rustc_hash::FxHashMap::default(),
            prepared: rustc_hash::FxHashMap::default(),
            temporaries: Vec::new(),
            prefix: None,
            worklist: WorkQueue::default(),
            ordered_walk:
                crate::operator_catalog::collections::operators::ordered_dfs::types::Walk::default(),
            graph: crate::kernels::schema::GraphScratch::default(),
            steps: Vec::new(),
            answers: crate::compare::types::AnswerBank::default(),
            lines: Vec::new(),
            spelling: SourceSpelling::default(),
            projected: crate::run::concepts::row_groups::schema::DistinctRows::default(),
            numbers: Vec::new(),
            counts: RunCounts {
                nodes_made: 0.into(),
                step_runs: 0.into(),
            },
        })
    }
}

impl<S: ryo_table::Tables> AsRef<WorkerStorage<S>> for FileBuffers<S> {
    fn as_ref(&self) -> &WorkerStorage<S> {
        &self.0
    }
}

impl<S: ryo_table::Tables> AsMut<WorkerStorage<S>> for FileBuffers<S> {
    fn as_mut(&mut self) -> &mut WorkerStorage<S> {
        &mut self.0
    }
}

pub use crate::run::concepts::resources::types::{
    CapturePath, OpenFileBytes, RenderOutcome, RenderRequest,
};

/// Closed set of measurement points emitted by the operators crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OperatorsPoint {
    /// Around one `prepare` call.
    Prepare,
    /// Preparing one operator step.
    PrepareStep(crate::operator_catalog::types::OperatorName),
    /// Binding one scalar comparison function.
    Bind(crate::compare::types::Function),
    /// Deriving an operator's output shape.
    Shape,
    /// Around a node asked of `run`.
    Run,
    /// Around one `Stops::stopped` decision.
    Stop,
    /// Around `PlanInputs::fill`.
    Fill,
    /// Executing one kernel.
    Kernel(crate::operator_catalog::types::OperatorName),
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

/// Whether replacing a memo slot overwrote an existing populated entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotReplacement {
    /// Slot was previously `Absent` for this node (first population in this file/request).
    FirstWrite,
    /// Slot already held a `Materialized` or `Empty` value for the same node (e.g. worklist re-seed).
    Overwritten,
}
