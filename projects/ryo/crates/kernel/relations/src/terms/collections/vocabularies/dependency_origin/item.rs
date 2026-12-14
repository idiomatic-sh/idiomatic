//! The dependency origin vocabulary.
use super::super::interface::{Term, VocabulariesItem, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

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
