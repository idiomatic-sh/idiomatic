//! Static `HostTablesServicePort` contract for file-scope host table fills.
use crate::host_tables::types::HostValue;
use crate::scan::errors::FileRefusal;
use ryo_operators::prepare::types::HostedNumber;
use ryo_table::table::schema::Shape;

/// Supplies request-declared host tables written once at worker open.
pub trait HostTablesServicePort: Sync {
    /// Declared host relation shapes in [`HostedNumber`] order.
    fn shapes(&self) -> &[Shape];

    /// Supply each column in schema order and its cells in row order.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if filling the host table fails.
    fn columns(
        &self,
        relation: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>;
}
