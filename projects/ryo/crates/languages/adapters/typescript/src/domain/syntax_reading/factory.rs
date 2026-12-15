//! Construct the worker's syntax reading service.

use super::interface::SyntaxReadingServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    lookup: impl ryo_language::TreeLookup,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
) -> impl SyntaxReadingServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::SyntaxReadingService::new(instruments, dictionaries, lookup, views)
}
