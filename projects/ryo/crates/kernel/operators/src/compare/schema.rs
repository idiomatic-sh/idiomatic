//! Data contracts for prepared scalar cells and borrowed spellings.
use super::types::{BlockIndex, DynamicPatternKey, SymbolSet};
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::{LiteralText, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::{CellKind, CellWord};
use std::borrow::{Borrow, Cow};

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
    Rejected(&'a crate::compare::types::Scalar),
}
