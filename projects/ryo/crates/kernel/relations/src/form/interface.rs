//! Project typed rows into encoded batches.

use crate::catalog::types::Relation;
use crate::row_writer::interface::RowWriter;
use crate::row_writer::types::ReportScope;
use crate::row_writer::types::{Missing, ReportText};

/// A buffered sequence of admitted rows and partial reports.
pub trait TypedBatch {
    /// Drain the batch once in emission order.
    fn drain(&mut self, out: &mut impl RowWriter);
}

/// Destination for encoded relation rows and their partial reports.
pub trait EncodedRows {
    /// Consume one row's words before the row buffer is reused.
    fn words(&mut self, relation: Relation, words: &[ryo_table::table::types::CellWord]);
    /// Preserve the reported scope and any affected file.
    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    );
}

/// Project a typed sequence into stored words and partial reports.
pub trait ProjectRows {
    /// Drain the batch without buffering an intermediate copy.
    fn project_rows(&self, batch: &mut impl TypedBatch, out: &mut impl EncodedRows)
    where
        Self: Sized;
}
