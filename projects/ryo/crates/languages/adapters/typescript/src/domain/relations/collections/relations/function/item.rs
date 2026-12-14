//! TypeScript function rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::{Scopes as _, WriteScopes as _};
use crate::domain::scopes::service::ScopesService;

/// Reads the `function` rows of one TypeScript file from its syntax tree.
pub(crate) struct FunctionItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FunctionItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `function` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionItem<I> => ryo_language::Function, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        ScopesService.writer(kit).function_rows(file, words, rows);
    }
}
