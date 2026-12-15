//! Contract for the `implementations` domain concept.
use super::types::Header;
use ryo_language::{Instruments, Position, Symbol, Symbols, Tree};

/// Operations provided by the `implementations` domain concept.
pub(crate) trait Implementations {
    /// The batch operation bound to one worker.
    type Index<'i, I: Instruments + 'i>: Index;
    /// Bind the name index to the requesting worker.
    fn index<'i, I>(&self, instruments: &'i I) -> Self::Index<'i, I>
    where
        I: Instruments;

    /// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
    /// from its `impl` keyword to its body.
    fn implemented(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Option<Header>;
}

/// Perform the file-wide implementations operation.
pub(crate) trait Index {
    /// Look up a unique struct or enum, indexing declarations on first use.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        name: Symbol,
    ) -> Option<Position>;
}
