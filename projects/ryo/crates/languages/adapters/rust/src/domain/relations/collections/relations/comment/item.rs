//! The `comment` relation of the language: every comment's content without its delimiters, and whether rustdoc reads it.

use crate::domain::file_view::types::FileParts;
use crate::domain::syntax_rows::interface::SyntaxRowsServicePort;
use ryo_language::{Comment, CommentRow, Dictionary, FillItem, Rows};

/// The reader implementing the `comment` relation's rows.
pub(super) struct CommentItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> CommentItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: SyntaxRowsServicePort> FillItem for CommentItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Comment;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<CommentRow>,
        ) {
            for row in self.writer.comment_rows(file.into(), words) { rows.write(row); }
        }
    }
}
