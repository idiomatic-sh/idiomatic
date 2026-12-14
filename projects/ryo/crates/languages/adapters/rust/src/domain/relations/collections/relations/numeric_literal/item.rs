//! The `numeric_literal` relation of the language: the kind and value of each numeric literal, never its spelling; one in the
//! arguments of a standard macro whose arguments are expressions is read there too. A sign is not part of the literal.

use crate::domain::file_view::types::FileParts;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use ryo_language::{Dictionary, FillItem, NumericLiteral, NumericLiteralRow, Rows};

/// The reader implementing the `numeric_literal` relation's rows.
pub(super) struct NumericLiteralItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> NumericLiteralItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: NumericLiteralsServicePort> FillItem
    for NumericLiteralItem<I, W>
{
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = NumericLiteral;

    ryo_language::fills! {
        method NumericLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<NumericLiteralRow>,
        ) {
            for number in self.writer.numeric_literal_rows(file.into(), words) {
                match number {
                    Ok(row) => rows.write(row),
                    Err(cause) => rows.partial(cause, ryo_language::Missing::Any),
                }
            }
        }
    }
}
