//! Construct the worker's syntax reading service.
use super::interface::SyntaxReadingServicePort;
use super::service::SyntaxReadingService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    decoder: impl Decoded + Clone + Send + Sync + 'static,
    dictionaries: impl Dictionaries<Instruments = I>,
    lookup: impl TreeLookup,
    views: impl FileViewServicePort<Instruments = I>,
) -> impl SyntaxReadingServicePort<Instruments = I>
where
    I: Instruments,
{
    SyntaxReadingService::new(instruments, decoder, dictionaries, lookup, views)
}
