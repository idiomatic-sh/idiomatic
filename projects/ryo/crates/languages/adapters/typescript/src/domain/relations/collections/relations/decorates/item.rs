//! TypeScript decorates rows.

use crate::domain::decorations::interface::Decorations as _;
use crate::domain::decorations::service::DecorationsService;
use crate::domain::file_view::types::TypeScriptFile;

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(crate) struct DecoratesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> DecoratesItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `decorates` from the walked file: every row of the file, once.
ryo_language::fills! {
    DecoratesItem<I> => ryo_language::Decorates, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        DecorationsService::new(kit).decorates_rows(file, words, rows);
    }
}
