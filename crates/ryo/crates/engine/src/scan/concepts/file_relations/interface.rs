//! Static `HostTables` contract implemented by callers supplying request host tables.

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
    fn fill<W>(
        &self,
        relation: HostedNumber,
        words: &mut Dictionary,
        fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill;
}
