//! Construct the component behind its contract.
use super::interface::InlineProseServicePort;
use super::service::InlineProseService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Instruments;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl InlineProseServicePort<I>
where
    I: Instruments,
{
    InlineProseService::new(instruments, view)
}
