//! Bind the project observation policy to the caller’s instruments.

use super::interface::ProjectContextServicePort;
use super::service::ProjectContextService;
use instrumentation::Instruments;

/// Read the original sorted observation batch without allocating a second copy.
pub(crate) fn new<I>(instruments: I) -> impl ProjectContextServicePort + Send + Sync + 'static
where
    I: Instruments,
{
    ProjectContextService::new(instruments)
}
