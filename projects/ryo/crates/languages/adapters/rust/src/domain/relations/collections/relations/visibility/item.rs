//! The `visibility` relation of the language: the visibility an item, a field or a variant is written with, as written.

use crate::domain::file_view::types::FileParts;
use crate::domain::visibilities::interface::VisibilitiesServicePort;
use ryo_language::{Dictionary, FillItem, Rows, Visibility, VisibilityRow};

/// The reader implementing the `visibility` relation's rows.
pub(crate) struct VisibilityItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> VisibilityItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: VisibilitiesServicePort> FillItem for VisibilityItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Visibility;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<VisibilityRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VisibilityItem.fill)
            )),
            &[],
            || {
                self.writer.visibility_rows(file.into(), words, rows);
            },
        );
    }
}
