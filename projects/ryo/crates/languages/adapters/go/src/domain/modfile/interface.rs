//! Contract for the `modfile` domain concept.

use crate::domain::syntax::interface::Output;
use ryo_language::ByteSlice;

/// Operations for reading a `go.mod` file into a Go syntax tree `Output`.
pub(crate) trait ModfileServicePort {
    /// Reads `text` as a `go.mod` file and emits its `ModFile`/`ModLine`/`ModLineBlock` tree into `out`.
    fn read(&self, text: ByteSlice<'_>, out: &mut impl Output);
}
