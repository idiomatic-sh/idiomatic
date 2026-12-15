//! The dependency origin vocabulary.
use super::super::interface::VocabulariesItem;
use crate::terms::interface::Term;
use crate::terms::types::WordBlock;
use instrumentation::Instruments;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::ChildOrdinal;
use strum::IntoEnumIterator as _;

/// The dependency origin codec and its worker recorder.
#[derive(Clone)]
pub(super) struct DependencyOrigin<I>(pub(super) I);

dependency_origin_words!(vocabulary_conversions);
vocabulary_ordinals!(DependencyOrigin, Origin);
