//! The mapping kind vocabulary.
use super::super::interface::{Term, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

/// How a mapping of a data document is written.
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
pub enum MappingKind {
    /// Opened by its own header.
    Standard,
    /// Never written, only implied by a longer header.
    Implicit,
    /// Opened by a dotted key.
    Dotted,
    /// Written inline as a value.
    Inline,
    /// One member of a list of mappings.
    SequenceMember,
}

vocabulary_ordinals! {
    MappingKind, Mapping;
    Standard = 0,
    Implicit = 1,
    Dotted = 2,
    Inline = 3,
    SequenceMember = 4,
}
