//! The `function` relation of the language: every `func` declaration at any depth, methods included; a function literal is no function.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::signatures::interface::SignaturesServicePort;
use ryo_language::Function;
/// The reader the `parse` contract hands the `function` relation to, which reads its rows from a file's tree.
pub(super) struct FunctionItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> FunctionItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    FunctionItem<I,R:SignaturesServicePort> => Function, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.function_rows(&file.tree, &words) { rows.write(row); }
    }
}
