//! The declaration kind vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use instrumentation::Instruments;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;
use strum::IntoEnumIterator as _;

/// The declaration kind codec and its worker recorder.
#[derive(Clone)]
pub(super) struct DeclarationKind<I>(pub(super) I);

declaration_kind_words!(vocabulary_conversions);
vocabulary_ordinals!(DeclarationKind, Declaration);
