//! The `annotates` relation of the language: the type of each named parameter, result, receiver and field, and of each name a `var` or
//! `const` gives a type, as written; for what has no name (a result of a type alone), the type of the field.

use crate::domain::definitions::interface::DefinitionsServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use ryo_language::Annotates;
/// The reader the `parse` contract hands the `annotates` relation to, which reads its rows from a file's tree.
pub(super) struct AnnotatesItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> AnnotatesItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    AnnotatesItem<I,R:DefinitionsServicePort> => Annotates, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.annotates_rows(&file.tree, &words) { rows.write(row); }
    }
}
