//! Public data types, immutable shared `Screens`, `ScreenRequirements`, and worker `ScreenScratch`.

use crate::screen::concepts::clauses::types::{ClauseTable, FileClauseState, RuleRequirements};
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::concepts::evaluate::constants::BITS_PER_WORD;
use crate::screen::concepts::evaluate::types::{BitWord, WitnessBitMask, WitnessEvalState};
use crate::screen::concepts::exact::types::LocationColumn;
use rustc_hash::FxHashMap;
use ryo_language::{LanguageNumber, SourceWords};
use ryo_operators::RuleOrdinal;
use ryo_plan::BindingNumber;
use ryo_programs::TreeNeed;
use ryo_relations::{Expansions, Relation};
use ryo_symbols::{TextBytes, TextId};
use ryo_table::{Count, NameText, Position};
use ryo_tree::Presence;
use std::sync::{Arc, Mutex};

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
pub struct NodeSet<'a>(&'a [BitWord]);

impl<'a> NodeSet<'a> {
    /// Constructs a `NodeSet` over a borrowed bitset word slice.
    #[must_use = "Return NodeSet inside LocatedNodes to expose proved positions."]
    pub(crate) const fn from_words(words: &'a [BitWord]) -> Self {
        Self(words)
    }

    /// Yields each position once, in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = Position> + '_ {
        self.0
            .iter()
            .enumerate()
            .flat_map(|(word_idx, word)| BitWordIter {
                base: Count::from(word_idx.saturating_mul(BITS_PER_WORD)),
                bits: *word,
            })
    }

    /// Reports whether the set holds any position.
    #[must_use = "Inspect occupancy before preparing rows for an ExactCandidate verdict."]
    pub fn occupancy(&self) -> Occupancy {
        if self.0.iter().any(|word| word.0 != 0_u64) {
            Occupancy::Occupied
        } else {
            Occupancy::Empty
        }
    }
}

/// Iterator over set bit positions within one 64-bit word.
struct BitWordIter {
    /// Starting position index of this word (`word_idx * 64`).
    base: Count,
    /// Remaining unread set bits.
    bits: BitWord,
}

impl Iterator for BitWordIter {
    type Item = Position;

    fn next(&mut self) -> Option<Self::Item> {
        if self.bits.0 == 0_u64 {
            return None;
        }
        let tz = usize::try_from(self.bits.0.trailing_zeros()).unwrap_or(0_usize);
        self.bits.0 &= self.bits.0.wrapping_sub(1_u64);
        let pos = u32::try_from(usize::from(self.base).saturating_add(tz)).unwrap_or(u32::MAX);
        Some(Position::from(pos))
    }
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

/// Private backing storage for [`ScreenRequirements`].
#[derive(Debug, Default)]
pub(crate) struct ScreenRequirementsState {
    /// Per-program lock slots indexed by `RuleOrdinal`, synchronizing each program independently.
    pub programs: Mutex<FxHashMap<RuleOrdinal, Arc<ProgramRequirementSlot>>>,
}

/// Per-program requirement cache belonging to one loaded `Programs`, shared by every worker.
#[derive(Debug, Default)]
pub struct ScreenRequirements(ScreenRequirementsState);

impl AsRef<ScreenRequirementsState> for ScreenRequirements {
    fn as_ref(&self) -> &ScreenRequirementsState {
        &self.0
    }
}

/// Private backing storage for [`Screens`].
#[derive(Debug)]
pub(crate) struct ScreensState {
    /// Compiled witness program for this target.
    pub program: WitnessProgram,
    /// Deduplicated content-screen clauses for this target.
    pub clauses: ClauseTable,
    /// Relations to fill in one provider call before the checks pass runs.
    pub asked_first: Box<[Relation]>,
    /// Union of binding and clause tree projection needs, keyed by `BindingNumber`.
    pub tree_needs: FxHashMap<BindingNumber, Box<[TreeNeed]>>,
    /// Number of first requirement insertions performed during this preparation.
    pub requirement_programs: Count,
}

/// Immutable, `Send + Sync` screens shared by workers for one target.
#[derive(Debug)]
pub struct Screens(ScreensState);

impl From<ScreensState> for Screens {
    fn from(value: ScreensState) -> Self {
        Self(value)
    }
}

impl AsRef<ScreensState> for Screens {
    fn as_ref(&self) -> &ScreensState {
        &self.0
    }
}

/// Private backing storage for [`ScreenScratch`].
#[derive(Debug, Default)]
pub(crate) struct ScreenScratchState {
    /// File-local content-clause memo and deferred-exclusion set.
    pub clauses: FileClauseState,
    /// File-local witness evaluation state plus cross-file 4096-slot tagged cache.
    pub eval: WitnessEvalState,
    /// Per-binding carried-input absence masks for `Verdict::Absent`.
    pub absent: FxHashMap<BindingNumber, Vec<Presence>>,
    /// Per-binding certified exact node sets for `Verdict::ExactCandidate`.
    pub exact: FxHashMap<BindingNumber, Vec<WitnessBitMask>>,
}

/// One worker's mutable state for screening files: shared between `contents` and `checks`.
#[derive(Debug, Default)]
pub struct ScreenScratch(ScreenScratchState);

impl AsRef<ScreenScratchState> for ScreenScratch {
    fn as_ref(&self) -> &ScreenScratchState {
        &self.0
    }
}

impl AsMut<ScreenScratchState> for ScreenScratch {
    fn as_mut(&mut self) -> &mut ScreenScratchState {
        &mut self.0
    }
}

impl ScreenScratch {
    /// For an `Absent` rule: per carried input, whether this file has none.
    #[must_use = "Inspect the returned Presence slice to skip absent carried inputs."]
    pub fn absent(&self, binding: BindingNumber) -> &[Presence] {
        self.0.absent.get(&binding).map_or(&[], Vec::as_slice)
    }

    /// For an `ExactCandidate` rule: the proved nodes, one item per emit.
    pub fn located<'a>(
        &'a self,
        screens: &'a Screens,
        binding: BindingNumber,
    ) -> impl Iterator<Item = LocatedNodes<'a>> {
        let masks = self.0.exact.get(&binding).map_or(&[][..], Vec::as_slice);
        let prog_state = screens.0.program.as_ref();
        let roots = prog_state
            .by_binding
            .get(&binding)
            .map_or(&[][..], |plan| plan.roots.as_ref());
        roots
            .iter()
            .zip(masks.iter())
            .filter_map(|(root_idx, mask)| {
                let Ok(cert_pos) = prog_state
                    .exact
                    .binary_search_by_key(root_idx, |cert| cert.root)
                else {
                    return None;
                };
                let cert = prog_state.exact.get(cert_pos)?;
                Some(LocatedNodes {
                    columns: &cert.columns,
                    nodes: NodeSet::from_words(&mask.words),
                })
            })
    }

    /// New positions indexed on demand in this file; reset at entry and counts only extensions.
    #[must_use = "Read the last-file literal position delta into execution counters."]
    pub fn literal_positions(&self) -> Count {
        self.0.eval.literal_positions.scanned_delta
    }

    /// Whole bindings reaching witness evaluation after exclusion, before testing all exact roots.
    #[must_use = "Read the last-file distinct pairs delta into execution counters."]
    pub fn distinct_pairs(&self) -> Count {
        self.0.eval.distinct_pairs
    }
}
