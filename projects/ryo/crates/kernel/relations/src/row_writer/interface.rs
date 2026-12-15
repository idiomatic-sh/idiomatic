//! The `row_writer` contract.
use super::types::{PartialReport, ReportScope};
use crate::cells::types::FileId;
use crate::row_writer::types::{Missing, ReportText};

/// Deliver a partial report to the destination of the current batch.
pub trait RowWriterServicePort {
    /// Bind a typed destination to this service for the duration of a drain.
    type Writer<'a, Row, W>: RowsServicePort<Row> + From<(&'a Self, &'a mut W)>
    where
        Self: 'a,
        W: RowsServicePort<Row> + 'a;

    /// Resolve the original diagnostic to its project or file destination.
    fn deliver<'a>(
        &self,
        scope: ReportScope,
        report: ReportText<'a>,
        missing: Missing,
    ) -> PartialReport<'a>;
}

/// The typed row sink for one row type implemented by the language's filler writer.
pub trait RowsServicePort<Row> {
    /// Writes one row; called once per row a language fills.
    fn write(&mut self, row: Row);
    /// Reports that the file's rows are partial, with what is missing.
    fn partial(&mut self, report: ReportText<'_>, missing: Missing);
    /// Reports that the rows of file `file` are partial, with what is missing.
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing);
}
/// Implements the sink contract for every admitted row.
macro_rules! writer {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        /// A language writer that accepts every admitted row type.
        pub trait RowWriter: $( $( RowsServicePort<crate::catalog::types::$row> + )* )* {}
        impl<W> RowWriter for W where W: $( $( RowsServicePort<crate::catalog::types::$row> + )* )* {}
    };
}
each_relation!(writer);
