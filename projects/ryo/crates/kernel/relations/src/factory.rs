//! Compose the query's schema and vocabulary readers with one recorder.

use crate::catalog::interface::CatalogServicePort;
use crate::terms::collections::vocabularies;
use instrumentation::Instruments;

/// Resolve declared sources and bind their column descriptions and closed vocabulary.
#[must_use = "use the worker's catalog to resolve a source or select its readers"]
pub fn new(instruments: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let description = crate::description::factory::new(instruments.clone());
    let terms = crate::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments.clone()),
    );
    let cells = crate::cells::factory::new(instruments.clone());
    let writer = crate::row_writer::factory::new(instruments.clone());
    let form = crate::form::factory::new(cells.clone(), writer.clone(), instruments.clone());
    crate::catalog::factory::new(description, terms, cells, writer, form, instruments)
}
