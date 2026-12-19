//! Crate-private types for syntax kind checking.

use crate::lower::errors::UnknownKind;
use ryo_operators::compare::types::Function;
use ryo_relations::description::types::KindWord;

/// How a query compares a syntax node's `kind` column against a literal word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindTest {
    /// Exact equality, inequality, or membership.
    Exact,
    /// Pattern or affix comparison bound through [`ryo_operators::compare::interface::CompareServicePort`].
    Pattern(Function),
}

/// One asked kind word paired with its comparison mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedKind {
    /// How the word is matched against vocabulary entries.
    pub test: KindTest,
    /// The written word or pattern.
    pub word: KindWord,
}

/// Outcome of checking one rule's asked kind words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KindVerdict {
    /// Every asked word matched at least one linked language kind.
    Known,
    /// First asked word that matched no kind in any linked language.
    Unknown(UnknownKind),
}
