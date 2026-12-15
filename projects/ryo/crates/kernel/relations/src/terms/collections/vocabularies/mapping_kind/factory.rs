//! Bind the mapping kind vocabulary to the worker's recorder.
use super::super::interface::VocabulariesItem;
use super::item::MappingKind;
use crate::terms::types::MappingKind as Word;
use instrumentation::Instruments;

/// Bind the worker's recorder to this vocabulary.
pub(crate) fn new(instruments: impl Instruments) -> impl VocabulariesItem<Word = Word> {
    MappingKind(instruments)
}
