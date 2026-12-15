//! Construct the worker's resolutions service.
use super::interface::ResolutionsServicePort;
use super::service::ResolutionsService;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
    bindings: impl BindingsServicePort<Instruments = I>,
) -> impl ResolutionsServicePort<Instruments = I>
where
    I: Instruments,
{
    ResolutionsService::new(instruments, views, syntax, names, bindings)
}
