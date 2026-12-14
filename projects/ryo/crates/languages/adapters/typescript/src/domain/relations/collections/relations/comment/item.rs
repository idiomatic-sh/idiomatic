//! TypeScript comment rows from its standard syntax tree.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::syntax::service::documentation_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `comment` rows of one TypeScript file from its syntax tree.
pub(super) struct CommentItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> CommentItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `comment` from the walked file: every row of the file, once.
impl<I> FillItem for CommentItem<I>
where
    I: Instruments,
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
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Token(Token::Line),
                    Kind::Token(Token::Block),
                    Kind::Extra(Extra::Hashbang),
                ],
            ) {
                let raw = FileViewService.written(file, at);
                rows.write(Row {
                    id: FileViewService.node_cell(file, at),
                    text: FileViewService.word(words, NameFactsService.comment_content(raw)),
                    file: file.file,
                    span: FileViewService.span_at(file, at),
                    doc: documentation_of(raw),
                });
            }
        }
    }
}
