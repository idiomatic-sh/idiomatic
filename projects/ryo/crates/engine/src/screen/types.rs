//! Public data types, immutable shared `Screens`, `ScreenRequirements`, and worker `ScreenScratch`.

use super::constants::{
    OVERFLOW_RADIX_SLOTS, REQUIREMENT_LANGUAGE_SLOTS, REQUIREMENT_PAGE_RULES,
    REQUIREMENT_RULE_PAGES,
};
use crate::screen::concepts::clauses::types::{
    ClauseSpelling, ClauseTable, FileClauseState, RuleRequirements,
};
use crate::screen::concepts::compile::types::{RootIndex, WitnessProgram};
use crate::screen::concepts::exact::types::{ExactOutputColumn, LocationColumn};
use crate::screen::concepts::witness_run::types::{BitWord, WitnessBitMask, WitnessEvalState};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::TreeNeed;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::Presence;
use std::cell::Ref;
use std::iter::Enumerate;
use std::iter::Zip;
use std::slice::Iter;
use std::sync::{Arc, OnceLock};

mod conversions;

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

/// Closed vocabulary of screen measurement count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScreenCount {
    /// Input rules, bindings, or guards count.
    RowsIn,
    /// Surviving rules, bindings, roots, or certificates count.
    RowsOut,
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
    /// Preparation vocabulary; file projection uses `ScreenFileServicePort::field_words` indexed by tree code.
    pub fields: &'a [NameText<'static>],
    /// Declared source-word columns for this language (empty when undeclared).
    pub word_columns: &'a [DeclaredColumn],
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
    pub(crate) columns: &'a [LocationColumn],
    /// The proved nodes.
    pub(crate) nodes: NodeSet<'a>,
}

/// The proved nodes and generalized output columns of one emit of an `ExactCandidate` rule.
#[derive(Clone, Copy, Debug)]
pub struct CertifiedNodes<'a> {
    /// Generalized output columns (`Location`, `NodeKind`, `NodeText`, or `Constant`).
    pub(crate) columns: &'a [ExactOutputColumn],
    /// Whether `EveryRow` publication must deduplicate equal projected rows in encounter order.
    pub(crate) distinct: Presence,
    /// The proved tree positions.
    pub(crate) nodes: NodeSet<'a>,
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

/// The answer of `ScreenFileServicePort::words`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionWords<'a> {
    /// No rule asked for words.
    NotProjected,
    /// One word per tree position.
    Projected(&'a [TextId]),
}

/// The answer of `ScreenFileServicePort::rows_known`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowsKnown {
    /// The relation has none.
    NoRows,
    /// The relation has rows.
    Rows,
    /// Not known without filling.
    Unknown,
}

/// One word in the file projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenWord<'a> {
    /// The value cannot be decoded. Keep the file eligible for evaluation.
    Unknown,
    /// Numbered word eligible for the tagged worker cache.
    Known(TextId),
    /// The cell's text, when its word has no number; tested directly, never kept.
    Text(TextBytes<'a>),
}

/// Unfiltered per-rule file prerequisites derived once per `(rule, target)` and shared
/// across preparations; each preparation filters `candidate_words` via its classifier.
#[derive(Debug, Default)]
pub(crate) struct RawRuleRequirements {
    /// Complete unfiltered requirements returned directly when every candidate word is an identifier.
    pub unfiltered: Arc<RuleRequirements>,
    /// Deduplicated candidate word spellings in canonical sorted order across `unfiltered.words`.
    pub candidate_words: Box<[ClauseSpelling]>,
}

/// Lock-free-read, derive-once radix-16 overflow trie mapping high `LanguageNumber` values to target cells.
#[derive(Debug, Default)]
pub(crate) struct OverflowTargetMap {
    /// Terminal write-once raw requirement cells at this radix depth.
    pub direct: [OnceLock<Arc<RawRuleRequirements>>; OVERFLOW_RADIX_SLOTS],
    /// Lazily initialized next-nibble branch nodes (at most 8 levels deep for `u32`).
    pub next: [OnceLock<Box<OverflowTargetMap>>; OVERFLOW_RADIX_SLOTS],
}

/// Dense per-target `OnceLock` cells for one rule ordinal inside [`ScreenRequirements`].
#[derive(Debug, Default)]
pub(crate) struct RuleCacheSlot {
    /// Cached raw requirements for unclaimed files (`ScreenTarget::Unclaimed`).
    pub unclaimed: OnceLock<Arc<RawRuleRequirements>>,
    /// Lazily allocated dense per-language `OnceLock` slots covering the first
    /// [`REQUIREMENT_LANGUAGE_SLOTS`] claimed languages.
    pub languages: OnceLock<Box<[OnceLock<Arc<RawRuleRequirements>>; REQUIREMENT_LANGUAGE_SLOTS]>>,
    /// Sparse lock-free-read overflow trie for `LanguageNumber` values beyond [`REQUIREMENT_LANGUAGE_SLOTS`].
    pub extra_languages: OnceLock<Box<OverflowTargetMap>>,
}

/// One page of [`REQUIREMENT_PAGE_RULES`] dense [`RuleCacheSlot`] entries inside [`ScreenRequirements`].
pub(crate) type RuleCachePage = [RuleCacheSlot; REQUIREMENT_PAGE_RULES];

/// Lock-free-read, derive-once radix-16 overflow trie mapping high `RuleOrdinal` values to [`RuleCacheSlot`]s.
#[derive(Debug, Default)]
pub(crate) struct OverflowRuleMap {
    /// Terminal write-once rule cache slots at this radix depth.
    pub direct: [OnceLock<Box<RuleCacheSlot>>; OVERFLOW_RADIX_SLOTS],
    /// Lazily initialized next-nibble branch nodes (at most 8 levels deep for `u32`).
    pub next: [OnceLock<Box<OverflowRuleMap>>; OVERFLOW_RADIX_SLOTS],
}

/// Per-program requirement cache belonging to one loaded `Programs`, shared by every worker.
///
/// Uses lazily allocated dense `RuleCachePage`s and per-target [`OnceLock`] cells providing
/// lock-free reads and bounded-depth lookup with synchronized derive-once initialization across
/// concurrent callers, constant drop depth, and zero linear bucket scans.
#[derive(Debug)]
pub struct ScreenRequirements {
    /// Paged dense `OnceLock`-initialized rule slot blocks for O(1) lookup by `RuleOrdinal`.
    pub(crate) pages: Box<[OnceLock<Box<RuleCachePage>>; REQUIREMENT_RULE_PAGES]>,
    /// Bounded-depth overflow trie with synchronized initialization for rule ordinals at or above [`REQUIREMENT_RULE_PAGES`] * [`REQUIREMENT_PAGE_RULES`].
    pub(crate) overflow: OnceLock<Box<OverflowRuleMap>>,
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
pub enum NonAsciiBareWord {
    /// No bare non-ASCII identifier-like token was seen in this file.
    #[default]
    Absent,
    /// At least one bare non-ASCII identifier-like token was seen; bypass `FactColumn` word skips.
    Present,
}

/// Half-open index range into [`ScreenScratch::exact_masks`] for one certified binding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExactMaskRange {
    /// Inclusive start slot in [`ScreenScratch::exact_masks`].
    pub start: Count,
    /// Exclusive end slot in [`ScreenScratch::exact_masks`].
    pub end: Count,
}

/// Whether a binding was proved excluded in `contents` and deferred to `checks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeferredExclusion(pub Presence);

/// One worker's mutable state for screening files: shared between `contents` and `checks`.
#[derive(Debug, Default)]
pub struct ScreenScratch {
    /// File-local content-clause memo and deferred-exclusion set.
    pub(crate) clauses: FileClauseState,
    /// File-local witness evaluation state plus cross-file 4096-slot tagged cache.
    pub(crate) eval: WitnessEvalState,
    /// Per-binding carried-input absence masks for `Verdict::Absent`.
    pub(crate) absent: FxHashMap<BindingNumber, Vec<Presence>>,
    /// Flat reusable pool of certified exact masks retained across files so warm files avoid
    /// per-rule heap allocations (`exact_masks_len` tracks active entries for the current file).
    pub(crate) exact_masks: Vec<WitnessBitMask>,
    /// Active prefix length of [`Self::exact_masks`] for the current file.
    pub(crate) exact_masks_len: Count,
    /// Per-binding slice ranges into [`Self::exact_masks`] for `Verdict::ExactCandidate`.
    pub(crate) exact: FxHashMap<BindingNumber, ExactMaskRange>,
    /// Reusable per-file `Symbol -> TextId` cache for `project_position_words` (`TextId(u32::MAX)` = unmapped).
    pub(crate) symbol_word_cache: Vec<TextId>,
    /// Whether this file contains a bare non-ASCII identifier-like token.
    pub(crate) non_ascii_bare_word: NonAsciiBareWord,
}

/// The read-only plan summary used by the scheduler.
#[derive(Debug)]
pub struct ScreenPlan<'a> {
    /// Relations to ask before checks.
    pub asked_first: &'a [Relation],
    /// Number of first-time requirement cache insertions.
    pub requirement_programs: Count,
    /// Number of exact proofs retained.
    pub certified_roots: Count,
}

/// Binding-specific projections of a shared plan.
#[derive(Debug)]
pub struct ScreenDemand<'a> {
    /// Extra tree projections for this binding.
    pub tree_needs: &'a [TreeNeed],
    /// Whether contents checks require position words.
    pub has_word_clauses: Presence,
    /// Whether to intern unseen words.
    pub needs_word_interning: Presence,
}

/// Counters from the current file.
#[derive(Debug, Clone, Copy)]
pub struct ScreenResults {
    /// New literal positions indexed.
    pub literal_positions: Count,
    /// Bindings that reached witness evaluation.
    pub distinct_pairs: Count,
}

/// Certified emits, preserving gaps between roots and matching masks.
#[derive(Debug)]
pub struct LocatedNodesIter<'a> {
    /// Plan owning the root certificates.
    pub(super) program: &'a WitnessProgram,
    /// Root ids and masks in original emit order.
    pub(super) roots: Zip<Iter<'a, RootIndex>, Iter<'a, WitnessBitMask>>,
}

/// Generalized certified emits, preserving gaps between roots and matching masks.
#[derive(Debug)]
pub struct CertifiedNodesIter<'a> {
    /// Plan owning the root certificates.
    pub(super) program: &'a WitnessProgram,
    /// Root ids and masks in original emit order.
    pub(super) roots: Zip<Iter<'a, RootIndex>, Iter<'a, WitnessBitMask>>,
}

/// Ascending positions of the remaining set bits.
#[derive(Debug)]
pub struct NodeSetIter<'a> {
    /// Next word and its offset.
    pub(super) rest: Enumerate<Iter<'a, BitWord>>,
    /// First position of the current word.
    pub(super) base: Count,
    /// Unread bits in the current word.
    pub(super) bits: BitWord,
}

/// Text borrowed from a stable vocabulary or a lazily filled dictionary.
#[derive(Debug)]
pub enum ScreenText<'a> {
    /// Stable bytes.
    Direct(&'a [ScreenByte]),
    /// Bytes held by a live cell borrow.
    Lent(Ref<'a, [ScreenByte]>),
}

/// One byte in a screened symbol spelling.
type ScreenByte = u8;

/// Location proofs for a binding, retaining a gap for every uncertified root.
#[derive(Debug)]
pub struct RootColumnsIter<'a> {
    /// Program holding the sorted certificates.
    pub(super) program: &'a WitnessProgram,
    /// Remaining roots in emit order.
    pub(super) roots: Iter<'a, RootIndex>,
}
