//! Read only demanded numeric occurrences, preserving partiality and real source IDs.
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, NumericLiteral};

/// Optional numeric literal reader; no projection runs until this relation is requested.
pub(super) struct NumericLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> NumericLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: Instruments, W: NumericLiteralsServicePort> FillItem for NumericLiteralItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = NumericLiteral;
    ryo_language::fills! {
        method NumericLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
        ) {
            for row in self.writer.numeric_literal_rows(
                &file.syntax, &mut file.model.words.get_mut().fixed, &mut file.buffers.text, words,
            ) {
                rows.write(row);
            }
        }
    }
}
