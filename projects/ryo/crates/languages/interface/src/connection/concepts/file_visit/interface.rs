//! Walked file handoff trait received by `WalkUseCase::walk`.

use super::types::FileFacts;
use crate::connection::interface::FactSource;

/// Receives a walked file from `WalkUseCase::walk` while the parse lives.
pub trait FileVisit {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Consumes the walked file and its concrete `FactSource`.
    fn visit<F>(&mut self, file: FileFacts<'_, Self::Instruments, F>)
    where
        F: FactSource<Instruments = Self::Instruments>;
}
