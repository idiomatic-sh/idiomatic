//! Data contracts for prepared scalar cells and borrowed spellings.
use super::types::{AnswerBank, BlockIndex, DynamicPatternKey, PageSlab, SymbolSet};
use crate::compare::collections::functions::interface::{FunctionKind, PredicateMode};
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::{Function, LiteralText, PredicateOutcome, Scalar};
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::{CellKind, CellWord};
use std::borrow::{Borrow, Cow};
use std::cmp::Ordering;

/// A selected implementation compatible with the authored result kind and glob arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SelectedFunction(pub Function);

impl TryFrom<(Function, Function)> for SelectedFunction {
    type Error = OperatorFault;
    #[inline]
    fn try_from((function, item): (Function, Function)) -> Result<Self, Self::Error> {
        if FunctionKind::from(function) != FunctionKind::from(item)
            || (PredicateMode::from(function) == PredicateMode::Patterns
                && PredicateMode::from(item) != PredicateMode::Patterns)
        {
            return Err(OperatorFault::WrongBinding);
        }
        Ok(Self(item))
    }
}

/// A typed word read from a row or produced by a scalar call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScalarCell(pub CellKind, pub CellWord);

/// The spelling of a rendered cell; dictionary and path bytes are borrowed whenever possible.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(crate) struct WordSpelling<'a>(pub Cow<'a, [u8]>);

impl From<bool> for ScalarCell {
    fn from(value: bool) -> Self {
        Self(CellKind::Flag, u64::from(value).into())
    }
}

impl From<PredicateOutcome> for ScalarCell {
    fn from(value: PredicateOutcome) -> Self {
        Self::from(value == PredicateOutcome::Holds)
    }
}

/// Owned pattern bytes keyed in [`PatternCache`] with zero-copy slice lookup.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PatternBytes(pub Box<[u8]>);

impl Borrow<[u8]> for PatternBytes {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

/// Owned multi-pattern glob list keyed in [`PatternCache`] with zero-copy slice lookup.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlobPatternList(pub Box<[LiteralText]>);

impl Borrow<[LiteralText]> for GlobPatternList {
    fn borrow(&self) -> &[LiteralText] {
        &self.0
    }
}

/// Per-prepare deduplication cache for compiled byte regexes and glob sets.
#[derive(Debug, Default)]
pub(crate) struct PatternCache {
    /// Compiled `Function::Matches` regular expressions (and cached parse refusals) by raw bytes.
    pub matches: FxHashMap<PatternBytes, Result<Regex, OperatorFault>>,
    /// Compiled single-pattern `Function::GlobAny` programs by raw pattern bytes.
    pub single_globs: FxHashMap<PatternBytes, TextGlobProgram>,
    /// Compiled multi-pattern `bind_globs` programs by authored pattern slice.
    pub multi_globs: FxHashMap<GlobPatternList, TextGlobProgram>,
    /// Compiled raw byte regular expressions for `Replace` and `SourceMatches` by pattern bytes.
    pub raw_regexes: FxHashMap<PatternBytes, Result<Regex, OperatorFault>>,
}

/// Lifetime scope of a dynamically compiled pattern inside [`super::types::AnswerBank`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DynamicPatternScope {
    /// Pattern `TextId` belongs to the frozen base dictionary and survives across files.
    Base,
    /// Pattern `TextId` belongs to the per-file local dictionary and clears at file end.
    Local,
}

/// Cache occupancy status for a dynamic pattern lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DynamicPatternState {
    /// Compiled pattern is already cached in [`super::types::AnswerBank`].
    Cached,
    /// Caller must compile the pattern via its injected [`crate::compare::interface::CompareServicePort`] collaborator and store it.
    Missing,
}

/// Resolved dynamic-pattern cache slot returned by a dynamic pattern lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DynamicPatternSlot {
    /// Cache key pairing scalar function and pattern `TextId`.
    pub key: DynamicPatternKey,
    /// Whether the key lives in the base or per-file dynamic cache.
    pub scope: DynamicPatternScope,
    /// Whether the compiled matcher is already present in `answers`.
    pub state: DynamicPatternState,
}

/// Whether per-worker answer caching is enabled for a scalar test evaluation.
pub(crate) enum AnswerCache<'a> {
    /// Evaluate directly without consulting or updating a worker answer bank.
    Disabled,
    /// Reuse and populate cached verdicts in the active worker's answer bank.
    Enabled(&'a mut AnswerBank),
}

/// Outcome of resolving a dynamic-pattern cache slot for a right-hand cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternSlotLookup {
    /// The cell does not carry a cacheable dictionary symbol.
    Uncacheable,
    /// A cache slot in the base or local dynamic-pattern map was resolved.
    Resolved(DynamicPatternSlot),
}

/// Outcome of evaluating a cell against a cached dynamic pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CachedPatternEvaluation {
    /// No compiled pattern was found at the requested cache slot.
    Miss,
    /// Evaluation succeeded against the cached compiled pattern.
    Evaluated(ScalarCell),
}

/// Ordering result when comparing two scalar cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellOrder {
    /// At least one operand was absent or lacked a comparable spelling.
    Incomparable,
    /// Both operands were comparable and ordered as reported.
    Ordered(Ordering),
}

/// Whether a queried word was found in a [`super::types::SymbolSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MembershipHit {
    /// Word belongs to the set.
    Present,
    /// Word is absent from the set.
    Absent,
}

/// Test whether `word` is present in a sparse `SymbolSet` bitmask.
impl From<(&SymbolSet, CellWord)> for MembershipHit {
    #[inline]
    fn from((set, word): (&SymbolSet, CellWord)) -> Self {
        let raw = u64::from(word);
        let block = BlockIndex(raw / 64);
        let bit = 1_u64 << (raw % 64);
        let found = match set.blocks.as_ref() {
            [] => false,
            [only] => only.block == block && (only.bits.0 & bit) != 0,
            blocks => blocks
                .binary_search_by_key(&block, |entry| entry.block)
                .is_ok_and(|idx| {
                    blocks
                        .get(idx)
                        .is_some_and(|entry| (entry.bits.0 & bit) != 0)
                }),
        };
        if found {
            MembershipHit::Present
        } else {
            MembershipHit::Absent
        }
    }
}
/// Only the true flag admits a row.
impl From<ScalarCell> for PredicateOutcome {
    fn from(value: ScalarCell) -> Self {
        if value.0 == CellKind::Flag && u64::from(value.1) == 1 {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        }
    }
}

/// Only an addressable symbol has a dictionary spelling.
impl From<ScalarCell> for Option<TextId> {
    fn from(value: ScalarCell) -> Self {
        let Ok(id) = u32::try_from(u64::from(value.1)) else {
            return None;
        };
        (value.0 == CellKind::Symbol).then_some(id.into())
    }
}

/// Copy a resolved expression or selection for a worker with its own answer slots.
pub(crate) struct WorkerFork<'a, T>(pub &'a T);

/// Outcome of inspecting file-constant conjuncts before reading a row.
#[derive(Debug)]
pub enum FileDecision<'a> {
    /// No file-constant term ruled out the file.
    Proceed,
    /// The first rejecting term, in authored order.
    Rejected(&'a Scalar),
}

/// Bitmap address of a symbol relative to its dictionary layer.
#[derive(Clone, Copy)]
pub(crate) struct SymbolAddress {
    /// Index into the sparse table of pages.
    pub page: usize,
    /// Index of the 64-bit lane in a 512-symbol page.
    pub word: usize,
    /// One symbol's mask within the lane.
    pub bit: u64,
}

impl From<u32> for SymbolAddress {
    fn from(offset: u32) -> Self {
        let index = usize::try_from(offset).unwrap_or(usize::MAX);
        Self {
            page: index / 512,
            word: (index % 512) / 64,
            bit: 1_u64 << (index % 64),
        }
    }
}

/// A cache lookup only reads the page. Its caller decides how to evaluate a miss.
pub(crate) enum CachedVerdict {
    /// The symbol has not been evaluated in this layer.
    Missing,
    /// The stored outcome, including any per-symbol exception.
    Known(PredicateOutcome),
}

impl From<(&PageSlab, SymbolAddress)> for CachedVerdict {
    fn from((slab, SymbolAddress { page, word, bit }): (&PageSlab, SymbolAddress)) -> Self {
        let Some(slot) = slab.slots.get(page).and_then(|slot| slot.0.checked_sub(1)) else {
            return Self::Missing;
        };
        let Some(entry) = slab.tested.get(usize::try_from(slot).unwrap_or(usize::MAX)) else {
            return Self::Missing;
        };
        if entry.seen.0.get(word).is_none_or(|bits| bits.0 & bit == 0) {
            return Self::Missing;
        }
        let opposite = entry.exceptions.is_some_and(|index| {
            let exc_idx = usize::try_from(index.get()).unwrap_or(1).saturating_sub(1);
            slab.exceptions
                .get(exc_idx)
                .and_then(|bits| bits.0.get(word))
                .is_some_and(|bits| bits.0 & bit != 0)
        });
        Self::Known(match (entry.default, opposite) {
            (PredicateOutcome::Holds, true) => PredicateOutcome::Fails,
            (PredicateOutcome::Fails, true) => PredicateOutcome::Holds,
            (outcome, false) => outcome,
        })
    }
}
