//! The text dictionary and path read while evaluating scalar expressions.
use ryo_symbols::TextBytes;
/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWords {
    /// Read the current file's path bytes.
    fn path(&self, file: ryo_table::CellWord) -> TextBytes<'_>;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary;
}
