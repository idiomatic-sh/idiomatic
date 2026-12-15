//! Optional decoded bytes; source spelling is never parsed by this reader.
use crate::domain::literal_facts::interface::WriteLiteralFacts;
use crate::domain::model_view::interface::BuildModel as _;
use crate::domain::model_view::types::ModelPart;
use crate::types::IndexedFile;
use ryo_language::{BytesLiteral, FillItem, Instruments};

/// Optional reader for original byte-string occurrences.
pub(super) struct BytesLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> BytesLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: Instruments, W: WriteLiteralFacts> FillItem for BytesLiteralItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = BytesLiteral;
    ryo_language::fills! {
        method BytesLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::BytesLiteralRow>,
        ) {
            file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            self.writer.bytes_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words, rows);
        }
    }
}
