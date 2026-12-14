//! Bind the selected constructors without constructing an unused sibling.

use super::interface::ProjectInputsServicePort;
use super::service::ProjectInputsService;
use crate::{FilesServicePort, ProjectContextServicePort};
use instrumentation::Instruments;

/// Only the constructor chosen by the caller will consume the kit.
pub(crate) fn new<I, F, C>(
    kit: I,
    files: impl FnOnce(I) -> F,
    context: impl FnOnce(I) -> C,
) -> impl ProjectInputsServicePort
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    ProjectInputsService::new(kit, files, context)
}
