//! The `static_call` relation of the language: a call whose callee is a path written out, or a method called by name.

use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::WriteReferences;
use ryo_language::{Dictionary, FillItem, Rows, StaticCall, StaticCallRow};

/// The reader implementing the `static_call` relation's rows.
pub(crate) struct StaticCallItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> StaticCallItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteReferences> FillItem for StaticCallItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = StaticCall;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<StaticCallRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StaticCallItem.fill)
            )),
            &[],
            || {
                self.writer.static_call_rows(file.into(), words, rows);
            },
        );
    }
}
