//! The mapping kind vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The mapping kind codec and its caller's projection policy.
pub(super) struct MappingKind<P>(pub(super) P);

vocabulary_ordinals! {
    MappingKind, Mapping;
    Standard = 0,
    Implicit = 1,
    Dotted = 2,
    Inline = 3,
    SequenceMember = 4,
}
