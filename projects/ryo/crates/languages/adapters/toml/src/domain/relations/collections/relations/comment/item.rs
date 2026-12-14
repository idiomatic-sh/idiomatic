//! The `comment` relation of the language: every comment, with its text after the `#`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, TomlFile};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Comment, CommentRow, Flag, NameText, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The filler of the `comment` relation, which reads its rows from a file's tree.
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
    type File<'a> = TomlFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::Comment))) {
                // The comment's text is what follows its `#`.
                let text = FileViewService.written(&syntax, id).0.get(1..).unwrap_or_default();
                rows.write(CommentRow {
                    id: FileViewService.node_cell(&syntax, id),
                    text: FileViewService.word(words, NameText::from(text)),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
