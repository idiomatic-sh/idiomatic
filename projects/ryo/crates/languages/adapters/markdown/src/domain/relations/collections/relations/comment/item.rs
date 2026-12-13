//! The `comment` relation of the language: every HTML comment, a block of its own or in a line of text, with its text between
//! `<!--` and `-->`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::constants::{COMMENT_CLOSE, COMMENT_OPEN};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Comment, CommentRow, Flag, NameText, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct CommentItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    CommentItem<I> => Comment, file('f, MarkdownFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let syntax = file.syntax;
        for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Html))) {
            let text = <&str>::from(readers.view().written(&syntax, id)).trim_start();
            if !text.starts_with(COMMENT_OPEN) {
                continue;
            }
            let inner = text.get(COMMENT_OPEN.len()..).unwrap_or_default();
            let inner = inner.split(COMMENT_CLOSE).next().unwrap_or_default();
            rows.write(CommentRow {
                id: readers.view().node_cell(&syntax, id),
                text: readers.view().word(words, NameText::from(inner)),
                file: syntax.file,
                span: readers.view().span_at(&syntax, id),
                doc: Flag::Lowered,
            });
        }
    }
}
