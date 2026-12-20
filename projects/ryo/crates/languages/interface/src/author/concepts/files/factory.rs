//! Bind manifest classification to the project worker.

use super::interface::FilesServicePort;
use super::service::FilesService;
use crate::project::interface::WorkerRoles;
use instrumentation::Instruments;

/// Classify paths with the worker's instruments.
pub fn new<I>(instruments: I) -> impl FilesServicePort + WorkerRoles + Send + Sync + 'static
where
    I: Instruments,
{
    FilesService::new(instruments)
}
