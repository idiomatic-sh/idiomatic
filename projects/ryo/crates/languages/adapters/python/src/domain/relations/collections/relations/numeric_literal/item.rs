//! Read only demanded numeric occurrences, preserving partiality and real source IDs.
use crate::domain::model_view::types::PythonFile;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use ryo_language::NumericLiteral;

/// Optional numeric literal reader; no projection runs until this relation is requested.
pub(super) struct NumericLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> NumericLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    NumericLiteralItem<I, W: NumericLiteralsServicePort> => NumericLiteral, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            for row in owner.writer.numeric_literal_rows(
                &file.syntax, &mut file.model.words.get_mut().fixed, &mut file.buffers.text, words,
            ) {
                rows.write(row);
            }
        }
}
