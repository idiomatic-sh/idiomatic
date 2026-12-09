//! Work-entry grouping, shard context/scratch, and framed evaluation input types.

use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::last_reader::types::{
    ReaderTracker, RepeatEligibility, WorkScope,
};
use crate::cross_file::concepts::population::types::{ClosedPopulations, ProjectPopulationSlot};
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::types::{
    CarriedMemoTable, EvaluatedMemo, HostedMemoTable, NodeReuseMemo, ProjectMemoTable,
};
use crate::cross_file::types::CrossFileRun;
use crate::scan::concepts::answers::types::{AnswerWords, RowKeeping};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::{FileBytes, RequestPlace};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::FilePath;
use ryo_operators::{
    FileBuffers, HostedNumber, InputNumber, PlanNodeId, PreparedProgram, RelationInput, RuleOrdinal,
};
use ryo_programs::BoundEmit;
use ryo_relations::FileId;
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{Count, Tables};

/// Index into `CrossFileRun.requests`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RequestIndex(pub usize);

/// Deterministic first-seen load ordinal of a `Programs` allocation within `CrossFileRun.requests`.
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
    /// First-seen index of the request's `Programs` within `run.requests`.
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

/// Shared immutable context borrowed by every interleaved shard during `CrossFileSpread::spread`.
pub(crate) struct ShardContext<'r, S, H, Cat, R, L, B, I>
where
    S: Tables,
{
    /// Original cross-file run with requests and canonical bindings.
    pub run: &'r CrossFileRun<'r, H>,
    /// Coordinator-joined handovers (interior-mutable for immediate last-reader release across shards).
    pub joined: &'r JoinedHandovers<S>,
    /// Shared frozen dictionary snapshot of `joined.words`.
    pub shared_words: &'r FrozenDictionary,
    /// Retained closed project populations (read-only across shards).
    pub retained: &'r ClosedPopulations<S::Packed>,
    /// Atomic last-reader tracker releasing carried blocks and frontiers inside shard execution.
    pub tracker: &'r ReaderTracker,
    /// Grouped work entries partitioned into nonempty program groups.
    pub groups: &'r [Vec<WorkEntry>],
    /// Relation catalog metadata.
    pub catalog: &'r Cat,
    /// Operator graph evaluator.
    pub runner: &'r R,
    /// Template locator cloned per file on each shard.
    pub locate: &'r L,
    /// Per-rule memory/work budget guard.
    pub budget: &'r B,
    /// Measuring adapter.
    pub instruments: &'r I,
}

/// Mutable per-shard scratch buffers, dictionary, path tables, and locator cache reused across
/// all groups executed on one worker shard.
pub(crate) struct ShardScratch<S, L>
where
    S: Tables,
{
    /// Operator execution buffers reused across entries via `request_ended` / `ended`.
    pub buffers: FileBuffers<S>,
    /// Worker-local symbol dictionary seeded from the coordinator's shared dictionary.
    pub words: Dictionary,
    /// Worker-local repository paths indexed by file ordinal.
    pub paths: Vec<FilePath>,
    /// Reverse lookup from repository path to file ordinal.
    pub path_ids: FxHashMap<FilePath, FileId>,
    /// Shared answer-side symbol table.
    pub answer_words: AnswerWords,
    /// Per-file locator cache cloned from the template locator.
    pub locate_cache: LocateCache<L>,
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
    /// Read file bytes keyed by joined `FileId`.
    pub file_bytes: FxHashMap<FileId, FileBytes<'a>>,
}
