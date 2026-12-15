//! The dependency kind vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The dependency kind codec and its caller's projection policy.
pub(super) struct DependencyKind<P>(pub(super) P);

vocabulary_ordinals! {
    DependencyKind, Dependency;
    Normal = 0,
    Dev = 1,
    Build = 2,
    Peer = 3,
}
