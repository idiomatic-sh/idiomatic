//! Publication request descriptor and evaluation gate enums for cross-file rule evaluation.

use crate::cross_file::concepts::framing::types::{FileSource, WorkEntry};
use crate::cross_file::concepts::joined::types::{JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::concepts::repeats::types::{
    CarriedMemoTable, HostedMemoTable, ProjectMemoTable,
};
use crate::cross_file::types::CrossFileRequest;
use crate::scan::concepts::answers::types::{AbsentWord, AnswerPlace, AnswerWords, RowKeeping};
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::types::ScanBinding;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::PreparedProgram;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Materialized emit table paired with its resolved source locations.
pub(super) struct LocatedEmit<T> {
    /// Source line/column locations parallel to the emit table's rows.
    pub(super) places: Vec<AnswerPlace>,
    /// Materialized emit table handle offered to the repeat memo.
    pub(super) table: T,
}

/// Shared handle forwarding `OperatorCatalog` calls through an `Arc<Op>`.
#[derive(Debug)]
pub(super) struct SharedOperators<Op>(pub(super) Arc<Op>);

/// Whether a finished emit table should be offered to the repeat memo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemoAdmissionGate {
    /// Do not admit into the repeat memo.
    Skip,
    /// Offer to the repeat memo subject to cell and answer-row caps.
    Offer,
}

/// Whether readiness reported any partial reads for the current rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartialPresence {
    /// No partial reads were recorded.
    Clean,
    /// At least one partial read was recorded.
    HasPartials,
}

/// Whether a framed rule evaluation ran fresh or seeded directly from the repeat memo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepeatSeeded {
    /// Plan executed in this request.
    Fresh,
    /// Emit output was seeded directly from [`crate::cross_file::concepts::repeats::types::EvaluatedMemo`].
    Reused,
}

/// Pure request inputs for evaluating one ready cross-file work entry.
pub(crate) struct ReadyEntryInput<'a, S, H, O>
where
    S: Tables,
{
    /// Coordinator-joined handovers holding per-file frontiers.
    pub joined: &'a JoinedHandovers<S>,
    /// Work entry being evaluated.
    pub entry: &'a WorkEntry,
    /// Cross-file request owning the rule and files.
    pub req: &'a CrossFileRequest<'a, H, O>,
    /// Canonical binding descriptor.
    pub binding: &'a ScanBinding,
    /// Rule cut classification.
    pub cut: &'a RuleCut,
    /// Optional closed project population collected for this request.
    pub population: Option<&'a CollectedPopulation<S::Packed>>,
    /// Sorted syntax-rejected file paths excluded from evaluation.
    pub skipped: &'a [FilePath],
    /// Plan-node incomplete reads fed to `restrict_uncertain`.
    pub incomplete: &'a [IncompleteRead],
    /// Whether readiness reported any partial reads.
    pub partial_presence: PartialPresence,
}

/// Parameters passed to [`super::service::EvaluateService::publish_emit_answer`] for locating,
/// memoizing, and publishing one rule's emit table.
pub(crate) struct PublishRequest<'a, S>
where
    S: Tables,
{
    /// Prepared rule plan.
    pub plan: &'a PreparedProgram,
    /// Bound emit node and columns.
    pub emit: &'a BoundEmit,
    /// Row deduplication policy for this request's rule.
    pub rows: RowKeeping,
    /// Joined admitted file ordinals.
    pub admitted_files: &'a [FileId],
    /// Reserved absent word identity.
    pub absent_word: AbsentWord,
    /// Whether the emit output should be offered to the repeat memo.
    pub admit_memo: MemoAdmissionGate,
    /// Repeat scope key.
    pub scope: WorkScope,
    /// Carried frontier tables in `InputNumber` order.
    pub carried_for_memo: &'a [CarriedMemoTable<S::Table>],
    /// Project tables in `RelationInput` order.
    pub project_for_memo: &'a [ProjectMemoTable<S::Table>],
    /// Bound host tables in `HostedNumber` order.
    pub hosted_for_memo: &'a [HostedMemoTable<S::Table>],
    /// Borrowed shard path table indexed by joined file ordinal.
    pub paths: &'a ShardPaths<'a>,
    /// Resident bytes or deferred disk paths keyed by joined `FileId`.
    pub file_sources: &'a FxHashMap<FileId, FileSource<'a>>,
    /// Worker symbol dictionary used to decode emitted words.
    pub words: &'a Dictionary,
    /// Shared answer-side word table reused across published answers.
    pub answer_words: &'a AnswerWords,
}

/// Shared inputs for constructing a [`EvaluateService`](super::service::EvaluateService).
pub(crate) struct EvaluationSources<F, Cat, Op> {
    /// Worker table factory.
    pub(crate) stores: Arc<F>,
    /// Relation catalog for this request.
    pub(crate) catalog: Arc<Cat>,
    /// Operator catalog for cross-file evaluation.
    pub(crate) operators: Arc<Op>,
}

/// Worker policies bound when opening a shard evaluator.
pub(super) struct EvaluationServices<F, Frame, Readers, Validation, Reuse> {
    /// Worker stores.
    pub(super) stores: Arc<F>,
    /// Plan input preparation.
    pub(super) framing: Frame,
    /// Release of carried tables.
    pub(super) last_reader: Readers,
    /// Admission and withholding decisions.
    pub(super) readiness: Validation,
    /// Repeat analysis.
    pub(super) repeats: Reuse,
}
