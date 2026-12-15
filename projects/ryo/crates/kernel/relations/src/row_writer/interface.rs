//! The `row_writer` contract.
use super::types::ReportScope;
use crate::cells::types::FileId;
use crate::row_writer::types::{Missing, ReportText};

/// Deliver a partial report to the destination of the current batch.
pub trait RowWriterServicePort {
    /// Preserve the relation, scope, text and affected rows in emission order.
    fn deliver<R>(
        &self,
        out: &mut impl Rows<R>,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    );
}

/// The typed row sink for one row type implemented by the language's filler writer.
pub trait Rows<Row> {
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
        pub trait RowWriter: $( $( Rows<crate::catalog::types::$row> + )* )* {}
        impl<W> RowWriter for W where W: $( $( Rows<crate::catalog::types::$row> + )* )* {}
    };
}
each_relation!(writer);
