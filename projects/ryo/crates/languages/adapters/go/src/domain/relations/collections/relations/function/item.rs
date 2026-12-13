//! The `function` relation of the language: every `func` declaration at any depth, methods included; a function literal is no function.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use crate::domain::signatures::interface::{Signatures as _, WriteSignatures as _};
use crate::domain::signatures::service::SignaturesService;
use ryo_language::Function;

/// The reader the `parse` contract hands the `function` relation to, which reads its rows from a file's tree.
pub(crate) struct FunctionItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    FunctionItem<I> => Function, file('f, GoFile<'f, I>) |file, words, rows, kit| {
        let words = FileViewService.words(words, file.scratch);
        SignaturesService.writer(kit).function_rows(&file.tree, &words, rows);
    }
}
