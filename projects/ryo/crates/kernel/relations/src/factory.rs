//! Compose the query's schema and vocabulary readers with one recorder.

use crate::catalog::interface::CatalogServicePort;
use crate::cells::interface::CellsServicePort;
use crate::form::interface::{FormServicePort, FormSessionsServicePort};
use crate::row_writer::interface::RowWriterServicePort;
use crate::terms::collections::vocabularies;
use instrumentation::Instruments;
use vocabularies::interface::{CollectWords, VocabulariesItem, VocabularyProjectionServicePort};

/// Bind relation operations to the caller's worker recorder.
#[must_use = "Select the catalog, encoder or row projection for this worker."]
pub const fn new<I>(instruments: I) -> Relations<I>
where
    I: Instruments,
{
    Relations { instruments }
}

/// Typed construction inputs for one worker, shared across its row projection sessions.
#[derive(Clone, Debug)]
pub struct Relations<I> {
    /// Recorder chosen by the caller.
    instruments: I,
}

impl<I: Instruments> Relations<I> {
    /// Resolve declared sources and bind their column descriptions and closed vocabulary.
    #[must_use = "use the worker's catalog to resolve a source or select its readers"]
    pub fn catalog(self) -> impl CatalogServicePort + Send + Sync {
        let instruments = self.instruments;
        let description = crate::description::factory::new(instruments.clone());
        let terms = crate::terms::factory::new(instruments.clone());
        crate::catalog::factory::new(description, terms, instruments)
    }

    /// Encode typed rows with the worker's recorder.
    #[must_use = "Use the encoder to produce stored row words."]
    pub fn cells(&self) -> impl CellsServicePort {
        crate::cells::factory::new(self.instruments.clone())
    }

    /// Deliver typed partial reports with the worker's recorder.
    #[must_use = "Use the writer to deliver partial reports."]
    pub fn row_writer(&self) -> impl RowWriterServicePort {
        crate::row_writer::factory::new(&self.instruments)
    }
}

impl<I: Instruments> FormSessionsServicePort for Relations<I> {
    fn form(&self) -> impl FormServicePort {
        crate::form::factory::new(self.cells(), self.row_writer(), &self.instruments)
    }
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
