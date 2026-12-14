//! The `static_import` relation of the language: each name a `use` brings into scope, by the path it imports.

use crate::domain::file_view::types::FileParts;
use crate::domain::imports::interface::ImportsServicePort;
use ryo_language::{Dictionary, FillItem, Rows, StaticImport, StaticImportRow};

/// The reader implementing the `static_import` relation's rows.
pub(crate) struct StaticImportItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> StaticImportItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: ImportsServicePort> FillItem for StaticImportItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = StaticImport;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<StaticImportRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StaticImportItem.fill)
            )),
            &[],
            || {
                self.writer.static_import_rows(file.into(), words, rows);
            },
        );
    }
}
