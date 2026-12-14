//! Emit optional primitive-literal properties from parser-owned payloads.

use crate::domain::model_view::types::PythonWalk;

/// The optional Python primitive-literal reader.
pub(crate) struct LiteralPropertiesItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> LiteralPropertiesItem<I, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: crate::domain::literal_facts::interface::WriteLiteralFacts>
    crate::domain::model_view::interface::PythonFill<I> for LiteralPropertiesItem<I, W>
{
    type Relation = ryo_language::LiteralProperties;
    ryo_language::fills! {
        bound LiteralPropertiesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::LiteralPropertiesRow>,
        ) {
            self.writer.literal_properties_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words, rows);
        }
    }
}
