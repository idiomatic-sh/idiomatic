//! The `defines` relation of the language: every name a file declares or brings in, its refinement under its shared kind.

use crate::domain::declarations::interface::WriteDeclarations;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Defines, DefinesRow, Dictionary, Rows};

/// The reader implementing the `defines` relation's rows.
pub(crate) struct DefinesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> DefinesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteDeclarations> RustFill for DefinesItem<I, W> {
    type Relation = Defines;

    fn fill(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DefinesRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinesItem.fill)
            )),
            &[],
            || {
                self.writer.defines_rows(file, words, rows);
            },
        );
    }
}
