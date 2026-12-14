//! The `comment` relation of the language: every comment, with its text after the `#`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Comment, CommentRow, Flag, NameText, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The filler of the `comment` relation, which reads its rows from a file's tree.
pub(super) struct CommentItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Selected by the provider.
    view: V,
}

impl<I, V> CommentItem<I, V> {
    /// Bind the collaborators selected by the provider.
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
    type File<'a> = TomlFile<'a, I>;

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
                let text = self.view.written(&syntax, id).0.get(1..).unwrap_or_default();
                rows.write(CommentRow {
                    id: self.view.node_cell(&syntax, id),
                    text: self.view.word(words, NameText::from(text)),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
