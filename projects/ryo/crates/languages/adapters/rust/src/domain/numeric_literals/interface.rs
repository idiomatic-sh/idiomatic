//! Contract for reading stored Rust numeric literals.

use crate::domain::file_view::types::FileParts;
use ryo_language::Dictionary;
use ryo_language::NumericLiteralRow;
use ryo_language::ReportText;

/// Stream numeric facts and unread literal notices in syntax order.
pub(crate) trait NumericLiteralsServicePort {
    /// Read literal properties, preserving partial results after an unread number.
    fn numeric_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = Result<NumericLiteralRow, ReportText<'static>>>;
}
