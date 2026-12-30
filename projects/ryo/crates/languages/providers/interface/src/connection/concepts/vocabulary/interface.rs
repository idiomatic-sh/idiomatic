//! Preserve slot order, including empty and repeated names.
use super::types::WalkVocabulary;
use ryo_relations::description::types::{KindVocabulary, LanguageName};

/// Preserve slot order, including empty and repeated names.
pub trait VocabularyServicePort: Send + Sync {
    /// Preserve slot order, including empty and repeated names.
    fn project(&self, language: &LanguageName, names: WalkVocabulary) -> KindVocabulary;
}
