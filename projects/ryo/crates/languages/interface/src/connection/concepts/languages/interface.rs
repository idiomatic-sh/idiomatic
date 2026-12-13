//! Linked grammar export.
use super::types::Languages;
use ryo_relations::KindVocabularies;

/// Collect the ordered vocabulary tables on a shared language worker.
pub trait LinkedVocabularies<I>: Send + Sync {
    /// Preserve each grammar's slots in registration order.
    fn collect(&self, languages: &Languages<I>) -> KindVocabularies;
}
