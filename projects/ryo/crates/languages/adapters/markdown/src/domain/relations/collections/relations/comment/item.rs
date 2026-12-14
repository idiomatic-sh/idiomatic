//! The `comment` relation of the language: every HTML comment, a block of its own or in a line of text, with its text between
//! `<!--` and `-->`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, MarkdownFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{COMMENT_CLOSE, COMMENT_OPEN};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Comment, CommentRow, Flag, NameText, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct CommentItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> CommentItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for CommentItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Comment;
    type File<'a> = MarkdownFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Html))) {
                let text = <&str>::from(FileViewService.written(&syntax, id)).trim_start();
                if !text.starts_with(COMMENT_OPEN) {
                    continue;
                }
                let inner = text.get(COMMENT_OPEN.len()..).unwrap_or_default();
                let inner = inner.split(COMMENT_CLOSE).next().unwrap_or_default();
                rows.write(CommentRow {
                    id: FileViewService.node_cell(&syntax, id),
                    text: FileViewService.word(words, NameText::from(inner)),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
