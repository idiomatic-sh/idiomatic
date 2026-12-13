//! The `comment` relation, read from the HTML DOM.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::HtmlFile;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{Comment, CommentRow, Flag};

/// The item the engine's fill of the `comment` relation is registered on.
pub(crate) struct CommentItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    CommentItem<I> => Comment, file('f, HtmlFile<'f, I>)
    readers(readers: ReadFile) |file, words, rows| {
        let view = readers.view();
        let tree = file.tree;
        for at in view.elements(tree) {
            if view.kind(tree, at) == Kind::Node(Node::Comment) {
                rows.write(CommentRow {
                    id: view.node_cell(file.file, at),
                    text: view.word(words, view.property(tree, at, Property::Value)),
                    file: file.file,
                    span: view.span_at(tree, at),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
