//! The `string_literal` relation of the language: every string, interpreted or raw, with the text its escapes and its quotes stand
//! for. An import path and a struct tag are strings; an import path is marked as an import specifier. One whose escapes make a byte
//! that is no UTF-8 has the unknown value of a string that is no text.

use crate::domain::file_view::interface::FileViewServicePort;

use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::FillItem;
use ryo_language::StringLiteral;

/// The reader the `parse` contract hands the `string_literal` relation to, which reads its rows from a file's tree.
pub(super) struct StringLiteralItem<I, V, R> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
}
impl<I, V, R> StringLiteralItem<I, V, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V, reader: R) -> Self {
        Self {
            instruments,
            views,
            reader,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<I> + Send + Sync + 'static,
    R: GoNamesServicePort + Send + Sync + 'static,
> FillItem for StringLiteralItem<I, V, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = StringLiteral;
    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
        ) {
            let words = self.views.words(words, file.scratch);
            for row in self.reader.string_literal_rows(&file.tree, &words) { rows.write(row); }
        }
    }
}
