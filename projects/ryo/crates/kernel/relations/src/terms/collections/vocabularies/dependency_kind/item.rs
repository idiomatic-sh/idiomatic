//! The dependency kind vocabulary.
use super::super::interface::{Term, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

/// How a package depends on another.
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
pub enum DependencyKind {
    /// Needed to build and to run.
    Normal,
    /// Needed to test.
    Dev,
    /// Needed to build only.
    Build,
    /// Expected of whoever uses the package.
    Peer,
}

vocabulary_ordinals! {
    DependencyKind, Dependency;
    Normal = 0,
    Dev = 1,
    Build = 2,
    Peer = 3,
}
