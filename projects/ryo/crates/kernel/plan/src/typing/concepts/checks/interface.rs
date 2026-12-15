//! Output heading checks.

use crate::typing::errors::TypingError;
use ryo_relations::description::types::ColumnDescription;
use ryo_ryoql::QuerySpan;
use ryo_table::table::types::ColumnName;

/// Validate the emitted subject and keys against the output columns.
pub(crate) trait ChecksServicePort {
    /// Return headings in declaration order after all referenced columns resolve.
    fn output_headings(
        &self,
        fields: &[ColumnDescription],
        subject: &ColumnName,
        keys: &[ColumnName],
        span: QuerySpan,
    ) -> Result<Vec<ColumnName>, TypingError>;
}
