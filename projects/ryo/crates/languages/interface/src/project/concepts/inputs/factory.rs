//! Bind the selected constructors without constructing an unused sibling.
use super::interface::ProjectInputsServicePort;
use super::service::ProjectInputsService;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::concepts::shapes::interface::ShapesServicePort;
use instrumentation::Instruments;

/// Only the constructor chosen by the caller will consume the kit.
pub(crate) fn new<I, F, C, S, R>(
    kit: I,
    files: impl FnOnce(I) -> F,
    context: impl FnOnce(I) -> C,
    shapes: impl FnOnce(I) -> S,
    registration: impl FnOnce(I) -> R,
) -> impl ProjectInputsServicePort<Registration = R>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    S: ShapesServicePort + Send + Sync + 'static,
{
    ProjectInputsService::new(kit, files, context, shapes, registration)
}
