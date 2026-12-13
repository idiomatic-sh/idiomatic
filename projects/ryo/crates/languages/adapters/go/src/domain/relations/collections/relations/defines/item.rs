//! The `defines` relation of the language: every name a file declares or brings in: functions and methods, types, constants and
//! variables, imported names, fields and methods of types, parameters, results and receivers, type parameters, and the names a short
//! variable declaration or a `range` clause declares, each in the function that holds it. The blank identifier declares nothing. An
//! import of `.` brings in names it cannot list: its name is the unknown value of a dot import.

use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::service::DefinitionsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use ryo_language::Defines;

/// The reader the `parse` contract hands the `defines` relation to, which reads its rows from a file's tree.
pub(crate) struct DefinesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    DefinesItem<I> => Defines, file('f, GoFile<'f, I>) |file, words, rows, kit| {
        let words = FileViewService.words(words, file.scratch);
        DefinitionsService::new(kit).defines_rows(&file.tree, &words, rows);
    }
}
