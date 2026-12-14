//! The `string_literal` relation of the language: every string, interpreted or raw, with the text its escapes and its quotes stand
//! for. An import path and a struct tag are strings; an import path is marked as an import specifier. One whose escapes make a byte
//! that is no UTF-8 has the unknown value of a string that is no text.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::go_names::interface::WriteNames;
use ryo_language::FillItem;
use ryo_language::StringLiteral;

/// The reader the `parse` contract hands the `string_literal` relation to, which reads its rows from a file's tree.
pub(super) struct StringLiteralItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> StringLiteralItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteNames + Send + Sync + 'static> FillItem
    for StringLiteralItem<I, R>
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
            let words = FileViewService.words(words, file.scratch);
            self.reader.string_literal_rows(&file.tree, &words, rows);
        }
    }
}
