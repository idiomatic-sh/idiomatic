//! The `annotates` relation of the language: the type of each named parameter, result, receiver and field, and of each name a `var` or
//! `const` gives a type, as written; for what has no name (a result of a type alone), the type of the field.

use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::service::DefinitionsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use ryo_language::Annotates;

/// The reader the `parse` contract hands the `annotates` relation to, which reads its rows from a file's tree.
pub(crate) struct AnnotatesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    AnnotatesItem<I> => Annotates, file('f, GoFile<'f, I>) |file, words, rows, kit| {
        let words = FileViewService.words(words, file.scratch);
        DefinitionsService::new(kit).annotates_rows(&file.tree, &words, rows);
    }
}
