//! Bind manifest classification to the project worker.

use super::interface::Files;
use super::service::FilesService;
use instrumentation::Instruments;

/// Classify paths with the worker's instruments.
pub fn new<I>(instruments: I) -> impl Files + Send + Sync + 'static
where
    I: Instruments,
{
    FilesService::new(instruments)
}
