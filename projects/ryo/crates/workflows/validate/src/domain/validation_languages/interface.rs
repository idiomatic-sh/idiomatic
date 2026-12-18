//! Vocabulary and schemas available when checking one query.

use instrumentation::Instruments;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::types::NamedRelationSchema;

/// Resolve query inputs against the selected languages.
pub(crate) trait ValidationLanguagesServicePort: Send + Sync {
    /// The validator and resolver share a kit type. The root supplies the same recorder
    /// to both, which a type bound alone cannot guarantee.
    type Instruments: Instruments;

    /// Collect the vocabularies for checking language-specific kinds.
    /// The validator measures this call as `validate.validate.kinds`.
    fn kind_vocabularies(&self) -> KindVocabularies;

    /// Keep the first schema per name, preferring explicit declarations to linked ones.
    /// Production resolvers measure this work once as `validate.declarations` on the bound kit.
    fn declarations(&self, explicit: Vec<NamedRelationSchema>) -> Vec<NamedRelationSchema>;
}
