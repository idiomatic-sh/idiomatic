//! Construct the worker's syntax reading service.
use super::interface::SyntaxReadingServicePort;
use super::service::SyntaxReadingService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::{Dictionaries, Instruments, TreeLookup};

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    lookup: impl TreeLookup,
    views: impl FileViewServicePort<Instruments = I>,
) -> impl SyntaxReadingServicePort<Instruments = I>
where
    I: Instruments,
{
    SyntaxReadingService::new(instruments, dictionaries, lookup, views)
}
