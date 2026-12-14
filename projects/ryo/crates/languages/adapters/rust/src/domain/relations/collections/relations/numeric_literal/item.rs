//! The `numeric_literal` relation of the language: the kind and value of each numeric literal, never its spelling; one in the
//! arguments of a standard macro whose arguments are expressions is read there too. A sign is not part of the literal.

use crate::domain::file_view::types::FileParts;
use crate::domain::numeric_literals::interface::WriteNumbers;
use ryo_language::{Dictionary, FillItem, NumericLiteral, NumericLiteralRow, Rows};

/// The reader implementing the `numeric_literal` relation's rows.
pub(crate) struct NumericLiteralItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> NumericLiteralItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteNumbers> FillItem for NumericLiteralItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = NumericLiteral;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<NumericLiteralRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NumericLiteralItem.fill)
            )),
            &[],
            || {
                self.writer.numeric_literal_rows(file.into(), words, rows);
            },
        );
    }
}
