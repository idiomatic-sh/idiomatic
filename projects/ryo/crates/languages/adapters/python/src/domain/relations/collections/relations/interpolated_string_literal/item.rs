//! Read decoded literal elements from f-strings.
use crate::domain::literal_facts::interface::WriteLiteralFacts;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, InterpolatedStringLiteral};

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

impl<I: Instruments, W: WriteLiteralFacts> FillItem for InterpolatedStringLiteralItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = InterpolatedStringLiteral;
    ryo_language::fills! {
        method InterpolatedStringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::InterpolatedStringLiteralRow>,
        ) {
            self.writer.interpolated_string_literal_rows(&file.syntax, words, rows);
        }
    }
}
