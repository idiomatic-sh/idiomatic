//! Compose the query's schema and vocabulary readers with one recorder.

use crate::catalog::interface::CatalogServicePort;
use crate::terms::collections::vocabularies;
use instrumentation::Instruments;
use vocabularies::interface::{CollectWords, VocabulariesItem, VocabularyProjectionServicePort};

/// Resolve declared sources and bind their column descriptions and closed vocabulary.
#[must_use = "use the worker's catalog to resolve a source or select its readers"]
pub fn new(instruments: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let description = crate::description::factory::new(instruments.clone());
    let terms = crate::terms::factory::new(instruments.clone());
    crate::catalog::factory::new(description, terms, instruments)
}

/// The stateless catalog and the measured reader select the same wire codec.
macro_rules! bind_vocabulary {
    ($kind:ident, $member:ident) => {
        impl<R> CollectWords<crate::terms::types::$kind> for R
        where
            for<'a> &'a R: VocabularyProjectionServicePort,
        {
            fn vocabulary(&self) -> impl VocabulariesItem {
                vocabularies::$member::factory::new(self)
            }
        }
    };
}

bind_vocabulary!(DeclarationKind, declaration_kind);
bind_vocabulary!(DependencyKind, dependency_kind);
bind_vocabulary!(DependencyOrigin, dependency_origin);
bind_vocabulary!(MappingKind, mapping_kind);
bind_vocabulary!(ParameterKind, parameter_kind);
bind_vocabulary!(ValueKind, value_kind);
