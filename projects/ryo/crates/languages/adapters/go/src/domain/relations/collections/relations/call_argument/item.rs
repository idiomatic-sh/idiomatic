//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments. A call of a type written
//! out converts, and has no row, as it has none of `static_call`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::relations::interface::ReadViewsNames;
use ryo_language::CallArgument;

/// The reader the `parse` contract hands the `call_argument` relation to, which reads its rows from a file's tree.
pub(crate) struct CallArgumentItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    CallArgumentItem<I> => CallArgument, file('f, GoFile<'f, I>) readers(readers: ReadViewsNames) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.names().call_argument_rows(&file.tree, &words, rows);
    }
}
