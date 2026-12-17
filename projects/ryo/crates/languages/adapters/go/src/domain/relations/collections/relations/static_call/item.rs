//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the unknown
//! value of a dynamic callee. A call of a type written out (`[]byte(s)`) converts, and has no row.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::StaticCall;
/// The reader the `parse` contract hands the `static_call` relation to, which reads its rows from a file's tree.
pub(super) struct StaticCallItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> StaticCallItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    StaticCallItem<I,R:GoNamesServicePort> => StaticCall, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.static_call_rows(&file.tree, &words) { rows.write(row); }
    }
}
