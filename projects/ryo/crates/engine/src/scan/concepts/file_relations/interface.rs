//! Static `HostTables` contract for file-scope host table fills.

use crate::scan::errors::FileRefusal;
use ryo_operators::HostedNumber;
use ryo_symbols::Dictionary;
use ryo_table::{Shape, TableFill};

/// Supplies request-declared host tables written once at worker open.
pub trait HostTables: Sync {
    /// Declared host relation shapes in [`HostedNumber`] order.
    fn shapes(&self) -> &[Shape];

    /// Writes one host relation's rows into `fill`, interning text in `words`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if filling the host table fails.
    fn fill<W, K>(
        &self,
        relation: HostedNumber,
        words: &mut Dictionary<K>,
        fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        K: instrumentation::Instruments,
        W: TableFill;
}
