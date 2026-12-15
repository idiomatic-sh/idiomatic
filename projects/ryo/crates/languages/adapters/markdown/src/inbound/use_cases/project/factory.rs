//! Bind the caller’s classifier, project context and instruments to the project reader.
use super::use_case::ProjectUseCaseImpl;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    FilesServicePort, Instruments, NoPerFileProject, ProjectContextServicePort, ProjectDependencies,
};

/// Keep the project implementation private to this use case.
pub(crate) fn new<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
) -> impl ProjectUseCase<Derived = (), PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync,
    C: ProjectContextServicePort + Send + Sync,
{
    ProjectUseCaseImpl::new(instruments, dependencies.files, dependencies.context)
}
