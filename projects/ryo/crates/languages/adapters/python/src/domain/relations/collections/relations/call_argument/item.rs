//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments as they are written.
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::{CallArgumentServicePort as _, NameFactsServicePort};
use ryo_language::CallArgument;

/// Reads the `call-argument` rows of one Python file from its syntax tree.
pub(super) struct CallArgumentItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> CallArgumentItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    CallArgumentItem<I, W: NameFactsServicePort> => CallArgument, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Arguments::from((&owner.writer,rows)).call_argument_rows(&file.syntax,words);
        }
}
