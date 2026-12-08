//! The value kind vocabulary.
use super::super::interface::{Term, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

/// What a value of a data document is.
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
pub enum ValueKind {
    /// Text.
    String,
    /// A whole number.
    Integer,
    /// A number with a fraction.
    Float,
    /// True or false.
    Boolean,
    /// A date, a time, or both.
    Datetime,
    /// An ordered list of values.
    Sequence,
    /// A mapping written inline as a value.
    InlineMapping,
    /// A mapping the key opens.
    Mapping,
    /// A list of mappings the key opens.
    SequenceOfMappings,
    /// An explicit null value in a format that represents it.
    Null,
}

vocabulary_ordinals! {
    ValueKind, Value;
    String = 0,
    Integer = 1,
    Float = 2,
    Boolean = 3,
    Datetime = 4,
    Sequence = 5,
    InlineMapping = 6,
    Mapping = 7,
    SequenceOfMappings = 8,
    Null = 9,
}
