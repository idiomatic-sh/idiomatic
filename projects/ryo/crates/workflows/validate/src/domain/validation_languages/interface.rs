//! Vocabulary and schemas available when checking one query.

use instrumentation::Instruments;
use ryo_relations::KindVocabularies;
use ryo_ryoql::NamedRelationSchema;

/// Resolve query inputs against the selected languages.
pub trait ValidationLanguages: Send + Sync {
    /// The validator and its resolver use the same kind of instrument.
    type Instruments: Instruments;

    /// Collect the vocabularies for checking language-specific kinds.
    fn kind_vocabularies(&self) -> KindVocabularies;

    /// Keep the first schema per name, preferring explicit declarations to linked ones.
    fn declarations(&self, explicit: Vec<NamedRelationSchema>) -> Vec<NamedRelationSchema>;
}
