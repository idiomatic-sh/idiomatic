//! Bind a symbol policy to the recorder for one worker.

use super::interface::{OpenWordsServicePort, SymbolTable, TokenWordsServicePort};
use super::service::OpenWordsService;
use instrumentation::Instruments;

/// Bind the ordered spelling collector to the selected table and kit.
pub(crate) fn new<'a, S, I, T>(
    table: &'a S,
    instruments: &'a I,
) -> impl OpenWordsServicePort<Collector = T>
where
    S: SymbolTable,
    I: Instruments,
    T: TokenWordsServicePort + From<(&'a S, &'a I)>,
{
    OpenWordsService(move || T::from((table, instruments)))
}
