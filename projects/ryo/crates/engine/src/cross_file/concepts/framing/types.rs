//! Work-entry grouping, shard data/scratch, fact binding, and framed evaluation input types.

use crate::completeness::types::IncompleteRead;
use crate::cross_file::concepts::joined::types::{InventoryPresence, JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::last_reader::types::{
    ReaderTracker, RepeatEligibility, WorkScope,
};
use crate::cross_file::concepts::population::types::{CollectedPopulation, ProjectPopulationSlot};
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::types::{
    CarriedMemoTable, EvaluatedMemo, HostedMemoTable, NodeReuseMemo, ProjectMemoTable,
};
use crate::cross_file::types::{CrossFileRequest, CrossFileRun};
use crate::scan::concepts::answers::types::AnswerWords;
use crate::scan::types::BindingPlace;
use crate::scan::types::RowKeeping;

use crate::scan::types::{FileBytes, RequestPlace, ScanBinding};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;

use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::load::types::Programs;
use ryo_relations::{catalog::types::Relation, cells::types::FileId};
use ryo_symbols::{intern::types::Dictionary, lookup::types::FrozenDictionary};
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Index into `CrossFileRun.requests`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RequestIndex(pub usize);

/// Deterministic first-seen load ordinal within `CrossFileRun.requests`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct LoadIndex(pub usize);

/// One admitted `(request, rule)` cross-file work item assigned a dense coordinator order.
#[derive(Clone, Debug)]
pub(crate) struct WorkEntry {
    /// Original dense coordinator index for restoring output order across shards.
    pub order: Count,
    /// Index into `CrossFileRun.requests`.
    pub request_index: RequestIndex,
    /// Original request ordinal carried on answers.
    pub request: RequestPlace,
    /// Canonical binding place indexing `CrossFileRun.bindings`.
    pub binding: BindingPlace,
    /// Rule ordinal within the request's `Programs`.
    pub rule: RuleOrdinal,
    /// Row deduplication policy for this request's rule.
    pub rows: RowKeeping,
    /// Repeat scope assigned by `last_reader`.
    pub scope: WorkScope,
    /// Whether `last_reader` saw multiple work items sharing `scope`.
    pub repeat: RepeatEligibility,
    /// Closed population resolution (cached key or call-local refusal) when this rule reads project relations.
    pub project_slot: ProjectPopulationSlot,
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
pub(crate) struct WorkPlan {
    /// Frontier and carried-block reader reference counts.
    pub tracker: ReaderTracker,
    /// Nonempty work groups partitioned by [`WorkGroupKey`].
    pub groups: Vec<Vec<WorkEntry>>,
}

/// Shared immutable run data borrowed by every interleaved shard during `SpreadServicePort::spread`.
pub(crate) struct ShardData<'r, S, H, O>
where
    S: Tables,
{
    /// Original cross-file run with requests and canonical bindings.
    pub run: &'r CrossFileRun<'r, H, O>,
    /// Coordinator-joined handovers (interior-mutable for immediate last-reader release across shards).
    pub joined: &'r JoinedHandovers<S>,
    /// Shared frozen dictionary snapshot of `joined.words`.
    pub shared_words: &'r FrozenDictionary,
    /// Active run's collected closed project populations indexed by [`ProjectPopulationSlot::Active`].
    pub active_populations: &'r [Arc<CollectedPopulation<S::Packed>>],
    /// Atomic last-reader tracker releasing carried blocks and frontiers inside shard execution.
    pub tracker: &'r ReaderTracker,
    /// Grouped work entries partitioned into nonempty program groups.
    pub groups: &'r [Vec<WorkEntry>],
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
pub(crate) struct HostBindRequest<'a, H> {
    /// Request index within `CrossFileRun.requests`.
    pub request_index: RequestIndex,
    /// Canonical scan binding declaring hosted sources.
    pub binding: &'a ScanBinding,
    /// Host table suppliers for this request.
    pub hosted_suppliers: &'a [H],
    /// Joined inventory file ordinals used to remap `CellKind::File` cells.
    pub inv_numbers: &'a [FileId],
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
pub(crate) struct ShardTableCache<S>
where
    S: Tables,
{
    /// Cached bound host tables keyed by `(request_index, supplier, table)`.
    pub host_tables: BTreeMap<ShardHostKey, S::Table>,
    /// Cached materialized project tables keyed by `(population_slot, relation)`.
    pub project_tables: BTreeMap<ShardProjectKey, S::Table>,
    /// Cached joined inventory numbering keyed by content-interned inventory scope ordinal.
    pub inventory_numbers: FxHashMap<Count, Arc<[FileId]>>,
    /// Cumulative cell count (`rows * width`) currently retained in `host_tables` and `project_tables`.
    pub cached_cells: Count,
}

impl<S> Default for ShardTableCache<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            host_tables: BTreeMap::new(),
            project_tables: BTreeMap::new(),
            inventory_numbers: FxHashMap::default(),
            cached_cells: Count::from(0_usize),
        }
    }
}

/// Mutable per-shard scratch buffers, dictionary, path tables, and locator cache reused across
/// all groups executed on one worker shard.
pub(crate) struct ShardScratch<'a, S, L, I, W>
where
    S: Tables,
{
    /// Operator execution buffers reused across entries via `request_ended` / `ended`.
    pub buffers: W,
    /// Worker-local symbol dictionary seeded from the coordinator's shared dictionary.
    pub words: Dictionary,
    /// Shard path table borrowing the coordinator's read-only joined paths with a small overlay.
    pub paths: ShardPaths<'a>,
    /// Shared answer-side symbol table.
    pub answer_words: AnswerWords,
    /// Per-file locator cache cloned from the template locator.
    pub locate_cache: LocateCache<L, I>,
    /// Bounded cache of immutable bound host/project tables and inventory numbers for this shard.
    pub table_cache: ShardTableCache<S>,
}

/// Per-program-group repeat and intermediate-node reuse memos.
pub(crate) struct GroupMemos<S>
where
    S: Tables,
{
    /// Complete rule evaluation memo bounded by cell and answer-row caps.
    pub evaluated: EvaluatedMemo<S>,
    /// Small intermediate node reuse memo enabled when the group serves multiple requests.
    pub reuse: NodeReuseMemo<S>,
}

/// Bound fact tables plus project tables captured in `RelationInput` order for repeat memo checks.
pub(crate) struct BoundRequestFacts<T> {
    /// Bound fact tables keyed by `RelationInput`.
    pub facts: FxHashMap<RelationInput, T>,
    /// Project base tables in `RelationInput` order for repeat memo comparison.
    pub project_for_memo: Vec<ProjectMemoTable<T>>,
}

/// Pure request inputs for pre-binding `filesystem.file` and project relations in a shard.
pub(crate) struct FactBindInput<'a, S>
where
    S: Tables,
{
    /// Loaded programs resolving base relations.
    pub programs: &'a Programs,
    /// Rule ordinal within `programs`.
    pub rule: RuleOrdinal,
    /// Joined admitted file ordinals.
    pub admitted_files: &'a [FileId],
    /// Admitted file ordinals absent on disk.
    pub missing_ids: &'a BTreeSet<FileId>,
    /// Whether the declared project inventory is empty or non-empty.
    pub inventory_state: InventoryPresence,
    /// Active closed population slot when `population` is `Some`.
    pub population_slot: Option<Count>,
    /// Optional closed project population collected for this request.
    pub population: Option<&'a CollectedPopulation<S::Packed>>,
}

/// Pure request inputs for framing one ready cross-file entry before operator execution.
pub(crate) struct FrameEntryInput<'a, S, H, O>
where
    S: Tables,
{
    /// Coordinator-joined handovers holding per-file frontiers.
    pub joined: &'a JoinedHandovers<S>,
    /// Work entry being framed.
    pub entry: &'a WorkEntry,
    /// Cross-file request owning the rule and files.
    pub req: &'a CrossFileRequest<'a, H, O>,
    /// Canonical binding descriptor.
    pub binding: &'a ScanBinding,
    /// Rule cut classification.
    pub cut: &'a RuleCut,
    /// Optional closed project population collected for this request.
    pub population: Option<&'a CollectedPopulation<S::Packed>>,
    /// Sorted syntax-rejected file paths excluded from framing.
    pub skipped: &'a [FilePath],
    /// Plan-node incomplete reads verified against operator scope rules.
    pub incomplete: &'a [IncompleteRead],
}

/// Where a cross-file file's bytes live when locating emitted answer spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileSource<'a> {
    /// Immutable file bytes held in memory by the caller.
    Resident(FileBytes<'a>),
    /// Disk file path read lazily through `ryo_language::connection::concepts::file_project::interface::FileProjectServicePort::read_bytes` on demand.
    OnDisk(SourcePath<'a>),
}

/// Inputs framed for running the operator graph on a ready cross-file entry.
pub(crate) struct FramedEval<'a, S>
where
    S: Tables,
{
    /// Prepared rule plan.
    pub plan: &'a PreparedProgram,
    /// Bound emit descriptor.
    pub emit: BoundEmit,
    /// Carried crossing node IDs protected during execution.
    pub carried_nodes: FxHashSet<PlanNodeId>,
    /// Joined admitted file ordinals.
    pub admitted_files: Vec<FileId>,
    /// Bound host tables keyed by `HostedNumber`.
    pub hosted: FxHashMap<HostedNumber, S::Table>,
    /// Joined crossing frontier tables keyed by `InputNumber`.
    pub frontiers: FxHashMap<InputNumber, S::Table>,
    /// Bound `filesystem.file` and project tables keyed by `RelationInput`.
    pub facts: FxHashMap<RelationInput, S::Table>,
    /// Project tables in `RelationInput` order for repeat memo comparison.
    pub project_for_memo: Vec<ProjectMemoTable<S::Table>>,
    /// Carried frontier tables in `InputNumber` order for repeat memo comparison.
    pub carried_for_memo: Vec<CarriedMemoTable<S::Table>>,
    /// Bound host tables in `HostedNumber` order for repeat and node-reuse memo comparison.
    pub hosted_for_memo: Vec<HostedMemoTable<S::Table>>,
    /// Resident bytes or deferred disk paths keyed by joined `FileId`.
    pub file_sources: FxHashMap<FileId, FileSource<'a>>,
}
