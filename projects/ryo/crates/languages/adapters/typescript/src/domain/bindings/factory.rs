//! Construct the worker's bindings service.

use super::interface::BindingsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort<Instruments = I>,
) -> impl BindingsServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::BindingsService::new(instruments, syntax, names, scopes)
}
