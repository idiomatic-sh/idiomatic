//! Row extraction from a parsed Rust file.
use crate::domain::file_view::types::FileParts;
use ryo_language::{CommentRow, Dictionary, Instruments, SyntaxErrorRow};

/// Read the comments and parser diagnostics preserved in the original source.
pub(crate) trait SyntaxRowsServicePort {
    /// Write comment content, source spans and rustdoc status in source order.
    fn comment_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl Instruments>,
    ) -> impl Iterator<Item = CommentRow>;
    /// Write diagnostics in parser order, once per file.
    fn syntax_error_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl Instruments>,
    ) -> impl Iterator<Item = SyntaxErrorRow>;
}
