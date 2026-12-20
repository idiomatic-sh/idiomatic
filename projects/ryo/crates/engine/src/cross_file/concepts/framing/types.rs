//! Work-entry grouping, shard data/scratch, fact binding, and framed evaluation input types.

use crate::answers::types::AnswerWordsIndex;
use crate::answers::types::RowKeeping;
use crate::completeness::types::IncompleteRead;
use crate::cross_file::concepts::joined::types::{InventoryPresence, JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::last_reader::types::{
    ReaderTracker, RepeatEligibility, WorkScope,
};
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::types::{
    CarriedMemoTable, EvaluatedMemo, HostedMemoTable, NodeReuseMemo, ProjectMemoTable,
};
use crate::cross_file::types::{ClosedRule, CollectedPopulation, ProjectPopulationSlot};
use crate::cross_file::types::{CrossFileRequest, CrossFileRun};
use crate::scan::types::BindingPlace;

use crate::scan::types::{FileBytes, RequestPlace, ScanBinding};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::{HostedNumber, InputNumber, PreparedProgram, RuleOrdinal};
use ryo_operators::steps::types::{PlanNodeId, RelationInput};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::load::types::Programs;
use ryo_relations::{catalog::types::Relation, cells::types::FileId};
use ryo_symbols::{intern::types::Dictionary, lookup::types::FrozenDictionary};
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::tree_read::types::Presence;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Index into `CrossFileRun.requests`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RequestIndex(pub usize);

/// Deterministic first-seen load ordinal within `CrossFileRun.requests`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct LoadIndex(pub usize);

/// Pure data key identifying one load source within a call without pointer identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum LoadSourceKey {
    /// Load ordinal declared on the canonical [`crate::scan::types::ScanBinding`].
    BindingLoad(Count),
    /// Fallback when a closed rule references an out-of-range binding index.
    Unbound(RequestIndex),
}

/// One ungrouped closed-rule request entry awaiting last-reader scope assignment.
pub(super) struct RawWorkEntry {
    /// Deterministic answer slot index.
    pub order: Count,
    /// Owning request index in `CrossFileRun::requests`.
    pub req_index: RequestIndex,
    /// Assigned program load index.
    pub load: LoadIndex,
    /// Closed rule specification.
    pub closed_rule: ClosedRule,
    /// Whether this rule reads split-cut frontiers.
    pub reads_frontiers: Presence,
    /// Assigned closed project population slot.
    pub pop_slot: ProjectPopulationSlot,
}

/// One admitted `(request, rule)` cross-file work item assigned a dense coordinator order.
#[derive(Clone, Debug)]
pub struct WorkEntry {
    /// Original dense coordinator index for restoring output order across shards.
    pub(crate) order: Count,
    /// Index into `CrossFileRun.requests`.
    pub(crate) request_index: RequestIndex,
    /// Original request ordinal carried on answers.
    pub(crate) request: RequestPlace,
    /// Canonical binding place indexing `CrossFileRun.bindings`.
    pub(crate) binding: BindingPlace,
    /// Rule ordinal within the request's `Programs`.
    pub(crate) rule: RuleOrdinal,
    /// Row deduplication policy for this request's rule.
    pub(crate) rows: RowKeeping,
    /// Repeat scope assigned by `last_reader`.
    pub(crate) scope: WorkScope,
    /// Whether `last_reader` saw multiple work items sharing `scope`.
    pub(crate) repeat: RepeatEligibility,
    /// Closed population resolution (cached key or call-local refusal) when this rule reads project relations.
    pub(crate) project_slot: ProjectPopulationSlot,
}

/// Group key combining deterministic load index, rule ordinal, and canonical binding so compatible
/// requests share one `FileBuffers` and repeat memo inside a shard in deterministic order.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct WorkGroupKey {
    /// First-seen load ordinal from `ScanBinding::load`.
    pub load: LoadIndex,
    /// Rule ordinal within `Programs`.
    pub rule: RuleOrdinal,
    /// Canonical binding ordinal identifying host schemas and slice.
    pub binding: BindingPlace,
}

/// Grouped work entries paired with their last-reader bookkeeping tracker.
#[derive(Debug)]
pub struct WorkPlan {
    /// Frontier and carried-block reader reference counts.
    pub(crate) tracker: ReaderTracker,
    /// Nonempty work groups partitioned by [`WorkGroupKey`].
    pub(crate) groups: Vec<Vec<WorkEntry>>,
}

/// Shared immutable run data borrowed by every interleaved shard during `ShardSpreadServicePort::spread`.
#[derive(Debug)]
pub struct ShardData<'r, S, H, O>
where
    S: Tables,
{
    /// Original cross-file run with requests and canonical bindings.
    pub(crate) run: &'r CrossFileRun<'r, H, O>,
    /// Coordinator-joined handovers supplying shared paths and cut-dispatch metadata.
    pub(crate) joined: &'r JoinedHandovers<S>,
    /// Shared frozen dictionary snapshot of `joined.words`.
    pub(crate) shared_words: &'r FrozenDictionary,
    /// Active run's collected closed project populations indexed by [`ProjectPopulationSlot::Active`].
    pub(crate) active_populations: &'r [Arc<CollectedPopulation<S::Packed>>],
    /// Grouped work entries partitioned into nonempty program groups.
    pub(crate) groups: &'r [Vec<WorkEntry>],
}

/// Whether a candidate table fits inside the shard's cached cell budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheAdmission {
    /// Candidate cells fit inside the budget and were charged.
    Admitted,
    /// Candidate would exceed the shard cell budget; skip caching.
    OverBudget,
}

/// Pure inputs for binding a request's host tables inside a shard.
#[derive(Debug)]
pub struct HostBindRequest<'a, H> {
    /// Request index within `CrossFileRun.requests`.
    pub(crate) request_index: RequestIndex,
    /// Canonical scan binding declaring hosted sources.
    pub(crate) binding: &'a ScanBinding,
    /// Host table suppliers for this request.
    pub(crate) hosted_suppliers: &'a [H],
    /// Joined inventory file ordinals used to remap `CellKind::File` cells.
    pub(crate) inv_numbers: &'a [FileId],
}

/// Cache key identifying one bound host table for a request inside a cross-file shard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ShardHostKey {
    /// Request index within `CrossFileRun.requests`.
    pub request_index: RequestIndex,
    /// Host supplier ordinal on that request.
    pub supplier: Count,
    /// Hosted table ordinal within that supplier.
    pub table: HostedNumber,
}

/// Cache key identifying one materialized closed project relation inside a cross-file shard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ShardProjectKey {
    /// Active closed population slot within the current `cross_file` call.
    pub population_slot: Count,
    /// Catalog project relation materialized into worker tables.
    pub relation: Relation,
}

/// Bounded per-shard cache of immutable bound host tables, materialized project tables, and
/// numbered request inventories so repeated cross-file rules reuse tables and their lazy indexes.
#[derive(Debug)]
pub struct ShardTableCache<S>
where
    S: Tables,
{
    /// Cached bound host tables keyed by `(request_index, supplier, table)`.
    pub(crate) host_tables: BTreeMap<ShardHostKey, S::Table>,
    /// Cached materialized project tables keyed by `(population_slot, relation)`.
    pub(crate) project_tables: BTreeMap<ShardProjectKey, S::Table>,
    /// Cached joined inventory numbering keyed by content-interned inventory scope ordinal.
    pub(crate) inventory_numbers: FxHashMap<Count, Arc<[FileId]>>,
    /// Cumulative cell count (`rows * width`) currently retained in `host_tables` and `project_tables`.
    pub(crate) cached_cells: Count,
}

/// Mutable per-shard scratch buffers, dictionary, path tables, and locator cache reused across
/// all groups executed on one worker shard.
pub struct ShardScratch<'a, S, L, I, W>
where
    S: Tables,
{
    /// Operator execution buffers reused across entries via `request_ended` / `ended`.
    pub(crate) buffers: W,
    /// Worker-local symbol dictionary seeded from the coordinator's shared dictionary.
    pub(crate) words: Dictionary,
    /// Shard path table borrowing the coordinator's read-only joined paths with a small overlay.
    pub(crate) paths: ShardPaths<'a>,
    /// Shared answer-side symbol table.
    pub(crate) answer_words: AnswerWordsIndex,
    /// Per-file locator cache cloned from the template locator.
    pub(crate) locate_cache: LocateCache<L, I>,
    /// Bounded cache of immutable bound host/project tables and inventory numbers for this shard.
    pub(crate) table_cache: ShardTableCache<S>,
}

/// Per-program-group repeat and intermediate-node reuse memos.
#[derive(Debug)]
pub struct GroupMemos<S>
where
    S: Tables,
{
    /// Complete rule evaluation memo bounded by cell and answer-row caps.
    pub(crate) evaluated: EvaluatedMemo<S>,
    /// Small intermediate node reuse memo enabled when the group serves multiple requests.
    pub(crate) reuse: NodeReuseMemo<S>,
}

/// Bound fact tables plus project tables captured in `RelationInput` order for repeat memo checks.
#[derive(Debug)]
pub struct BoundRequestFacts<T> {
    /// Bound fact tables keyed by `RelationInput`.
    pub(crate) facts: FxHashMap<RelationInput, T>,
    /// Project base tables in `RelationInput` order for repeat memo comparison.
    pub(crate) project_for_memo: Vec<ProjectMemoTable<T>>,
}

/// Project-scope catalog relations read by a single rule.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleRelations(pub Vec<Relation>);

impl core::ops::Deref for RuleRelations {
    type Target = Vec<Relation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for RuleRelations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[Relation]> for RuleRelations {
    fn as_ref(&self) -> &[Relation] {
        &self.0
    }
}

impl From<Vec<Relation>> for RuleRelations {
    fn from(value: Vec<Relation>) -> Self {
        Self(value)
    }
}

impl FromIterator<Relation> for RuleRelations {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Relation>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for RuleRelations {
    type Item = Relation;
    type IntoIter = std::vec::IntoIter<Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RuleRelations {
    type Item = &'a Relation;
    type IntoIter = core::slice::Iter<'a, Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<Relation>> for RuleRelations {
    fn eq(&self, other: &Vec<Relation>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[Relation]> for RuleRelations {
    fn eq(&self, other: &[Relation]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[Relation; N]> for RuleRelations {
    fn eq(&self, other: &[Relation; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

/// Bound host tables keyed by [`HostedNumber`] for a single cross-file request.
#[repr(transparent)]
#[derive(Debug)]
pub struct BoundHostTables<T>(pub FxHashMap<HostedNumber, T>);

impl<T> Default for BoundHostTables<T> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<T> core::ops::Deref for BoundHostTables<T> {
    type Target = FxHashMap<HostedNumber, T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> core::ops::DerefMut for BoundHostTables<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> IntoIterator for BoundHostTables<T> {
    type Item = (HostedNumber, T);
    type IntoIter = std::collections::hash_map::IntoIter<HostedNumber, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Carried crossing plan node identifiers protected during cross-file execution.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarriedNodeSet(pub rustc_hash::FxHashSet<PlanNodeId>);

impl core::ops::Deref for CarriedNodeSet {
    type Target = rustc_hash::FxHashSet<PlanNodeId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for CarriedNodeSet {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<rustc_hash::FxHashSet<PlanNodeId>> for CarriedNodeSet {
    fn from(value: rustc_hash::FxHashSet<PlanNodeId>) -> Self {
        Self(value)
    }
}

impl FromIterator<PlanNodeId> for CarriedNodeSet {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PlanNodeId>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Resident bytes or deferred disk paths keyed by joined [`FileId`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileSourceMap<'a>(pub FxHashMap<FileId, FileSource<'a>>);

impl<'a> core::ops::Deref for FileSourceMap<'a> {
    type Target = FxHashMap<FileId, FileSource<'a>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for FileSourceMap<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a> From<FxHashMap<FileId, FileSource<'a>>> for FileSourceMap<'a> {
    fn from(value: FxHashMap<FileId, FileSource<'a>>) -> Self {
        Self(value)
    }
}

impl<'a> FromIterator<(FileId, FileSource<'a>)> for FileSourceMap<'a> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (FileId, FileSource<'a>)>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Admitted file identifiers absent on disk during inventory synthesis.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissingFiles(pub BTreeSet<FileId>);

impl core::ops::Deref for MissingFiles {
    type Target = BTreeSet<FileId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for MissingFiles {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeSet<FileId>> for MissingFiles {
    fn from(value: BTreeSet<FileId>) -> Self {
        Self(value)
    }
}

impl FromIterator<FileId> for MissingFiles {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FileId>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Pure request inputs for pre-binding `filesystem.file` and project relations in a shard.
#[derive(Debug)]
pub struct FactBindInput<'a, S>
where
    S: Tables,
{
    /// Loaded programs resolving base relations.
    pub(crate) programs: &'a Programs,
    /// Rule ordinal within `programs`.
    pub(crate) rule: RuleOrdinal,
    /// Joined admitted file ordinals.
    pub(crate) admitted_files: &'a [FileId],
    /// Admitted file ordinals absent on disk.
    pub(crate) missing_ids: &'a MissingFiles,
    /// Whether the declared project inventory is empty or non-empty.
    pub(crate) inventory_state: InventoryPresence,
    /// Active closed population slot when `population` is `Some`.
    pub(crate) population_slot: Option<Count>,
    /// Optional closed project population collected for this request.
    pub(crate) population: Option<&'a CollectedPopulation<S::Packed>>,
}

/// Pure request inputs for framing one ready cross-file entry before operator execution.
#[derive(Debug)]
pub struct FrameEntryInput<'a, S, H, O>
where
    S: Tables,
{
    /// Coordinator-joined handovers holding per-file frontiers.
    pub(crate) joined: &'a JoinedHandovers<S>,
    /// Work entry being framed.
    pub(crate) entry: &'a WorkEntry,
    /// Cross-file request owning the rule and files.
    pub(crate) req: &'a CrossFileRequest<'a, H, O>,
    /// Canonical binding descriptor.
    pub(crate) binding: &'a ScanBinding,
    /// Rule cut classification.
    pub(crate) cut: &'a RuleCut,
    /// Optional closed project population collected for this request.
    pub(crate) population: Option<&'a CollectedPopulation<S::Packed>>,
    /// Sorted syntax-rejected file paths excluded from framing.
    pub(crate) skipped: &'a [FilePath],
    /// Plan-node incomplete reads verified against operator scope rules.
    pub(crate) incomplete: &'a [IncompleteRead],
}

/// Where a cross-file file's bytes live when locating emitted answer spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSource<'a> {
    /// Immutable file bytes held in memory by the caller.
    Resident(FileBytes<'a>),
    /// Disk file path read lazily through `ryo_language::connection::concepts::file_project::interface::FileProjectServicePort::read_bytes` on demand.
    OnDisk(SourcePath<'a>),
}

/// Inputs framed for running the operator graph on a ready cross-file entry.
#[derive(Debug)]
pub struct FramedEval<'a, S>
where
    S: Tables,
{
    /// Prepared rule plan.
    pub(crate) plan: &'a PreparedProgram,
    /// Bound emit descriptor.
    pub(crate) emit: BoundEmit,
    /// Carried crossing node IDs protected during execution.
    pub(crate) carried_nodes: CarriedNodeSet,
    /// Joined admitted file ordinals.
    pub(crate) admitted_files: Vec<FileId>,
    /// Bound host tables keyed by `HostedNumber`.
    pub(crate) hosted: FxHashMap<HostedNumber, S::Table>,
    /// Joined crossing frontier tables keyed by `InputNumber`.
    pub(crate) frontiers: FxHashMap<InputNumber, S::Table>,
    /// Bound `filesystem.file` and project tables keyed by `RelationInput`.
    pub(crate) facts: FxHashMap<RelationInput, S::Table>,
    /// Project tables in `RelationInput` order for repeat memo comparison.
    pub(crate) project_for_memo: Vec<ProjectMemoTable<S::Table>>,
    /// Carried frontier tables in `InputNumber` order for repeat memo comparison.
    pub(crate) carried_for_memo: Vec<CarriedMemoTable<S::Table>>,
    /// Bound host tables in `HostedNumber` order for repeat and node-reuse memo comparison.
    pub(crate) hosted_for_memo: Vec<HostedMemoTable<S::Table>>,
    /// Resident bytes or deferred disk paths keyed by joined `FileId`.
    pub(crate) file_sources: FileSourceMap<'a>,
}

/// Carried frontier input ordinal paired with its plan node identifier.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CarriedInputNode {
    /// Crossing input ordinal within the split rule.
    pub(crate) input: InputNumber,
    /// Crossing plan node identifier.
    pub(crate) node: PlanNodeId,
}

/// Carried input-node pairs and unique crossing node set extracted from a split rule cut.
#[derive(Debug, Default)]
pub(crate) struct SplitCarried {
    /// Ordered crossing input-to-node pairs.
    pub(crate) pairs: Vec<CarriedInputNode>,
    /// Set of carried plan node identifiers.
    pub(crate) nodes: CarriedNodeSet,
}

/// Absent file IDs and source descriptors extracted from accepted request files.
#[derive(Debug)]
pub(crate) struct AcceptedFileSlices<'a> {
    /// Joined file IDs that are absent on disk.
    pub(crate) missing_ids: MissingFiles,
    /// Joined file IDs mapped to resident bytes or deferred disk paths.
    pub(crate) file_sources: FileSourceMap<'a>,
}

/// Intermediate framed inputs assembled before constructing [`FramedEval`].
pub(crate) struct FramedParts<'r, S>
where
    S: Tables,
{
    /// Prepared program for the current rule.
    pub(crate) plan: &'r PreparedProgram,
    /// Bound emit node and key columns.
    pub(crate) emit: BoundEmit,
    /// Crossing plan nodes whose tables were seeded into buffers.
    pub(crate) carried_nodes: CarriedNodeSet,
    /// Admitted file identifiers in canonical order.
    pub(crate) admitted_files: Vec<FileId>,
    /// Bound hosted supplier tables by slot.
    pub(crate) hosted: FxHashMap<HostedNumber, S::Table>,
    /// Joined split frontier tables by input ordinal.
    pub(crate) frontiers: FxHashMap<InputNumber, S::Table>,
    /// Bound facts and memo-ordered project tables.
    pub(crate) bound_facts: BoundRequestFacts<S::Table>,
    /// Partitioned resident and on-disk file byte sources.
    pub(crate) file_sources: FileSourceMap<'r>,
}
