//! The `function` relation of the language: every `func` declaration at any depth, methods included; a function literal is no function.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::relations::interface::ReadViewsSignatures;
use crate::domain::signatures::interface::Signatures as _;
use ryo_language::Function;

/// The reader the `parse` contract hands the `function` relation to, which reads its rows from a file's tree.
pub(crate) struct FunctionItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    FunctionItem<I> => Function, file('f, GoFile<'f, I>) readers(readers: ReadViewsSignatures) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.signatures().function_rows(&file.tree, &words, rows);
    }
}
