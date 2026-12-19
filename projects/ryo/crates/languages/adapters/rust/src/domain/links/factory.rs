//! Construct the component behind its contract.
use super::interface::LinksServicePort;
use super::service::LinksService;
use crate::domain::dependencies::interface::BatchServicePort;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::module_tree::interface::ModuleTreeServicePort;
use crate::domain::package_index::interface::PackageIndexServicePort;
use crate::domain::paths::interface::PathsServicePort;
use ryo_language::Instruments;

/// Bind the caller's policies and recorder to the project worker.
#[must_use = "creates the project worker"]
pub(crate) fn new(
    paths: impl PathsServicePort + Send + Sync,
    dependencies: impl BatchServicePort + Send + Sync,
    index: impl PackageIndexServicePort + Send + Sync,
    modules: impl ModuleTreeServicePort + Send + Sync,
    notes: impl FactNotesServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl LinksServicePort + Send + Sync {
    LinksService::new(paths, dependencies, index, modules, notes, instruments)
}
