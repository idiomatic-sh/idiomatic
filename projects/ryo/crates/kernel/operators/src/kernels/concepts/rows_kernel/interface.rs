//! Write a bound table of symbol literals.
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_symbols::lookup::types::TextId;

/// Write a bound table of symbol literals.
pub(crate) trait RowsKernelServicePort {
    /// Write a bound table of symbol literals.
    fn write_rows(&self, rows: &[Box<[TextId]>], out: &mut impl RowWriteServicePort);
}
