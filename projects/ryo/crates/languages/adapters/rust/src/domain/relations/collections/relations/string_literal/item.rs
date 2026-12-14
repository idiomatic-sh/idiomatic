//! The `string_literal` relation of the language: a string literal with its escapes read, in its place; one in the arguments of a
//! standard macro whose arguments are expressions is read there too, and so is a string written on its own in an attribute's
//! arguments, a `cfg` predicate or an ABI. The file a `#[path = "…"]` names is an import specifier.

use crate::domain::file_view::types::FileParts;
use crate::domain::string_literals::interface::StringLiteralsServicePort;
use ryo_language::{Dictionary, FillItem, Rows, StringLiteral, StringLiteralRow};

/// The reader implementing the `string_literal` relation's rows.
pub(crate) struct StringLiteralItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> StringLiteralItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: StringLiteralsServicePort> FillItem
    for StringLiteralItem<I, W>
{
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = StringLiteral;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<StringLiteralRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StringLiteralItem.fill)
            )),
            &[],
            || {
                self.writer.string_literal_rows(file.into(), words, rows);
            },
        );
    }
}
