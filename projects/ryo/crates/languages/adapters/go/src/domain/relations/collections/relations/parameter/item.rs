//! The `parameter` relation of the language: the receiver of a method, each parameter of a function, a method or a function literal,
//! and each of its named results, each in its place in its list. A parameter the declaration does not name has the unknown value of
//! that for its name.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::relations::interface::ReadViewsSignatures;
use crate::domain::signatures::interface::Signatures as _;
use ryo_language::Parameter;

/// The reader the `parse` contract hands the `parameter` relation to, which reads its rows from a file's tree.
pub(crate) struct ParameterItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ParameterItem<I> => Parameter, file('f, GoFile<'f, I>) readers(readers: ReadViewsSignatures) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.signatures().parameter_rows(&file.tree, &words, rows);
    }
}
