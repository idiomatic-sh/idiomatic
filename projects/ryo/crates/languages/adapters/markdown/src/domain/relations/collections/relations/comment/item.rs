//! The `comment` relation of the language: every HTML comment, a block of its own or in a line of text, with its text between
//! `<!--` and `-->`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{COMMENT_CLOSE, COMMENT_OPEN};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Comment, CommentRow, Flag, NameText, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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

impl<I, V> FillItem for CommentItem<I, V>
where
    I: Instruments,
    V: FileViewServicePort<I>,
{
    type Instruments = I;
    type Relation = Comment;
    type File<'a> = MarkdownFile<'a, I>;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Html))) {
                let text = <&str>::from(self.view.written(&syntax, id)).trim_start();
                if !text.starts_with(COMMENT_OPEN) {
                    continue;
                }
                let inner = text.get(COMMENT_OPEN.len()..).unwrap_or_default();
                let inner = inner.split(COMMENT_CLOSE).next().unwrap_or_default();
                rows.write(CommentRow {
                    id: self.view.node_cell(&syntax, id),
                    text: self.view.word(words, NameText::from(inner)),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
