//! Text remains unnumbered until it reaches the receiving worker.

use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;

/// A single host cell before assigning worker-local word IDs.
#[derive(Clone, Copy, Debug)]
pub enum HostValue<'a> {
    /// Encoded cell of a non-symbol column or the null sentinel.
    Word(CellWord),
    /// The receiving worker assigns the ordinary ID of this spelling.
    Text(TextBytes<'a>),
}
