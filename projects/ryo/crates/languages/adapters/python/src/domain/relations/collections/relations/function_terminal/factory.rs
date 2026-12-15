//! Construct the worker's `function_terminal` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    facts: impl crate::domain::terminal_facts::interface::TerminalFacts + Send + Sync + 'static,
    instruments: I,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::FunctionTerminal,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::FunctionTerminalItem::new(facts, instruments)
}
