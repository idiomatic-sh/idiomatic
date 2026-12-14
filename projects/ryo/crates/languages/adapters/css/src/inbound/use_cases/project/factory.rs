//! Bind the caller’s classifier and instruments to the project reader.

/// Keep the project implementation private to this use case.
pub(crate) fn new<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = (),
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: ryo_language::Instruments,
{
    super::use_case::ProjectUseCaseImpl::new(instruments, files)
}
