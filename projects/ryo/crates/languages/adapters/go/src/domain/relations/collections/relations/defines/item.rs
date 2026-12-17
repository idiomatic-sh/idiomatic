//! The `defines` relation of the language: every name a file declares or brings in: functions and methods, types, constants and
//! variables, imported names, fields and methods of types, parameters, results and receivers, type parameters, and the names a short
//! variable declaration or a `range` clause declares, each in the function that holds it. The blank identifier declares nothing. An
//! import of `.` brings in names it cannot list: its name is the unknown value of a dot import.

use crate::domain::definitions::interface::DefinitionsServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use ryo_language::Defines;
/// The reader the `parse` contract hands the `defines` relation to, which reads its rows from a file's tree.
pub(super) struct DefinesItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> DefinesItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    DefinesItem<I,R:DefinitionsServicePort> => Defines, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.defines_rows(&file.tree, &words) { rows.write(row); }
    }
}
