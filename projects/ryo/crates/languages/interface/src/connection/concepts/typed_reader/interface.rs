//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::errors::WalkError;
use crate::connection::interface::FactSource;
use crate::connection::types::VisitRequest;
use ryo_tree::FileTree;

/// Typed consumer receiving a walked `NumberedFile` with a borrowed `FactSource`.
pub trait NumberedConsumer {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Consumes one walked file and its fact source without wrapping the borrowed source.
    fn consume<'file, F>(
        &mut self,
        file: NumberedFile<'file, Self::Instruments, F>,
        symbols: &mut Symbols,
    ) where
        F: FactSource<Instruments = Self::Instruments> + ?Sized,
        NumberedFile<'file, Self::Instruments, F>: Into<NumberedFile<'file, Self::Instruments>>;
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReader {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` if the language cannot read the file or reports
    /// success without delivering exactly one model.
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<Self::Instruments>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer<Instruments = Self::Instruments>,
    ) -> Result<(), WalkError>;
}
