//! Bind the dependency origin vocabulary to the worker's recorder.
use super::super::interface::VocabulariesItem;
use super::item::DependencyOrigin;
use crate::terms::types::DependencyOrigin as Word;
use instrumentation::Instruments;

/// Bind the worker's recorder to this vocabulary.
pub(crate) fn new(instruments: impl Instruments) -> impl VocabulariesItem<Word = Word> {
    DependencyOrigin(instruments)
}
