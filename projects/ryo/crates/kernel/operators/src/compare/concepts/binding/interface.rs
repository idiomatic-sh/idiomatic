//! The text dictionary and path capabilities used while evaluating scalars.
use ryo_symbols::TextBytes;
use ryo_table::CellWord;

/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWords {
    /// Measurements selected for this worker’s symbol dictionary.
    type Instruments: instrumentation::Instruments;
    /// Read the current file's path bytes.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary<Self::Instruments>;
}
