//! The `string_literal` relation of the language: every string, interpreted or raw, with the text its escapes and its quotes stand
//! for. An import path and a struct tag are strings; an import path is marked as an import specifier. One whose escapes make a byte
//! that is no UTF-8 has the unknown value of a string that is no text.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::go_names::interface::GoNamesServicePort;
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

ryo_language::fills! {
    StringLiteralItem<I,R:GoNamesServicePort> => StringLiteral, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.string_literal_rows(&file.tree, &words) { rows.write(row); }
    }
}
