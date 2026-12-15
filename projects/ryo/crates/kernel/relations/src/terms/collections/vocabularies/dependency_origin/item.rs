//! The dependency origin vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The dependency origin codec and its caller's projection policy.
pub(super) struct DependencyOrigin<P>(pub(super) P);

vocabulary_ordinals! {
    DependencyOrigin, Origin;
    Registry = 0,
    Path = 1,
    Git = 2,
    Url = 3,
    Workspace = 4,
}
