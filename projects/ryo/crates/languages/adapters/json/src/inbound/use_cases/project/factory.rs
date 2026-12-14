//! Bind the caller’s classifier, project context and instruments to the project reader.

/// Keep the project implementation private to this use case.
pub(crate) fn new<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = (),
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: ryo_language::Instruments,
    F: ryo_language::FilesServicePort + Send + Sync,
    C: ryo_language::ProjectContextServicePort + Send + Sync,
{
    super::use_case::ProjectUseCaseImpl::new(instruments, dependencies.files, dependencies.context)
}
