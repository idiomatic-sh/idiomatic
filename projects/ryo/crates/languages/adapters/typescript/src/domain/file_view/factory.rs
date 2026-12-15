//! Construct the worker's file view service.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::{DiagnosticRows, Dictionaries, Instruments};

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    diagnostics: impl DiagnosticRows + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I>
where
    I: Instruments,
{
    FileViewService::new(instruments, dictionaries, diagnostics)
}
