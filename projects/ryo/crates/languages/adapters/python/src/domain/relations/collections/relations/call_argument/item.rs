//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments as they are written.
use crate::domain::name_facts::interface::WriteNameFacts;
use crate::types::IndexedFile;
use ryo_language::{CallArgument, FillItem, Instruments};

/// Reads the `call-argument` rows of one Python file from its syntax tree.
pub(super) struct CallArgumentItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> CallArgumentItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: Instruments, W: WriteNameFacts> FillItem for CallArgumentItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = CallArgument;
    ryo_language::fills! {
        method CallArgumentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
        ) {
            self.writer.call_argument_rows(&file.syntax, words, rows);
        }
    }
}
