//! The `comment` relation, read from the HTML DOM.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::Comment;
use ryo_language::CommentRow;
use ryo_language::Flag;

/// The item the engine's fill of the `comment` relation is registered on.
pub(super) struct CommentItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    view: V,
}

impl<I, V> CommentItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

ryo_language::fills! {
    CommentItem<I, V: FileViewServicePort<I>> => Comment,
    file<'f>(HtmlFile<'f>) |file, words, rows, _kit, owner| {
        let tree = file.tree;
        for at in owner.view.elements(tree) {
            if owner.view.kind(tree, at) == Kind::Node(Node::Comment) {
                rows.write(CommentRow {
                    id: owner.view.node_cell(file.file, at),
                    text: owner.view.word(words, owner.view.property(tree, at, Property::Value)),
                    file: file.file,
                    span: owner.view.span_at(tree, at),
                    doc: Flag::Lowered,
                });
            }
        }

    }
}
