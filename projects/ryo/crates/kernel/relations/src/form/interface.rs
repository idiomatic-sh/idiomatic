//! Project typed rows into encoded batches.
use crate::catalog::types::Relation;
use crate::row_writer::interface::RowWriter;
use crate::row_writer::types::{Missing, ReportScope, ReportText};
use ryo_table::table::types::CellWord;

/// A buffered sequence of admitted rows and partial reports.
pub trait TypedBatch {
    /// Drain the batch once in emission order.
    fn drain(&mut self, out: &mut impl RowWriter);
}

/// Destination for encoded relation rows and their partial reports.
pub trait EncodedRows {
    /// Consume one row's words before the row buffer is reused.
    fn words(&mut self, relation: Relation, words: &[CellWord]);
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
pub trait FormServicePort {
    /// Drain the batch without buffering an intermediate copy.
    fn project_rows(&self, batch: &mut impl TypedBatch, out: &mut impl EncodedRows)
    where
        Self: Sized;
}

/// Borrow a worker's encoder and partial report delivery for a batch.
pub trait FormSessionsServicePort {
    /// Bind the row operations to this worker's recorder.
    fn form(&self) -> impl FormServicePort;
}
