//! The dependency kind vocabulary.
use super::super::interface::{Term, VocabulariesItem, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

/// The dependency kind codec and its caller's projection policy.
pub(super) struct DependencyKind<P>(pub(super) P);

vocabulary_ordinals! {
    DependencyKind, Dependency;
    Normal = 0,
    Dev = 1,
    Build = 2,
    Peer = 3,
}
