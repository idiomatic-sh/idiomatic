//! Export the ordered spellings of one linked language.
use super::types::WalkVocabulary;
use ryo_relations::{KindVocabulary, LanguageName};

/// Turn a walk's indexed words into its published grammar.
pub trait VocabularyExport: Send + Sync {
    /// Preserve slot positions, repeated spellings and language identity.
    fn project(&self, language: &LanguageName, names: WalkVocabulary) -> KindVocabulary;
}
