//! Bind the terms reader to the caller's recorder.
use super::collections::vocabularies::interface::VocabulariesItem;
use super::interface::TermsServicePort;
use super::service::TermsService;
use super::types::{
    DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, ParameterKind, ValueKind,
};
use instrumentation::Instruments;

/// Construct the measured terms reader.
pub(crate) fn new(
    instruments: impl Instruments,
    declarations: impl VocabulariesItem<Word = DeclarationKind>,
    parameters: impl VocabulariesItem<Word = ParameterKind>,
    values: impl VocabulariesItem<Word = ValueKind>,
    mappings: impl VocabulariesItem<Word = MappingKind>,
    dependencies: impl VocabulariesItem<Word = DependencyKind>,
    origins: impl VocabulariesItem<Word = DependencyOrigin>,
) -> impl TermsServicePort + Clone + Send + Sync {
    TermsService::new(
        instruments,
        declarations,
        parameters,
        values,
        mappings,
        dependencies,
        origins,
    )
}
