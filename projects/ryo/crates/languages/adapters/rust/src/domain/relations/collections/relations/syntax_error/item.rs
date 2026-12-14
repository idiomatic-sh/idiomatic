//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::types::FileParts;
use crate::domain::syntax_rows::interface::SyntaxRowsServicePort;
use ryo_language::{Dictionary, FillItem, Rows, SyntaxError, SyntaxErrorRow};

/// The reader implementing the `syntax_error` relation's rows.
pub(super) struct SyntaxErrorItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> SyntaxErrorItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: SyntaxRowsServicePort> FillItem for SyntaxErrorItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = SyntaxError;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<SyntaxErrorRow>,
        ) {
            for row in self.writer.syntax_error_rows(file.into(), words) { rows.write(row); }
        }
    }
}
