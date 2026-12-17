//! The `defines` relation of the language: every name a file declares or brings in, its refinement under its shared kind.
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Defines;

/// The reader implementing the `defines` relation's rows.
pub(super) struct DefinesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> DefinesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    DefinesItem<I, W: DeclarationsServicePort> => Defines,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.defines_rows(file,words) { match row {Ok(value)=>rows.write(value),Err(problem)=>rows.partial(problem.reason,problem.missing)} }

    }
}
