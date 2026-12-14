//! TypeScript comment rows from its standard syntax tree.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax::service::documentation_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `comment` rows of one TypeScript file from its syntax tree.
pub(super) struct CommentItem<I, V, N> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, V, N> CommentItem<I, V, N> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, names: N) -> Self {
        Self {
            instruments,
            views,
            names,
        }
    }
}

// The engine fills `comment` from the walked file: every row of the file, once.
impl<I, V, N> FillItem for CommentItem<I, V, N>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Comment;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Comment as RelationsItem>::Row;
            for at in self.views.of_kinds(
                file,
                &[
                    Kind::Token(Token::Line),
                    Kind::Token(Token::Block),
                    Kind::Extra(Extra::Hashbang),
                ],
            ) {
                let raw = self.views.written(file, at);
                rows.write(Row {
                    id: self.views.node_cell(file, at),
                    text: self.views.word(words, self.names.comment_content(raw)),
                    file: file.file,
                    span: self.views.span_at(file, at),
                    doc: documentation_of(raw),
                });
            }
        }
    }
}
