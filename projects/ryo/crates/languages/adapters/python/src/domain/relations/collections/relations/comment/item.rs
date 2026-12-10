//! The `comment` relation of the language: every comment, with its text after the `#`. None is documentation: Python documents with
//! a docstring, a string the language reads as `__doc__`, which is a `string_literal` row and no comment.

use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::layout_facts::service::LayoutFactsService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::layout_facts::types::TokenAt;

use crate::domain::tokens::types::Token as Lexed;

/// Reads the `comment` rows of one Python file from its syntax tree.
pub(crate) struct CommentItem;

// The engine fills `comment` from the walked file: every row of the file, once.
ryo_language::fills! {
    CommentItem => ryo_language::Comment, walk(PythonWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Comment as ryo_language::RelationsItem>::Row;
        for TokenAt { id, token } in LayoutFactsService.tokens(&file.syntax) {
            if token != Lexed::Comment {
                continue;
            }
            // The comment's text is what follows its `#`.
            let text = <&str>::from(NodeService.written(&file.syntax, id)).get(1..).unwrap_or_default();
            rows.write(Row {
                id: NodeService.node_cell(&file.syntax, id),
                text: NodeService.word(words, ryo_language::NameText::from(text)),
                file: file.syntax.file,
                span: NodeService.span_at(&file.syntax, id),
                doc: ryo_language::Flag::Lowered,
            });
        }
    }
}
