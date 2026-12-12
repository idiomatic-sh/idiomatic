//! Contract for the `implementations` domain concept.

use super::types::Header;
use ryo_language::Tree;

/// Operations provided by the `implementations` domain concept.
pub(crate) trait Implementations {
    /// The batch operation bound to one worker.
    type Index<'i, I: ryo_language::Instruments + 'i>: Index;
    /// Bind the name index to the requesting worker.
    fn index<'i, I>(&self, instruments: &'i I) -> Self::Index<'i, I>
    where
        I: ryo_language::Instruments;

    /// The header of the `impl` at `at`: its name (`Display for Point` of `impl<T: X> Display for Point<T> where T: Y`),
    /// from its `impl` keyword to its body.
    fn implemented(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        at: ryo_language::Position,
    ) -> Option<Header>;
}

/// Perform the file-wide implementations operation.
pub(crate) trait Index {
    /// Look up a unique struct or enum, indexing declarations on first use.
    fn declared_once(
        &self,
        tree: &Tree<'_>,
        symbols: &mut ryo_language::Symbols,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position>;
}
