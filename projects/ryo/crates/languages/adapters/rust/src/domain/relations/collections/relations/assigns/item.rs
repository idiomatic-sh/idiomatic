//! The `assigns` relation of the language: the string literal a single-name `let` binds, linked to the binding and the literal.

use crate::domain::bindings::interface::WriteBindings;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Assigns, AssignsRow, Dictionary, FillItem, Rows};

/// The reader implementing the `assigns` relation's rows.
pub(crate) struct AssignsItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> AssignsItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteBindings> FillItem for AssignsItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Assigns;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        _words: &mut Dictionary<I>,
        rows: &mut impl Rows<AssignsRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(AssignsItem.fill)
            )),
            &[],
            || {
                self.writer.assigns_rows(file.into(), rows);
            },
        );
    }
}
