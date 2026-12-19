//! TypeScript `call_argument` rows: each argument of a call or `new`, by its place among the arguments.
use crate::domain::call_argument_reader::interface::CallArgumentReaderServicePort;
use crate::domain::call_argument_reader::interface::CallArgumentRowsServicePort as _;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::CallArgument;

/// Reads the `call-argument` rows of one TypeScript file from its syntax tree.
pub(super) struct CallArgumentItem<I, A> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound call argument reader operations.
    arguments: A,
}

impl<I, A> CallArgumentItem<I, A> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, arguments: A) -> Self {
        Self {
            instruments,
            arguments,
        }
    }
}

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem<I, A: CallArgumentReaderServicePort<Instruments = I>> => CallArgument,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        A::CallArgumentRows::from((&owner.arguments,rows)).call_argument_rows(file, words);
    }
}
