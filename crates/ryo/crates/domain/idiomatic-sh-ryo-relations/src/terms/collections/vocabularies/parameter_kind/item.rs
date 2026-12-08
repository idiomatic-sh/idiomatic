//! The parameter kind vocabulary.
use super::super::interface::{Term, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

/// How a parameter takes its argument.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    strum::IntoStaticStr,
    strum::EnumCount,
    strum::EnumIter,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u8)]
pub enum ParameterKind {
    /// The value a method is called on.
    Receiver,
    /// Passed by position only.
    Positional,
    /// Passed by position or by name.
    PositionalOrKeyword,
    /// Passed by name only.
    KeywordOnly,
    /// Collects the remaining positional arguments.
    VariadicPositional,
    /// Collects the remaining named arguments.
    VariadicKeyword,
    /// A named result the callable returns.
    Result,
}

vocabulary_ordinals! {
    ParameterKind, Parameter;
    Receiver = 0,
    Positional = 1,
    PositionalOrKeyword = 2,
    KeywordOnly = 3,
    VariadicPositional = 4,
    VariadicKeyword = 5,
    Result = 6,
}
