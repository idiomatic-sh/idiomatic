//! The `comment` relation of the language: every HTML comment, a block of its own or in a line of text, with its text between
//! `<!--` and `-->`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{COMMENT_CLOSE, COMMENT_OPEN};
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::Comment;
use ryo_language::CommentRow;
use ryo_language::Flag;
use ryo_language::NameText;

/// The item the engine's fill of the relation is registered on.
pub(super) struct CommentItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
}

impl<I, V> CommentItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

ryo_language::fills! {
    CommentItem<I, V: FileViewServicePort<Instruments = I>> => Comment,
    file<'f>(MarkdownFile<'f>) |file, words, rows, _kit, owner| {
            let syntax = file.syntax;
            for &id in &syntax.table[kind_bits(Kind::Node(Node::Html))] {
                let text = <&str>::from(owner.view.written(&syntax, id)).trim_start();
                if !text.starts_with(COMMENT_OPEN) {
                    continue;
                }
                let inner = text.get(COMMENT_OPEN.len()..).unwrap_or_default();
                let inner = inner.split(COMMENT_CLOSE).next().unwrap_or_default();
                rows.write(CommentRow {
                    id: owner.view.node_cell(&syntax, id),
                    text: owner.view.word(words, NameText::from(inner)),
                    file: syntax.file,
                    span: owner.view.span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
    }
}
