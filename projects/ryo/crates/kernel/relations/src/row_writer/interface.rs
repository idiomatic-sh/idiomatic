//! The `row_writer` contract.

use crate::cells::types::FileId;
use crate::row_writer::types::{Missing, ReportText};

/// The typed row sink for one row type; outbound/language's filler writer implements it, so this crate has no
/// service for it.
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
        pub trait RowWriter: $( $( Rows<crate::$module::$row> + )* )* {}
        impl<W> RowWriter for W where W: $( $( Rows<crate::$module::$row> + )* )* {}
    };
}
each_relation!(writer);
