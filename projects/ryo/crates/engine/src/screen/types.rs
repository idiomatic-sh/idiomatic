//! Public data types, immutable shared `Screens`, `ScreenRequirements`, and worker `ScreenScratch`.
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, OUTCOME_ABSENT, OUTCOME_DEFERRED_EMPTY, OUTCOME_EXACT_CANDIDATE,
    OUTCOME_RUN, OUTCOME_SKIP, POINT_CHECKS_EXACT, POINT_CHECKS_FACT_WORDS,
    POINT_CHECKS_ROW_GUARDS, POINT_CHECKS_WITNESS, POINT_CONTENTS_POPULATE, POINT_PREPARE_ARRANGE,
    POINT_PREPARE_BIND_ATOMS, POINT_PREPARE_BIND_CLAUSES, POINT_PREPARE_COMPACT,
    POINT_PREPARE_LIVE, POINT_PREPARE_PATTERN, POINT_PREPARE_PROOF, POINT_PREPARE_ROOTS,
    POINT_PREPARE_ROWS_AND_SKIPS, POINT_PREPARE_SCREENS, POINT_SCREEN_CHECKS,
    POINT_SCREEN_CONTENTS,
};
use crate::screen::concepts::clauses::types::{ClauseTable, FileClauseState, RuleRequirements};
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::witness_run::types::{BitWord, WitnessBitMask, WitnessEvalState};
use instrumentation::{CountName, OutcomeName, PointName};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{LanguageNumber, SourceWords};
use ryo_operators::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::TreeNeed;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::Presence;
use std::sync::{Arc, Mutex};

/// Closed vocabulary of screen measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScreenPoint {
    /// Whole `ScreenService::prepare_screens` call.
    PrepareScreens,
    /// Live-root discovery during preparation.
    PrepareLive,
    /// Exact certificate finalization during preparation.
    PrepareProof,
    /// Rows-and-skips demand collection (`asked_first` and `tree_needs`).
    PrepareRowsAndSkips,
    /// Witness root compilation during preparation.
    PrepareRoots,
    /// Witness test-pricing arrangement (`CostServicePort::arrange`).
    PrepareArrange,
    /// Reachability compaction after scheduling.
    PrepareCompact,
    /// Compile or retrieve a compiled pattern.
    PreparePattern,
    /// Content-clause requirement derivation during preparation.
    PrepareBindClauses,
    /// Content-clause atom interning during preparation.
    PrepareBindAtoms,
    /// Per-file contents pass (`ClausesService::contents`).
    ScreenContents,
    /// File projection population during contents screening.
    ContentsPopulate,
    /// Per-file witness checks pass (`WitnessRunService::checks`).
    ScreenChecks,
    /// Row-guard evaluation during checks.
    ChecksRowGuards,
    /// Match a pattern against words in one fact column.
    ChecksFactWords,
    /// Witness expression evaluation during checks.
    ChecksWitness,
    /// Exact certificate evaluation during checks.
    ChecksExact,
}

impl From<ScreenPoint> for PointName {
    fn from(value: ScreenPoint) -> Self {
        match value {
            ScreenPoint::PrepareScreens => {
                const { instrumentation::point_literal(POINT_PREPARE_SCREENS) }
            }
            ScreenPoint::PrepareLive => {
                const { instrumentation::point_literal(POINT_PREPARE_LIVE) }
            }
            ScreenPoint::PrepareProof => {
                const { instrumentation::point_literal(POINT_PREPARE_PROOF) }
            }
            ScreenPoint::PrepareRowsAndSkips => {
                const { instrumentation::point_literal(POINT_PREPARE_ROWS_AND_SKIPS) }
            }
            ScreenPoint::PrepareRoots => {
                const { instrumentation::point_literal(POINT_PREPARE_ROOTS) }
            }
            ScreenPoint::PrepareCompact => {
                const { instrumentation::point_literal(POINT_PREPARE_COMPACT) }
            }
            ScreenPoint::PreparePattern => {
                const { instrumentation::point_literal(POINT_PREPARE_PATTERN) }
            }
            ScreenPoint::PrepareArrange => {
                const { instrumentation::point_literal(POINT_PREPARE_ARRANGE) }
            }
            ScreenPoint::PrepareBindClauses => {
                const { instrumentation::point_literal(POINT_PREPARE_BIND_CLAUSES) }
            }
            ScreenPoint::PrepareBindAtoms => {
                const { instrumentation::point_literal(POINT_PREPARE_BIND_ATOMS) }
            }
            ScreenPoint::ScreenContents => {
                const { instrumentation::point_literal(POINT_SCREEN_CONTENTS) }
            }
            ScreenPoint::ContentsPopulate => {
                const { instrumentation::point_literal(POINT_CONTENTS_POPULATE) }
            }
            ScreenPoint::ScreenChecks => {
                const { instrumentation::point_literal(POINT_SCREEN_CHECKS) }
            }
            ScreenPoint::ChecksFactWords => {
                const { instrumentation::point_literal(POINT_CHECKS_FACT_WORDS) }
            }
            ScreenPoint::ChecksRowGuards => {
                const { instrumentation::point_literal(POINT_CHECKS_ROW_GUARDS) }
            }
            ScreenPoint::ChecksWitness => {
                const { instrumentation::point_literal(POINT_CHECKS_WITNESS) }
            }
            ScreenPoint::ChecksExact => {
                const { instrumentation::point_literal(POINT_CHECKS_EXACT) }
            }
        }
    }
}

/// Closed vocabulary of screen measurement count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScreenCount {
    /// Input rules, bindings, or guards count.
    RowsIn,
    /// Surviving rules, bindings, roots, or certificates count.
    RowsOut,
}

impl From<ScreenCount> for CountName {
    fn from(value: ScreenCount) -> Self {
        match value {
            ScreenCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            ScreenCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

/// Closed vocabulary of per-binding screen outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScreenOutcome {
    /// Binding left to run.
    Run,
    /// Cross-file binding with absent local inputs.
    Absent,
    /// Binding retired early as empty.
    Skip,
    /// Binding offering certified exact nodes.
    ExactCandidate,
    /// Binding proposed empty pending late coverage.
    DeferredEmpty,
}

impl From<ScreenOutcome> for OutcomeName {
    fn from(value: ScreenOutcome) -> Self {
        match value {
            ScreenOutcome::Run => const { instrumentation::outcome_literal(OUTCOME_RUN) },
            ScreenOutcome::Absent => const { instrumentation::outcome_literal(OUTCOME_ABSENT) },
            ScreenOutcome::Skip => const { instrumentation::outcome_literal(OUTCOME_SKIP) },
            ScreenOutcome::ExactCandidate => {
                const { instrumentation::outcome_literal(OUTCOME_EXACT_CANDIDATE) }
            }
            ScreenOutcome::DeferredEmpty => {
                const { instrumentation::outcome_literal(OUTCOME_DEFERRED_EMPTY) }
            }
        }
    }
}

/// The screen's answer for one rule binding on one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Verdict {
    /// The rule can find rows only through inputs carried from other files.
    Absent,
    /// Proposed empty result pending execute's late coverage check.
    DeferredEmpty,
    /// Screen offers exact nodes for projected words on an eligible whole, uncut binding.
    ExactCandidate,
    /// The rule may find something; execute runs it.
    Run,
    /// A committed empty answer.
    Skip,
}

/// What a preparation is for, covering claimed languages and unclaimed files alike.
#[derive(Clone, Copy, Debug)]
pub enum ScreenTarget<'a> {
    /// The screens of one language's files.
    Claimed(&'a ScreenLanguage<'a>),
    /// The screens of files no language claims: no kinds, fields, or words.
    Unclaimed,
}

/// What a language tells the screen, filled by the caller from the language contract.
#[derive(Clone, Copy, Debug)]
pub struct ScreenLanguage<'a> {
    /// The language's number, the key the requirement cache keeps its rules' requirements under.
    pub language: LanguageNumber,
    /// The language's node kind names.
    pub kinds: &'a [NameText<'static>],
    /// Preparation vocabulary; file projection uses `ScreenFile::field_words` indexed by tree code.
    pub fields: &'a [NameText<'static>],
    /// The language's source words.
    pub words: SourceWords,
    /// What the language offers for each relation.
    pub relations: &'a [RelationOffer],
}

/// One relation and what the language offers for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationOffer {
    /// The catalog relation.
    pub relation: Relation,
    /// What is offered for that relation.
    pub offered: Offered,
}

/// How a language offers one relation, so the screen knows what it may test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered {
    /// Whether the relation is a numbered projection.
    pub numbered: Numbering,
    /// How the relation expands.
    pub expands: Expansions,
    /// Whether the language fills it at all.
    pub available: Availability,
    /// Whether the relation can be absent from a file.
    pub absent: Presence,
}

/// Whether a relation is a numbered projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Numbering {
    /// It is numbered.
    Numbered,
    /// It is not.
    Unnumbered,
}

/// Whether a language fills a relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Availability {
    /// It fills it.
    Available,
    /// It does not.
    Unavailable,
}

/// Whether a node set is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Occupancy {
    /// No position.
    Empty,
    /// At least one position.
    Occupied,
}

/// A borrowed set of tree positions; opaque, so no bit mask crosses the boundary.
#[derive(Clone, Copy, Debug)]
pub struct NodeSet<'a> {
    /// Borrowed bitset words encoding present tree positions.
    pub(crate) words: &'a [BitWord],
}

/// The nodes one emit of an `ExactCandidate` rule proved, with the columns to write them under.
#[derive(Clone, Copy, Debug)]
pub struct LocatedNodes<'a> {
    /// The location columns of the emit.
    pub columns: &'a [LocationColumn],
    /// The proved nodes.
    pub nodes: NodeSet<'a>,
}

/// Which projections the language says are complete, so the screen never skips on an incomplete one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Completeness {
    /// The kind projection.
    pub kinds: ProjectionCoverage,
    /// The field projection.
    pub fields: ProjectionCoverage,
    /// The word projection.
    pub words: ProjectionCoverage,
}

/// Whether a projection is complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProjectionCoverage {
    /// Every item is projected.
    Complete,
    /// Some items may be missing.
    Partial,
}

/// Whether the language read the file whole or recovered its tree from syntax errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ParseRecovery {
    /// Complete syntax or the empty no-reader tree; host facts remain available.
    Whole,
    /// Incomplete syntax recovered by the reader; suppress the witness pass.
    Recovered,
}

/// Runtime contribution of a successfully installed crossing projection to the absence mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainDemand {
    /// Include the dead origin when the projection needs its domain.
    Needed,
    /// Declined, absent, or undemanded projection leaves the bit alone.
    Unneeded,
}

/// The result of lending a fact table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facts<R> {
    /// The filled relation's reader (zero rows included).
    Rows(R),
    /// The relation cannot be read here; the screen never skips on it.
    Unknown,
}

/// The answer of `ScreenFile::words`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionWords<'a> {
    /// No rule asked for words.
    NotProjected,
    /// One word per tree position.
    Projected(&'a [TextId]),
}

/// The answer of `ScreenFile::rows_known`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowsKnown {
    /// The relation has none.
    NoRows,
    /// The relation has rows.
    Rows,
    /// Not known without filling.
    Unknown,
}

/// The answer of `ScreenFile::any_word`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WordScan {
    /// A word matched.
    Matched,
    /// No word matched.
    NoneMatched,
    /// Not known without filling.
    Unknown,
}

/// The answer of the test `any_word` is handed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WordMatch {
    /// The word matches.
    Matches,
    /// It does not.
    Misses,
}

/// One cell `any_word` hands its test, so a word the worker's dictionary lacks is still tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenWord<'a> {
    /// Numbered word eligible for the tagged worker cache.
    Known(TextId),
    /// The cell's text, when its word has no number; tested directly, never kept.
    Text(TextBytes<'a>),
}

/// Target key distinguishing claimed languages from unclaimed files in [`ScreenRequirements`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TargetCacheKey {
    /// One claimed language.
    Claimed(LanguageNumber),
    /// Unclaimed files.
    Unclaimed,
}

/// Per-rule lock holding cached file requirements across targets for one loaded `Programs`.
#[derive(Debug, Default)]
pub(crate) struct ProgramRequirementSlot {
    /// Cached requirements keyed by target language.
    pub by_target: Mutex<FxHashMap<TargetCacheKey, Arc<RuleRequirements>>>,
}

/// Per-program requirement cache belonging to one loaded `Programs`, shared by every worker.
#[derive(Debug)]
pub struct ScreenRequirements {
    /// Per-program lock slots indexed by `RuleOrdinal`, synchronizing each program independently.
    pub(crate) programs: Mutex<FxHashMap<RuleOrdinal, Arc<ProgramRequirementSlot>>>,
}

/// Immutable, `Send + Sync` screens shared by workers for one target.
#[derive(Debug)]
pub struct Screens {
    /// Compiled witness program for this target.
    pub(crate) program: WitnessProgram,
    /// Deduplicated content-screen clauses for this target.
    pub(crate) clauses: ClauseTable,
    /// Relations to fill in one provider call before the checks pass runs.
    pub(crate) asked_first: Box<[Relation]>,
    /// Union of binding and clause tree projection needs, keyed by `BindingNumber`.
    pub(crate) tree_needs: FxHashMap<BindingNumber, Box<[TreeNeed]>>,
    /// Bindings whose witness program evaluates pattern predicates (`TextMatching`/`SyntaxMatches`)
    /// over arbitrary unseen position words and therefore require interning file words into `Dictionary`.
    pub(crate) word_intern_bindings: FxHashSet<BindingNumber>,
    /// Number of first requirement insertions performed during this preparation.
    pub(crate) requirement_programs: Count,
}

/// Whether the current file carries a bare non-ASCII identifier-like token whose Unicode
/// normalization could produce an identifier spelling absent from raw source tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NonAsciiBareWord {
    /// No bare non-ASCII identifier-like token was seen in this file.
    #[default]
    Absent,
    /// At least one bare non-ASCII identifier-like token was seen; bypass `FactColumn` word skips.
    Present,
}

/// One worker's mutable state for screening files: shared between `contents` and `checks`.
#[derive(Debug, Default)]
pub struct ScreenScratch {
    /// File-local content-clause memo and deferred-exclusion set.
    pub(crate) clauses: FileClauseState,
    /// File-local witness evaluation state plus cross-file 4096-slot tagged cache.
    pub(crate) eval: WitnessEvalState,
    /// Per-binding carried-input absence masks for `Verdict::Absent`.
    pub(crate) absent: FxHashMap<BindingNumber, Vec<Presence>>,
    /// Per-binding certified exact node sets for `Verdict::ExactCandidate`.
    pub(crate) exact: FxHashMap<BindingNumber, Vec<WitnessBitMask>>,
    /// Reusable per-file `Symbol -> TextId` cache for `project_position_words` (`TextId(u32::MAX)` = unmapped).
    pub(crate) symbol_word_cache: Vec<TextId>,
    /// Whether this file contains a bare non-ASCII identifier-like token.
    pub(crate) non_ascii_bare_word: NonAsciiBareWord,
}

/// Dependencies selected by the screen owner before preparing any files.
#[derive(Debug)]
pub struct ScreenParts<P, D, C, W, M, A, R, I> {
    /// Cost-ordering strategy for witness programs.
    pub price: P,
    /// Bind literal and witness vocabulary.
    pub dictionaries: D,
    /// Contents-pass strategy.
    pub clauses: C,
    /// Checks-pass strategy.
    pub witness_run: W,
    /// Comparison binder for regex and grouped glob patterns.
    pub compare: M,
    /// Exact analysis bound to the selected catalogs and measuring kit.
    pub exact: A,
    /// Static relation description lookup.
    pub description: R,
    /// Measuring adapter.
    pub instruments: I,
}

/// Preparation inputs supplied at the engine boundary.
#[derive(Debug)]
pub struct CostInputs<C, P, I> {
    /// Compaction policy applied to the ordered instructions.
    pub compactor: C,
    /// Price assigned to each witness family.
    pub price: P,
    /// Recorder for this preparation pass.
    pub instruments: I,
}

/// Sources of relation metadata and operator semantics for screen certification.
#[derive(Debug)]
pub struct ExactInputs<C, O, I> {
    /// Relation shapes and scopes.
    pub catalog: C,
    /// Resolves calls to operator identities.
    pub operators: O,
    /// Recorder used during clause derivation.
    pub instruments: I,
}
