//! The `parameter` relation of the language: a parameter of a function, a method or a closure.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::types::FileParts;

use ryo_language::Parameter;

/// The reader implementing the `parameter` relation's rows.
pub(super) struct ParameterItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ParameterItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    ParameterItem<I, W: BindingsServicePort> => Parameter,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.parameter_rows(file,words) { rows.write(row); }

    }
}
