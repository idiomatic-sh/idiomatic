//! TypeScript `numeric_literal` rows: the kind and value the parser decoded for each numeric literal, never its spelling.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::{SyntaxReading as _, WriteNumbers as _};
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `numeric-literal` rows of one TypeScript file from the numeric properties of its literals.
pub(crate) struct NumericLiteralItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> NumericLiteralItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `numeric-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    NumericLiteralItem<I> => ryo_language::NumericLiteral, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        SyntaxReadingService.numbers(kit).numeric_literal_rows(file, words, rows);
    }
}
