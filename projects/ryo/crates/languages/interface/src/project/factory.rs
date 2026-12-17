//! Bind the selected constructors without constructing an unused sibling.
use crate::project::concepts::inputs::interface::InputsServicePort;

use crate::author::concepts::decoded::interface::DecodedServicePort;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::concepts::shapes::interface::ShapesServicePort;
use instrumentation::Instruments;

/// Only the constructor chosen by the caller will consume the kit.
pub(crate) fn new<I, F, C, S, D, R>(
    kit: I,
    files: impl FnOnce(I) -> F,
    context: impl FnOnce(I) -> C,
    shapes: impl FnOnce(I) -> S,
    decoded: impl FnOnce(I) -> D,
    registration: impl FnOnce(I) -> R,
) -> impl InputsServicePort<Registration = R>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: DecodedServicePort + Clone + Send + Sync + 'static,
    S: ShapesServicePort + Send + Sync + 'static,
{
    crate::project::concepts::inputs::factory::new(
        kit,
        files,
        context,
        shapes,
        decoded,
        registration,
    )
}
