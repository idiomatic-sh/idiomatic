//! Read decoded literal elements from f-strings.

use crate::domain::model_view::types::PythonWalk;

/// The optional decoded f-string literal reader.
pub(crate) struct InterpolatedStringLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> InterpolatedStringLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: crate::domain::literal_facts::interface::WriteLiteralFacts>
    crate::domain::model_view::interface::PythonFill<I> for InterpolatedStringLiteralItem<I, W>
{
    type Relation = ryo_language::InterpolatedStringLiteral;
    ryo_language::fills! {
        bound InterpolatedStringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::InterpolatedStringLiteralRow>,
        ) {
            self.writer.interpolated_string_literal_rows(&file.syntax, words, rows);
        }
    }
}
