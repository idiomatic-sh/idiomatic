//! Read decoded literal elements from f-strings.
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::interface::LiteralProjectionServicePort as _;
use crate::domain::model_view::types::PythonFile;
use ryo_language::InterpolatedStringLiteral;

/// The optional decoded f-string literal reader.
pub(super) struct InterpolatedStringLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> InterpolatedStringLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    InterpolatedStringLiteralItem<I, W: LiteralFactsServicePort> => InterpolatedStringLiteral, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((&owner.writer,rows)).interpolated_string_literal_rows(&file.syntax, words);
        }
}
