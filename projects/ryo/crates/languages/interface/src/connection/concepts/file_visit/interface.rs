//! Walked file handoff trait received by `WalkUseCase::walk`.

use super::types::FileFacts;
use crate::connection::interface::FactSource;

/// Receives a language's parsed file while its state lives.
pub trait ParsedVisit<W: crate::connection::interface::Fillers + ?Sized> {
    /// Lends the provider state to the reader.
    fn visit(&mut self, parsed: super::types::ParsedFile<'_, '_, W>);
}

/// Consumes a walked file with a bound fact source.
pub trait FileVisit {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Consumes the walked file and its concrete `FactSource`.
    fn visit<F>(&mut self, file: FileFacts<'_, Self::Instruments, F>)
    where
        F: FactSource<Instruments = Self::Instruments>;
}
