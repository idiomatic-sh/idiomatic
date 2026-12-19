//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments. A call of a type written
//! out converts, and has no row, as it has none of `static_call`.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::CallArgument;
/// The reader the `parse` contract hands the `call_argument` relation to, which reads its rows from a file's tree.
pub(super) struct CallArgumentItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> CallArgumentItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    CallArgumentItem<I,R:GoNamesServicePort> => CallArgument, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.call_argument_rows(&file.tree, &words) { rows.write(row); }
    }
}
