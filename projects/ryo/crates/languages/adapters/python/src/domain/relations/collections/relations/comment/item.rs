//! The `comment` relation of the language: every comment, with its text after the `#`. None is documentation: Python documents with
//! a docstring, a string the language reads as `__doc__`, which is a `string_literal` row and no comment.

use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::node_projection::interface::{NodeRows as _, NodeWords as _};
use crate::domain::relations::types::PythonFile;

use crate::domain::token_links::types::TokenAt;

use crate::domain::tokens::types::Token as Lexed;

/// Reads the `comment` rows of one Python file from its syntax tree.
pub(crate) struct CommentItem<I>(core::marker::PhantomData<I>);

// The engine fills `comment` from the walked file: every row of the file, once.
ryo_language::fills! {
    CommentItem<I> => ryo_language::Comment, file('f, PythonFile<'f, I>) readers(readers: crate::domain::keyed_rows::interface::ReadLayout) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Comment as ryo_language::RelationsItem>::Row;
        for TokenAt { id, token } in readers.layout().tokens(&file.syntax) {
            if token != Lexed::Comment {
                continue;
            }
            // The comment's text is what follows its `#`.
            let text = <&str>::from(file.nodes.written(&file.syntax, id)).get(1..).unwrap_or_default();
            rows.write(Row {
                id: file.nodes.node_cell(&file.syntax, id),
                text: file.nodes.word(words, ryo_language::NameText::from(text)),
                file: file.syntax.file,
                span: file.nodes.span_at(&file.syntax, id),
                doc: ryo_language::Flag::Lowered,
            });
        }
    }
}
