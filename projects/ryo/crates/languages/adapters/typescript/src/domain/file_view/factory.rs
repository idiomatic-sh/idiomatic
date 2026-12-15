//! Construct the worker's file view service.

use super::interface::FileViewServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    diagnostics: impl ryo_language::DiagnosticRows + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::FileViewService::new(instruments, dictionaries, diagnostics)
}
