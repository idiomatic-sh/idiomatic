//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::errors::WalkError;
use crate::connection::interface::FactSource;
use crate::connection::types::VisitRequest;
use ryo_tree::FileTree;

/// Typed consumer receiving a walked `NumberedFile` with a concrete `FactSource`.
pub trait NumberedConsumer {
    /// Consumes one walked file and its concrete `FactSource`.
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, symbols: &mut Symbols)
    where
        F: FactSource;
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReader {
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` when the language cannot read or parse the file.
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError>;
}
