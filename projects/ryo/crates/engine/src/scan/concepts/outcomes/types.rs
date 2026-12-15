//! Per-file answer outcomes, partial-read records, and scan/open counter structs.
use crate::scan::concepts::answers::types::AnswerWords;
use crate::scan::errors::{FileRefusal, PartialCause, ScanError};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_operators::StepCount;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Canonical binding ordinal in `ScanInputs.bindings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BindingPlace(pub Count);

/// Relation identity carried by a [`PartialRead`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PartialRelation {
    /// A catalog relation.
    Catalog(Relation),
    /// A language-declared named relation.
    Named(RelationName),
}

impl From<Relation> for PartialRelation {
    #[inline]
    fn from(relation: Relation) -> Self {
        Self::Catalog(relation)
    }
}

impl From<RelationName> for PartialRelation {
    #[inline]
    fn from(name: RelationName) -> Self {
        Self::Named(name)
    }
}

/// Evidence that a relation was only partially filled for the visited file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PartialRead {
    /// Which relation was partial.
    pub relation: PartialRelation,
    /// First reported explanation sentence.
    pub cause: PartialCause,
    /// Scope of rows that may be missing.
    pub lacking: Missing,
}

/// Count of rules passing through one scan stage or outcome bucket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleCount(u64);

impl From<u64> for RuleCount {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<RuleCount> for u64 {
    #[inline]
    fn from(value: RuleCount) -> Self {
        value.0
    }
}

/// Reusable per-file container into which `ScanServicePort::scan` appends one [`RuleOutcome`] per enabled rule.
pub struct FileAnswers<S>
where
    S: Tables,
{
    /// One outcome per enabled rule in enabled-binding order.
    pub rules: Vec<RuleOutcome<S>>,
}

impl<S> Debug for FileAnswers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileAnswers))
            .field(stringify!(rules), &self.rules.len())
            .finish()
    }
}

impl<S> Default for FileAnswers<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self { rules: Vec::new() }
    }
}

/// One enabled binding's outcome for a visited file.
pub struct RuleOutcome<S>
where
    S: Tables,
{
    /// Canonical binding answered.
    pub binding: BindingPlace,
    /// Answer produced for this binding.
    pub answer: RuleAnswer<S>,
}

impl<S> Debug for RuleOutcome<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleOutcome))
            .field(stringify!(binding), &self.binding)
            .field(stringify!(answer), &self.answer)
            .finish()
    }
}

/// Outcome of one enabled binding on one file.
pub enum RuleAnswer<S>
where
    S: Tables,
{
    /// No rows found, with partial reads that emptiness depends on.
    Empty {
        /// Partial reads affecting this empty answer.
        partial: Vec<PartialRead>,
    },
    /// Rule could not be answered on this file.
    Refused(FileRefusal),
    /// Published finding rows plus the worker's word table for decoding.
    Rows {
        /// Published store-backed answer rows.
        rows: S::Answers,
        /// Shared word dictionary for decoding `Symbol` and `File` cells in `rows`.
        words: AnswerWords,
        /// Partial reads observed while producing these rows.
        partial: Vec<PartialRead>,
    },
    /// File syntax was rejected and the rule's `SyntaxGate` requires accepted syntax.
    SyntaxRejected,
}

impl<S> Debug for RuleAnswer<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Empty { partial } => f
                .debug_struct(stringify!(Empty))
                .field(stringify!(partial), partial)
                .finish(),
            Self::Refused(err) => f.debug_tuple(stringify!(Refused)).field(err).finish(),
            Self::Rows { partial, .. } => f
                .debug_struct(stringify!(Rows))
                .field(stringify!(partial), partial)
                .finish_non_exhaustive(),
            Self::SyntaxRejected => f.write_str(stringify!(SyntaxRejected)),
        }
    }
}

/// Setup counters reported once per worker after `open`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpenCounters {
    /// Requirement bindings prepared across active targets.
    pub requirement_bindings: Count,
    /// Requirement programs inserted on cache misses.
    pub requirement_programs: Count,
    /// Certified exact witness roots proved during screen preparation.
    pub bound_proofs: Count,
}

/// Accumulated per-file counters returned by `ScanServicePort::scan` on both `Ok` and `Err` statuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanCounters {
    /// Number of files lent from a language reader (0 or 1 per scan call).
    pub files_lent: Count,
    /// Rules skipped by screening or syntax gate.
    pub skipped: RuleCount,
    /// Rules certified directly from screen candidates without running operators.
    pub certified: RuleCount,
    /// Rules evaluated through the operator graph.
    pub evaluated: RuleCount,
    /// Rules that produced at least one finding row or carried block.
    pub productive: RuleCount,
    /// Rules that produced zero rows after evaluation.
    pub empty: RuleCount,
    /// Rules that ended in `RuleAnswer::Refused`.
    pub refused: RuleCount,
    /// Operator step runs executed during this file scan.
    pub step_runs: StepCount,
    /// Operator nodes materialized during this file scan.
    pub nodes_made: StepCount,
    /// Distinct literal pairs scanned during contents screening.
    pub distinct_pairs: Count,
    /// Literal positions inspected during contents screening.
    pub literal_positions: Count,
    /// In-visit project layout reads counted for this file.
    pub visit_projects: Count,
}

impl Default for ScanCounters {
    fn default() -> Self {
        Self {
            files_lent: Count::from(0_usize),
            skipped: RuleCount::default(),
            certified: RuleCount::default(),
            evaluated: RuleCount::default(),
            productive: RuleCount::default(),
            empty: RuleCount::default(),
            refused: RuleCount::default(),
            step_runs: StepCount::from(0_u64),
            nodes_made: StepCount::from(0_u64),
            distinct_pairs: Count::from(0_usize),
            literal_positions: Count::from(0_usize),
            visit_projects: Count::from(0_usize),
        }
    }
}

/// Result returned by `ScanServicePort::scan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanResult {
    /// Counters accumulated before return (merged by caller on both `Ok` and `Err`).
    pub counters: ScanCounters,
    /// File-level status (`Err` only for reader non-delivery, walk failure, or project-table fault).
    pub status: Result<(), ScanError>,
}
