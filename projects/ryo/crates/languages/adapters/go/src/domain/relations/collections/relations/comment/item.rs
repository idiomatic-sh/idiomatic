//! The `comment` relation of the language: every comment, line or general, with its text without the delimiters, and whether `go/doc`
//! reads it as documentation.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::go_names::interface::GoNames;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::FillItem;
use ryo_language::{Comment, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `comment` relation to, which reads its rows from a file's tree.
pub(super) struct CommentItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> CommentItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: GoNames + Send + Sync + 'static> FillItem
    for CommentItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Comment;
    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::CommentRow>,
        ) {
            /// One row of the relation.
            type Row = <Comment as RelationsItem>::Row;
            let tree = file.tree;
            let words = FileViewService.words(words, file.scratch);
            for &at in tree.table.ids_of_kind(kind_bits(Kind::Token(Token::Comment))) {
                rows.write(Row {
                    id: node_cell(&tree, at),
                    text: self.reader.comment_text(&tree, &words, at),
                    file: tree.file,
                    span: span_of(&tree, at),
                    doc: self.reader.documentation(&tree, at),
                });
            }
        }
    }
}
