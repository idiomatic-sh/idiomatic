//! Caller-selected inputs for the project and file worker tests.
use instrumentation::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::{decoded, files, keys, project_context, shapes};
use ryo_language::project::interface::WorkerRoles;

/// Construct one decoder on the worker recorder.
pub(crate) fn decoded(
    kit: impl Instruments,
) -> impl DecodedServicePort + WorkerRoles + Clone + Send + Sync + 'static {
    decoded::factory::new(kit)
}
/// Select the parser's manifest classifier.
pub(crate) fn files(
    kit: impl Instruments,
) -> impl FilesServicePort + WorkerRoles + Send + Sync + 'static {
    files::factory::new(kit)
}
/// Select the project inventory policy.
pub(crate) fn context(
    kit: impl Instruments,
) -> impl ProjectContextServicePort + Send + Sync + 'static {
    project_context::factory::new(kit)
}
/// Couple the key and shape policies used by the parser.
pub(crate) fn shapes(kit: impl Instruments) -> impl ShapesServicePort + Send + Sync + 'static {
    shapes::factory::new(kit.clone(), keys::factory::new(kit))
}
