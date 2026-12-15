//! Construct the worker's patterns service.
use super::interface::PatternsServicePort;
use super::service::PatternsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl PatternsServicePort<Instruments = I>
where
    I: Instruments,
{
    PatternsService::new(instruments, views, syntax)
}
