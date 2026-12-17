//! Construct the worker's `function_terminal` reader.
use super::item::FunctionTerminalItem;
use crate::domain::model_view::types::PythonFile;
use crate::domain::terminal_facts::interface::TerminalFactsServicePort;
use ryo_language::FunctionTerminal;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    facts: impl TerminalFactsServicePort + Send + Sync + 'static,
    instruments: I,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = FunctionTerminal,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FunctionTerminalItem::new(facts, instruments)
}
