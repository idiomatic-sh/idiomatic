//! Operations for packed words.
use super::types::Words;
use ryo_table::table::types::CellWord;

/// Choose a compact encoding for one immutable column.
pub(crate) trait PackedWordsServicePort {
    /// Select the narrowest lossless representation of these values.
    fn encode(&self, values: &[CellWord]) -> Words;
}
