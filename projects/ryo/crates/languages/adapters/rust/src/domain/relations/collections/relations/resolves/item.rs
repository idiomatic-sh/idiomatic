//! The `resolves` relation of the language: each type written as a path of one name, with the declaration, import or type parameter
//! that binds the name where it is written.

use crate::domain::file_view::types::FileParts;
use crate::domain::resolutions::interface::ResolutionsServicePort;
use ryo_language::{Dictionary, FillItem, Resolves, ResolvesRow, Rows};

/// The reader implementing the `resolves` relation's rows.
pub(crate) struct ResolvesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ResolvesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: ResolutionsServicePort> FillItem for ResolvesItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Resolves;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<ResolvesRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ResolvesItem.fill)
            )),
            &[],
            || {
                self.writer.resolves_rows(file.into(), words, rows);
            },
        );
    }
}
