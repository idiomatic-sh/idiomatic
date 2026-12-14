//! The `function` relation of the language: every `fn` item with a name, free or associated, nested or not, is a row.

use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::WriteScopes;
use ryo_language::{Dictionary, FillItem, Function, FunctionRow, Rows};

/// The reader implementing the `function` relation's rows.
pub(crate) struct FunctionItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> FunctionItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteScopes> FillItem for FunctionItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Function;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<FunctionRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FunctionItem.fill)
            )),
            &[],
            || {
                self.writer.function_rows(file.into(), words, rows);
            },
        );
    }
}
