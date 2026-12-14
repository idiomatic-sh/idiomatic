//! The `string_literal` relation of the language: every string, f-string and t-string, its parts joined as the library decoded them;
//! one that interpolates has the unknown value of an interpolated string. A bytes `Constant` is no string, and the format spec of an
//! interpolation is part of its f-string. The name `__import__(..)` or `importlib.import_module(..)` loads is an import specifier.

use crate::domain::model_view::interface::BuildModel as _;
use crate::domain::model_view::types::ModelPart;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `string-literal` rows of one Python file from its syntax tree.
pub(crate) struct StringLiteralItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> StringLiteralItem<I, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: crate::domain::literal_facts::interface::WriteLiteralFacts>
    crate::domain::model_view::interface::PythonFill<I> for StringLiteralItem<I, W>
{
    type Relation = ryo_language::StringLiteral;
    ryo_language::fills! {
        bound StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
        ) {
            file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            self.writer.string_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words, rows);
        }
    }
}
