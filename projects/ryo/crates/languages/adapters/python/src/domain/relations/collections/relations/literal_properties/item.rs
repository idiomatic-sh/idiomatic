//! Emit optional primitive-literal properties from parser-owned payloads.

use crate::types::IndexedFile;

/// The optional Python primitive-literal reader.
pub(super) struct LiteralPropertiesItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> LiteralPropertiesItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: crate::domain::literal_facts::interface::WriteLiteralFacts>
    ryo_language::FillItem for LiteralPropertiesItem<I, W>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::LiteralProperties;
    ryo_language::fills! {
        method LiteralPropertiesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::LiteralPropertiesRow>,
        ) {
            self.writer.literal_properties_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words, rows);
        }
    }
}
