//! Bind the value kind vocabulary to the worker's recorder.
use super::super::interface::VocabulariesItem;
use super::item::ValueKind;
use crate::terms::types::ValueKind as Word;
use instrumentation::Instruments;

/// Bind the worker's recorder to this vocabulary.
pub(crate) fn new(instruments: impl Instruments) -> impl VocabulariesItem<Word = Word> {
    ValueKind(instruments)
}
