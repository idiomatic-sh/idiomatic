//! Fixed-width logical rows for grouping-key measurements.

use ryo_table::CellWord;

/// Build the input row before the measurement starts.
pub(super) fn cells<const WIDTH: usize>(words: [u32; WIDTH]) -> [CellWord; WIDTH] {
    words.map(|word| CellWord::from(u64::from(word)))
}
