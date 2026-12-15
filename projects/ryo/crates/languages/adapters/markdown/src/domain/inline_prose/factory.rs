//! Construct the component behind its contract.

use super::interface::InlineProseServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl InlineProseServicePort<I>
where
    I: ryo_language::Instruments,
{
    super::service::InlineProseService::new(instruments, view)
}
