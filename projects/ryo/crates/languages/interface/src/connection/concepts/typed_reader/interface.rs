//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::errors::WalkError;
use crate::connection::interface::FactSource;
use crate::connection::types::VisitRequest;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Typed consumer receiving a walked `NumberedFile` with a borrowed `FactSource`.
pub trait NumberedConsumer {
    /// File storage selected for this worker.
    type Tree: TreeReadServicePort;
    /// Consumes one walked file and its fact source without wrapping the borrowed source.
    fn consume<'file, F>(
        &mut self,
        file: NumberedFile<'file, Self::Tree, F>,
        symbols: &mut Symbols,
    ) where
        F: FactSource<Tree = Self::Tree> + ?Sized,
        NumberedFile<'file, Self::Tree, F>: Into<NumberedFile<'file, Self::Tree>>;
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReader {
    /// File storage selected for this worker.
    type Tree: TreeReadServicePort;
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` if the language cannot read the file or reports
    /// success without delivering exactly one model.
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut Self::Tree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer<Tree = Self::Tree>,
    ) -> Result<(), WalkError>;
}
