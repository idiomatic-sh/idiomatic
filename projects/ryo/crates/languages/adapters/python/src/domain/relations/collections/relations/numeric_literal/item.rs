//! Read only demanded numeric occurrences, preserving partiality and real source IDs.

use crate::domain::model_view::types::PythonWalk;

/// Optional numeric literal reader; no projection runs until this relation is requested.
pub(crate) struct NumericLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> NumericLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    W: crate::domain::numeric_literals::interface::WriteNumericLiterals,
> crate::domain::model_view::interface::PythonFill<I> for NumericLiteralItem<I, W>
{
    type Relation = ryo_language::NumericLiteral;
    ryo_language::fills! {
        bound NumericLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
        ) {
            self.writer.numeric_literal_rows(&file.syntax, &mut file.model.words.get_mut().fixed, &mut file.buffers.text, words, rows);
        }
    }
}
