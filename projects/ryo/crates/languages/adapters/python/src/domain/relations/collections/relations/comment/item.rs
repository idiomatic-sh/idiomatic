//! The `comment` relation of the language: every comment, with its text after the `#`. None is documentation: Python documents with
//! a docstring, a string the language reads as `__doc__`, which is a `string_literal` row and no comment.

use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::model_view::types::PythonWalk;

use crate::domain::token_links::types::TokenAt;

use crate::domain::tokens::types::Token as Lexed;

/// Reads the `comment` rows of one Python file from its syntax tree.
pub(crate) struct CommentItem<I, G> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
}

impl<I, G> CommentItem<I, G> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, nodes: G) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: ryo_language::Instruments, G: crate::domain::node::interface::NodeServicePort>
    crate::domain::model_view::interface::PythonFill<I> for CommentItem<I, G>
{
    type Relation = ryo_language::Comment;
    ryo_language::fills! {
        bound CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::CommentRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Comment as ryo_language::RelationsItem>::Row;
            for TokenAt { id, token } in file.layout.tokens(&file.syntax) {
                if token != Lexed::Comment {
                    continue;
                }
                // The comment's text is what follows its `#`.
                let text = <&str>::from(self.nodes.written(&file.syntax, id)).get(1..).unwrap_or_default();
                rows.write(Row {
                    id: self.nodes.node_cell(&file.syntax, id),
                    text: self.nodes.word(words, ryo_language::NameText::from(text)),
                    file: file.syntax.file,
                    span: self.nodes.span_at(&file.syntax, id),
                    doc: ryo_language::Flag::Lowered,
                });
            }
        }
    }
}
