//! The `defines` relation of the language: every name a file declares or brings in, its refinement under its shared kind.

use crate::domain::declarations::interface::WriteDeclarations;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Defines, DefinesRow, Dictionary, FillItem, Rows};

/// The reader implementing the `defines` relation's rows.
pub(super) struct DefinesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> DefinesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteDeclarations> FillItem for DefinesItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Defines;

    ryo_language::fills! {
        method DefinesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<DefinesRow>,
        ) {
            self.writer.defines_rows(file.into(), words, rows);
        }
    }
}
