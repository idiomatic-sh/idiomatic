//! TypeScript `call_argument` rows: each argument of a call or `new`, by its place among the arguments.

use crate::domain::call_argument_reader::interface::CallArgumentReader as _;
use crate::domain::call_argument_reader::service::CallArgumentReaderService;
use crate::domain::file_view::types::TypeScriptFile;

/// Reads the `call-argument` rows of one TypeScript file from its syntax tree.
pub(crate) struct CallArgumentItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> CallArgumentItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem<I> => ryo_language::CallArgument, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        CallArgumentReaderService::new(kit).call_argument_rows(file, words, rows);
    }
}
