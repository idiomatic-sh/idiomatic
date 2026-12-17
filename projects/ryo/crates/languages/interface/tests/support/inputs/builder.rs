//! Edge composition for worker fixtures.
use instrumentation::Instruments;
use ryo_language::author::concepts::{decoded, files, keys, project_context, shapes};
use ryo_language::project::concepts::inputs::interface::InputsServicePort;
use ryo_language::walk::concepts::walk_dependencies;
use ryo_language::walk::concepts::walk_dependencies::interface::WalkDependenciesServicePort;
use ryo_language::walk::concepts::walk_dependencies::types::WalkSelection;
/// Supply a single input policy without registration.
pub(crate) fn new<I: Instruments>(kit: I) -> impl InputsServicePort<Registration = ()> {
    ryo_language::factory::new(
        kit,
        files::factory::new,
        project_context::factory::new,
        |kit| shapes::factory::new(kit.clone(), keys::factory::new(kit)),
        decoded::factory::new,
        |_| (),
    )
}
/// Bind the selected worker policies on demand.
pub(crate) fn register<I: Instruments, P, W>(
    selection: WalkSelection<I, P, W>,
) -> impl InputsServicePort<Registration = impl WalkDependenciesServicePort<I, Project = P, Worker = W>>
{
    let WalkSelection {
        instruments,
        project,
        worker,
    } = selection;
    ryo_language::factory::new(
        instruments,
        files::factory::new,
        project_context::factory::new,
        |kit| shapes::factory::new(kit.clone(), keys::factory::new(kit)),
        decoded::factory::new,
        move |kit| walk_dependencies::factory::new(kit, project, worker),
    )
}
