//! The provider lends its file data. The engine binds lazy fact access.

use super::types::{FileFacts, ParsedFile};
use crate::connection::interface::{FactSource, Fillers};

/// Receives a borrowed provider model while the parser's file state lives.
pub trait ParsedVisitServicePort<W: Fillers> {
    /// Lend one parsed file. The borrow of the model can end before its contents expire.
    fn visit<'file>(&mut self, file: ParsedFile<'file, W::Instruments, &mut W::File<'file>>)
    where
        W: 'file;
}

/// Engine-facing consumer of a file with its lazy fact source bound.
pub trait FileVisit {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Consumes the walked file and its concrete `FactSource`.
    fn visit<F>(&mut self, file: FileFacts<'_, Self::Instruments, F>)
    where
        F: FactSource<Instruments = Self::Instruments>;
}
