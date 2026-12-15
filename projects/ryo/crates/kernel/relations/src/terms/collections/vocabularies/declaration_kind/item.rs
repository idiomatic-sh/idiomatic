//! The declaration kind vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The declaration kind codec and its caller's projection policy.
pub(super) struct DeclarationKind<P>(pub(super) P);

vocabulary_ordinals! {
    DeclarationKind, Declaration;
    Function = 0,
    Method = 1,
    Class = 2,
    Struct = 3,
    Enum = 4,
    EnumMember = 5,
    Trait = 6,
    Interface = 7,
    Type = 8,
    TypeAlias = 9,
    TypeParameter = 10,
    Namespace = 11,
    Package = 12,
    Import = 13,
    Variable = 14,
    Constant = 15,
    Parameter = 16,
    Property = 17,
    Macro = 18,
    Section = 19,
    Label = 20,
    Implementation = 21,
}
