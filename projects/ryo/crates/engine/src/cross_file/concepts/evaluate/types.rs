//! Publication request descriptor and evaluation gate enums for cross-file rule evaluation.

use crate::answers::types::AnswerWords;
use crate::completeness::types::IncompleteRead;
use crate::cross_file::concepts::framing::types::{FileSource, WorkEntry};
use crate::cross_file::concepts::joined::types::{JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::concepts::repeats::types::{
    CarriedMemoTable, HostedMemoTable, ProjectMemoTable,
};
use crate::cross_file::types::CrossFileRequest;
use crate::scan::types::ScanBinding;
use crate::scan::types::{AbsentWord, RowKeeping};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Whether a finished emit table should be offered to the repeat memo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoAdmissionGate {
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
pub enum RepeatSeeded {
    /// Plan executed in this request.
    Fresh,
    /// Emit output was seeded directly from [`crate::cross_file::concepts::repeats::types::EvaluatedMemo`].
    Reused,
}

/// Pure request inputs for evaluating one ready cross-file work entry.
pub struct ReadyEntryInput<'a, S, H, O>
where
    S: Tables,
{
    /// Coordinator-joined handovers holding per-file frontiers.
    pub(crate) joined: &'a JoinedHandovers<S>,
    /// Work entry being evaluated.
    pub(crate) entry: &'a WorkEntry,
    /// Cross-file request owning the rule and files.
    pub(crate) req: &'a CrossFileRequest<'a, H, O>,
    /// Canonical binding descriptor.
    pub(crate) binding: &'a ScanBinding,
    /// Rule cut classification.
    pub(crate) cut: &'a RuleCut,
    /// Optional closed project population collected for this request.
    pub(crate) population: Option<&'a CollectedPopulation<S::Packed>>,
    /// Sorted syntax-rejected file paths excluded from evaluation.
    pub(crate) skipped: &'a [FilePath],
    /// Plan-node incomplete reads fed to `restrict_uncertain`.
    pub(crate) incomplete: &'a [IncompleteRead],
    /// Whether readiness reported any partial reads.
    pub(crate) partial_presence: PartialPresence,
}

/// Parameters passed to [`super::service::EvaluateService::publish_emit_answer`] for locating,
/// memoizing, and publishing one rule's emit table.
#[derive(Debug)]
pub struct PublishRequest<'a, S>
where
    S: Tables,
{
    /// Prepared rule plan.
    pub(crate) plan: &'a PreparedProgram,
    /// Bound emit node and columns.
    pub(crate) emit: &'a BoundEmit,
    /// Row deduplication policy for this request's rule.
    pub(crate) rows: RowKeeping,
    /// Joined admitted file ordinals.
    pub(crate) admitted_files: &'a [FileId],
    /// Reserved absent word identity.
    pub(crate) absent_word: AbsentWord,
    /// Whether the emit output should be offered to the repeat memo.
    pub(crate) admit_memo: MemoAdmissionGate,
    /// Repeat scope key.
    pub(crate) scope: WorkScope,
    /// Carried frontier tables in `InputNumber` order.
    pub(crate) carried_for_memo: &'a [CarriedMemoTable<S::Table>],
    /// Project tables in `RelationInput` order.
    pub(crate) project_for_memo: &'a [ProjectMemoTable<S::Table>],
    /// Bound host tables in `HostedNumber` order.
    pub(crate) hosted_for_memo: &'a [HostedMemoTable<S::Table>],
    /// Borrowed shard path table indexed by joined file ordinal.
    pub(crate) paths: &'a ShardPaths<'a>,
    /// Resident bytes or deferred disk paths keyed by joined `FileId`.
    pub(crate) file_sources: &'a FxHashMap<FileId, FileSource<'a>>,
    /// Worker symbol dictionary used to decode emitted words.
    pub(crate) words: &'a Dictionary,
    /// Shared answer-side word table reused across published answers.
    pub(crate) answer_words: &'a AnswerWords,
}

/// Worker policies bound when opening a shard evaluator.
#[derive(Debug)]
pub struct EvaluationServices<F, Frame, Readers, Validation, Reuse, Answers> {
    /// Selected answer publisher.
    pub answers: Answers,
    /// Worker stores.
    pub stores: Arc<F>,
    /// Plan input preparation.
    pub framing: Frame,
    /// Release of carried tables.
    pub last_reader: Readers,
    /// Admission and withholding decisions.
    pub readiness: Validation,
    /// Repeat analysis.
    pub repeats: Reuse,
}

impl<S: Tables, H, O> std::fmt::Debug for ReadyEntryInput<'_, S, H, O> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(ReadyEntryInput))
            .finish_non_exhaustive()
    }
}
