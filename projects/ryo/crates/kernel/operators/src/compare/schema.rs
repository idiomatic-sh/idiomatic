//! Data contracts for prepared scalar cells and borrowed spellings.
use crate::compare::types::PredicateOutcome;
use ryo_table::table::types::{CellKind, CellWord};
use std::borrow::Cow;

/// A typed word read from a row or produced by a scalar call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScalarCell(pub CellKind, pub CellWord);

/// The spelling of a rendered cell; dictionary and path bytes are borrowed whenever possible.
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

impl std::borrow::Borrow<[u8]> for PatternBytes {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

/// Owned multi-pattern glob list keyed in [`PatternCache`] with zero-copy slice lookup.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlobPatternList(pub Box<[crate::compare::types::LiteralText]>);

impl std::borrow::Borrow<[crate::compare::types::LiteralText]> for GlobPatternList {
    fn borrow(&self) -> &[crate::compare::types::LiteralText] {
        &self.0
    }
}

/// Per-prepare deduplication cache for compiled byte regexes and glob sets.
#[derive(Debug, Default)]
pub(crate) struct PatternCache {
    /// Compiled `Function::Matches` regular expressions (and cached parse refusals) by raw bytes.
    pub matches: rustc_hash::FxHashMap<
        PatternBytes,
        Result<regex::bytes::Regex, crate::operator_catalog::errors::OperatorFault>,
    >,
    /// Compiled single-pattern `Function::GlobAny` programs by raw pattern bytes.
    pub single_globs: rustc_hash::FxHashMap<
        PatternBytes,
        crate::compare::concepts::glob_pattern::types::TextGlobProgram,
    >,
    /// Compiled multi-pattern `bind_globs` programs by authored pattern slice.
    pub multi_globs: rustc_hash::FxHashMap<
        GlobPatternList,
        crate::compare::concepts::glob_pattern::types::TextGlobProgram,
    >,
    /// Compiled raw byte regular expressions for `Replace` and `SourceMatches` by pattern bytes.
    pub raw_regexes: rustc_hash::FxHashMap<
        PatternBytes,
        Result<regex::bytes::Regex, crate::operator_catalog::errors::OperatorFault>,
    >,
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
    pub key: super::types::DynamicPatternKey,
    /// Whether the key lives in the base or per-file dynamic cache.
    pub scope: DynamicPatternScope,
    /// Whether the compiled matcher is already present in `answers`.
    pub state: DynamicPatternState,
}

/// Only a symbol with a representable dictionary index identifies a spelling.
/// Preserve the original operand on a refused conversion.
impl TryFrom<ScalarCell> for ryo_symbols::lookup::types::TextId {
    type Error = ScalarCell;
    fn try_from(value: ScalarCell) -> Result<Self, Self::Error> {
        if value.0 != CellKind::Symbol {
            return Err(value);
        }
        u32::try_from(u64::from(value.1))
            .map(Self::from)
            .map_err(|_overflow| value)
    }
}
