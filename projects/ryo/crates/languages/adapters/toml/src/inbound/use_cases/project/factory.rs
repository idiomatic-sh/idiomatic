//! Bind the caller’s classifier, project context and instruments to the project reader.
use super::use_case::ProjectUseCaseImpl;
use ryo_language::Instruments;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;

/// Keep the project implementation private to this use case.
pub(crate) fn new<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
) -> impl ProviderServicePort<Derived = (), PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync,
    C: ProjectContextServicePort + Send + Sync,
{
    ProjectUseCaseImpl::new(instruments, dependencies.files, dependencies.context)
}
