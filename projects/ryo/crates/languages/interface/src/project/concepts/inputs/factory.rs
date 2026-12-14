//! Bind the selected constructors without constructing an unused sibling.

use super::interface::{ProjectInputsServicePort, ShapeInputsServicePort};
use super::service::ProjectInputsService;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use instrumentation::Instruments;

/// Only the constructor chosen by the caller will consume the kit.
pub(crate) fn new<I, F, C, S>(
    kit: I,
    files: impl FnOnce(I) -> F,
    context: impl FnOnce(I) -> C,
    shapes: impl FnOnce(I) -> S,
) -> impl ProjectInputsServicePort + ShapeInputsServicePort
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    S: crate::author::concepts::shapes::interface::ShapesServicePort + Send + Sync + 'static,
{
    ProjectInputsService::new(kit, files, context, shapes)
}
