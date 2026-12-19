//! The `comment` relation of the language: every comment's content without its delimiters, and whether rustdoc reads it.
use crate::domain::file_view::types::FileParts;
use crate::domain::syntax_rows::interface::SyntaxRowsServicePort;
use ryo_language::Comment;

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

ryo_language::fills! {
    CommentItem<I, W: SyntaxRowsServicePort> => Comment,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.comment_rows(file.into(), words) { rows.write(row); }

    }
}
