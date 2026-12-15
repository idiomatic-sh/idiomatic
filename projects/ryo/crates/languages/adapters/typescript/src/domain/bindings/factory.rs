//! Construct the worker's bindings service.
use super::interface::BindingsServicePort;
use super::service::BindingsService;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
    scopes: impl ScopesServicePort<Instruments = I>,
) -> impl BindingsServicePort<Instruments = I>
where
    I: Instruments,
{
    BindingsService::new(instruments, syntax, names, scopes)
}
