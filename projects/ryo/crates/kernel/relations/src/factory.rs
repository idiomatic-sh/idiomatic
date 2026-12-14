//! Bind vocabulary projections to the query worker’s instruments.

use crate::terms::collections::vocabularies;
use crate::terms::interface::Terms;
use crate::terms::service::VocabularyReader;
use instrumentation::Instruments;
use vocabularies::interface::{CollectWords, VocabulariesItem, VocabularyProjectionServicePort};

/// Read terms using the worker's recorder for ordered vocabulary projections.
pub const fn new(instruments: impl Instruments) -> impl Terms {
    VocabularyReader::new(instruments)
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
