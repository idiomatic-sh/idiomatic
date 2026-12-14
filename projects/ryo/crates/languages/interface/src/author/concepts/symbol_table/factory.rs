//! Bind a symbol policy to the recorder for one worker.

use super::interface::{SymbolTable, TokenWordsServicePort};
use instrumentation::Instruments;

/// Bind the ordered spelling collector to the selected table and kit.
pub(crate) fn new<'a, S, I, T>(table: &'a S, instruments: &'a I) -> T
where
    S: SymbolTable,
    I: Instruments,
    T: TokenWordsServicePort + From<(&'a S, &'a I)>,
{
    T::from((table, instruments))
}
