//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments as they are written.

use crate::domain::model_view::types::PythonWalk;

/// Reads the `call-argument` rows of one Python file from its syntax tree.
pub(crate) struct CallArgumentItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> CallArgumentItem<I, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: crate::domain::name_facts::interface::WriteNameFacts>
    crate::domain::model_view::interface::PythonFill<I> for CallArgumentItem<I, W>
{
    type Relation = ryo_language::CallArgument;
    ryo_language::fills! {
        bound CallArgumentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
        ) {
            self.writer.call_argument_rows(&file.syntax, words, rows);
        }
    }
}
