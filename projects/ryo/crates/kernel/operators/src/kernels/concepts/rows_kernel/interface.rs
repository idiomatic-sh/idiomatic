//! Write a bound table of symbol literals.
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;

/// Write a bound table of symbol literals.
pub(crate) trait RowsKernelServicePort {
    /// Write a bound table of symbol literals.
    fn write_rows(
        &self,
        rows: &[Box<[ryo_symbols::lookup::types::TextId]>],
        out: &mut impl RowWriteServicePort,
    );
}
