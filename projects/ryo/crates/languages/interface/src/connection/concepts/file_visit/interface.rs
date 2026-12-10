//! Walked file handoff trait received by `WalkUseCase::walk`.

use super::types::FileFacts;
use crate::connection::interface::FactSource;

/// Receives a walked file from `WalkUseCase::walk` while the parse lives.
pub trait FileVisit {
    /// Consumes the walked file and its concrete `FactSource`.
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource;
}
