//! Static vocabulary and language identity types.

use crate::author::types::FixedNames;
use crate::{GrammarClosure, KindBits};
use ryo_table::table::types::{Count, NameText};

/// Half-open contiguous range `[start, end)` of vocabulary kind codes (for example, all lexical
/// token and extra kinds following the leading AST node kinds in `kinds!`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KindRange {
    /// Inclusive starting kind code.
    pub start: KindBits,
    /// Exclusive ending kind code.
    pub end: KindBits,
}

/// Names of every grammar kind a language's file trees use, indexed by `KindBits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalkKinds(pub Vec<NameText<'static>>);

impl WalkKinds {
    /// Create an empty kind-name list.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// Names of every grammar field a language's file trees use, indexed by `FieldCode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldNames(pub Vec<NameText<'static>>);

impl FieldNames {
    /// Create an empty field-name list.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// Static names declared once for a language: kinds, fields, and fixed words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalkVocabulary {
    /// Static production bounds indexed by grammar kind.
    pub grammar: Vec<GrammarClosure>,
    /// Grammar productions that span an entire file.
    pub roots: Vec<NameText<'static>>,
    /// Width of the leading grammar node range. Text-bearing property leaves are classified separately.
    pub node_kinds: Count,
    /// Grammar kinds indexed by `KindBits`.
    pub kinds: WalkKinds,
    /// Grammar fields indexed by `FieldCode` (slot 0 is no field).
    pub fields: FieldNames,
    /// Fixed words indexed by `FixedWord`.
    pub fixed: FixedNames,
}

/// Directory name skipped at any depth when scanning a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkippedDirectory(pub(super) &'static str);

impl From<&'static str> for SkippedDirectory {
    #[inline]
    fn from(name: &'static str) -> Self {
        Self(name)
    }
}

impl From<SkippedDirectory> for &'static str {
    #[inline]
    fn from(directory: SkippedDirectory) -> Self {
        directory.0
    }
}

/// Canonical identity of a parser's configuration for cache reuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ParseConfigurationIdentity<'a>(pub(super) &'a str);

impl<'a> From<&'a str> for ParseConfigurationIdentity<'a> {
    #[inline]
    fn from(identity: &'a str) -> Self {
        Self(identity)
    }
}

impl<'a> From<ParseConfigurationIdentity<'a>> for &'a str {
    #[inline]
    fn from(identity: ParseConfigurationIdentity<'a>) -> Self {
        identity.0
    }
}

/// Character separating segments in a qualified spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SegmentSeparator(pub(super) char);

impl From<char> for SegmentSeparator {
    #[inline]
    fn from(separator: char) -> Self {
        Self(separator)
    }
}

impl From<SegmentSeparator> for char {
    #[inline]
    fn from(separator: SegmentSeparator) -> Self {
        separator.0
    }
}
