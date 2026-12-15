//! The parameter kind vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;

/// The parameter kind codec and its caller's projection policy.
pub(super) struct ParameterKind<P>(pub(super) P);

vocabulary_ordinals! {
    ParameterKind, Parameter;
    Receiver = 0,
    Positional = 1,
    PositionalOrKeyword = 2,
    KeywordOnly = 3,
    VariadicPositional = 4,
    VariadicKeyword = 5,
    Result = 6,
}
