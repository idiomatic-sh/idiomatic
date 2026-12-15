//! Emit parser-normalized spelling without changing lossless source tokens.
use crate::domain::node::interface::WriteNode;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Identifier, Instruments};

/// Python lexical identifier occurrences.
pub(super) struct IdentifierItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker identifier writer.
    writer: W,
}
impl<I, W> IdentifierItem<I, W> {
    /// Bind the selected identifier writer.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}
impl<I: Instruments, W: WriteNode> FillItem for IdentifierItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = Identifier;
    ryo_language::fills! {
        method IdentifierItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::IdentifierRow>,
        ) {
            self.writer.identifier_rows(&file.syntax, words, rows);
        }
    }
}
