//! TypeScript `numeric_literal` rows: the kind and value the parser decoded for each numeric literal, never its spelling.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::NumericLiteralRowsServicePort as _;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::NumericLiteral;

/// Reads the `numeric-literal` rows of one TypeScript file from the numeric properties of its literals.
pub(super) struct NumericLiteralItem<I, S> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound syntax reading operations.
    syntax: S,
}

impl<I, S> NumericLiteralItem<I, S> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, syntax: S) -> Self {
        Self {
            instruments,
            syntax,
        }
    }
}

// The engine fills `numeric-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    NumericLiteralItem<I, S: SyntaxReadingServicePort<Instruments = I>> => NumericLiteral,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        S::NumericLiteralRows::from((&owner.syntax,rows)).numeric_literal_rows(file, words);
    }
}
