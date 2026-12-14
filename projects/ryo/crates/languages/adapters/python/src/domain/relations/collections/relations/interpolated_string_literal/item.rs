//! Read decoded literal elements from f-strings.

use crate::types::IndexedFile;

/// The optional decoded f-string literal reader.
pub(super) struct InterpolatedStringLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> InterpolatedStringLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: crate::domain::literal_facts::interface::WriteLiteralFacts>
    ryo_language::FillItem for InterpolatedStringLiteralItem<I, W>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::InterpolatedStringLiteral;
    ryo_language::fills! {
        method InterpolatedStringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::InterpolatedStringLiteralRow>,
        ) {
            self.writer.interpolated_string_literal_rows(&file.syntax, words, rows);
        }
    }
}
