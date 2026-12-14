//! The `call_argument` relation of the language: each argument of a call whose callee is a path written out, or of a method called by
//! name, by its place among the arguments.

use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::WriteReferences;
use ryo_language::{CallArgument, CallArgumentRow, Dictionary, FillItem, Rows};

/// The reader implementing the `call_argument` relation's rows.
pub(crate) struct CallArgumentItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> CallArgumentItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteReferences> FillItem for CallArgumentItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = CallArgument;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<CallArgumentRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(CallArgumentItem.fill)
            )),
            &[],
            || {
                self.writer.call_argument_rows(file.into(), words, rows);
            },
        );
    }
}
