//! The `comment` relation of the language: every comment, with its text after the `#`. None is documentation: Python documents with
//! a docstring, a string the language reads as `__doc__`, which is a `string_literal` row and no comment.
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::token_links::types::TokenAt;
use crate::domain::tokens::types::Token as Lexed;
use ryo_language::Comment;

/// Reads the `comment` rows of one Python file from its syntax tree.
pub(super) struct CommentItem<I, G, A, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker layout projection.
    layout: A,
}

impl<Voc: NameBatchServicePort, I, G, A> CommentItem<I, G, A, Voc> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G, layout: A) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
            layout,
        }
    }
}

ryo_language::fills! {
    CommentItem<I, G: NodeServicePort, A: LayoutFactsServicePort, Voc: NameBatchServicePort> => Comment, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Comment as ryo_language::RelationsItem>::Row;
            for TokenAt { id, token } in owner.layout.tokens(&file.syntax) {
                if token != Lexed::Comment {
                    continue;
                }
                // The comment's text is what follows its `#`.
                let text = <&str>::from(owner.nodes.written(&file.syntax, id)).get(1..).unwrap_or_default();
                rows.write(Row {
                    id: owner.nodes.node_cell(&file.syntax, id),
                    text: owner.spelling.word(words, ryo_language::NameText::from(text)),
                    file: file.syntax.file,
                    span: owner.nodes.span_at(&file.syntax, id),
                    doc: ryo_language::Flag::Lowered,
                });
            }
        }
}
