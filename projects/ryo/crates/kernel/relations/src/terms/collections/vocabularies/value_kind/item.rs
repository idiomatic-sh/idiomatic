//! The value kind vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The value kind codec and its caller's projection policy.
pub(super) struct ValueKind<P>(pub(super) P);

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
