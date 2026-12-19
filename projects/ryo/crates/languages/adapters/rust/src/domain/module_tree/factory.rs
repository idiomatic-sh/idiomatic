//! Construct the component behind its contract.
use super::interface::ModuleTreeServicePort;
use super::service::ModuleTreeService;
use crate::domain::paths::interface::PathsServicePort;
use ryo_language::Instruments;

/// Bind the caller's policies and recorder to the project worker.
#[must_use = "creates the project worker"]
pub(crate) fn new(
    paths: impl PathsServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl ModuleTreeServicePort + Send + Sync {
    ModuleTreeService::new(paths, instruments)
}
