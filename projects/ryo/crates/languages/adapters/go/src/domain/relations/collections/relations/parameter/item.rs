//! The `parameter` relation of the language: the receiver of a method, each parameter of a function, a method or a function literal,
//! and each of its named results, each in its place in its list. A parameter the declaration does not name has the unknown value of
//! that for its name.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::signatures::interface::SignaturesServicePort;
use ryo_language::Parameter;
/// The reader the `parse` contract hands the `parameter` relation to, which reads its rows from a file's tree.
pub(super) struct ParameterItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> ParameterItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    ParameterItem<I,R:SignaturesServicePort> => Parameter, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.parameter_rows(&file.tree, &words) { rows.write(row); }
    }
}
