//! Emit parser-normalized spelling without changing lossless source tokens.
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::WriteNode as _;

/// Python lexical identifier occurrences.
pub(crate) struct IdentifierItem<I, G> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
}

impl<I, G> IdentifierItem<I, G> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, nodes: G) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: ryo_language::Instruments, G: crate::domain::node::interface::NodeServicePort>
    crate::domain::model_view::interface::PythonFill<I> for IdentifierItem<I, G>
{
    type Relation = ryo_language::Identifier;
    ryo_language::fills! {
        bound IdentifierItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::IdentifierRow>,
        ) {
            self.nodes.writer(kit).identifier_rows(&file.syntax, words, rows);
        }
    }
}
