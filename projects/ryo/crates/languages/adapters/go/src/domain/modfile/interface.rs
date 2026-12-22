//! Bind a module parser to the tree being written.

use ryo_language::author::types::ByteSlice;
use ryo_language::{Instruments, TreeReadServicePort as TreeRead};

/// Bind each concrete syntax destination before reading the file.
pub(crate) trait ModfileServicePort {
    /// Measurement policy for the entire bound read.
    type Recorder: Instruments;
    /// Measurement policy of the selected module reader.
    fn instruments(&self) -> &Self::Recorder;
    /// Stream the module directly into the selected tree.
    type Reader<'a, Out: TreeRead + 'a>: From<(&'a Self, &'a mut Out)> + ModuleReadServicePort
    where
        Self: 'a;
}
/// A module parser bound to its current destination.
pub(crate) trait ModuleReadServicePort {
    /// Tokenize module lines and record unclosed blocks.
    fn read(&mut self, text: ByteSlice<'_>);
}
