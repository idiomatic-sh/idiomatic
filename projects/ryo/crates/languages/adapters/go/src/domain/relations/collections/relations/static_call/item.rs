//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the unknown
//! value of a dynamic callee. A call of a type written out (`[]byte(s)`) converts, and has no row.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::relations::interface::ReadViewsNames;
use ryo_language::StaticCall;

/// The reader the `parse` contract hands the `static_call` relation to, which reads its rows from a file's tree.
pub(crate) struct StaticCallItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    StaticCallItem<I> => StaticCall, file('f, GoFile<'f, I>) readers(readers: ReadViewsNames) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.names().static_call_rows(&file.tree, &words, rows);
    }
}
