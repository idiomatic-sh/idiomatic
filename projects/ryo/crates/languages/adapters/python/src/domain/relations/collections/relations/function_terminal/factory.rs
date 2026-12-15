//! Construct the worker's `function_terminal` reader.
use super::item::FunctionTerminalItem;
use crate::domain::terminal_facts::interface::TerminalFacts;
use crate::types::IndexedFile;
use ryo_language::{FillItem, FunctionTerminal, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    facts: impl TerminalFacts + Send + Sync + 'static,
    instruments: I,
) -> impl for<'a> FillItem<Instruments = I, Relation = FunctionTerminal, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FunctionTerminalItem::new(facts, instruments)
}
