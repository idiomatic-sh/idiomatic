//! The `string_literal` relation of the language: every string, interpreted or raw, with the text its escapes and its quotes stand
//! for. An import path and a struct tag are strings; an import path is marked as an import specifier. One whose escapes make a byte
//! that is no UTF-8 has the unknown value of a string that is no text.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::{GoNames as _, WriteNames as _};
use crate::domain::go_names::service::GoNamesService;
use ryo_language::StringLiteral;

/// The reader the `parse` contract hands the `string_literal` relation to, which reads its rows from a file's tree.
pub(crate) struct StringLiteralItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, file('f, GoFile<'f, I>) |file, words, rows, kit| {
        let words = FileViewService.words(words, file.scratch);
        GoNamesService.writer(kit).string_literal_rows(&file.tree, &words, rows);
    }
}
