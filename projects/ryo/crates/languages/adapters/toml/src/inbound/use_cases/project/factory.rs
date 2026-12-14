//! Bind the caller’s classifier and instruments to the project reader.

/// Keep the project implementation private to this use case.
pub(crate) fn new<I: ryo_language::Instruments>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync,
) -> impl ryo_language::project::interface::ProjectUseCase {
    super::use_case::ProjectUseCaseImpl::new(instruments, files)
}
