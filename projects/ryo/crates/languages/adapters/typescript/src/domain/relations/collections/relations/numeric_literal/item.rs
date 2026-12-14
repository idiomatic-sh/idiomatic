//! TypeScript `numeric_literal` rows: the kind and value the parser decoded for each numeric literal, never its spelling.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, S> FillItem for NumericLiteralItem<I, S>
where
    I: Instruments,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::NumericLiteral;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method NumericLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.syntax.numeric_literal_rows(file, words, rows);
        }
    }
}
