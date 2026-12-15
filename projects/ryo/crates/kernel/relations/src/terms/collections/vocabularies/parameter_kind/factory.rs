//! Bind the parameter kind vocabulary to the worker's recorder.
use super::super::interface::VocabulariesItem;
use super::item::ParameterKind;
use crate::terms::types::ParameterKind as Word;
use instrumentation::Instruments;

/// Bind the worker's recorder to this vocabulary.
pub(crate) fn new(instruments: impl Instruments) -> impl VocabulariesItem<Word = Word> {
    ParameterKind(instruments)
}
