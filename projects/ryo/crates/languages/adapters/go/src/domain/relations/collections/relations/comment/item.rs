//! The `comment` relation of the language: every comment, line or general, with its text without the delimiters, and whether `go/doc`
//! reads it as documentation.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Comment, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `comment` relation to, which reads its rows from a file's tree.
pub(crate) struct CommentItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    CommentItem<I> => Comment, file('f, GoFile<'f, I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <Comment as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Token(Token::Comment))) {
            rows.write(Row {
                id: node_cell(&tree, at),
                text: GoNamesService.comment_text(&tree, &words, at),
                file: tree.file,
                span: span_of(&tree, at),
                doc: GoNamesService.documentation(&tree, at),
            });
        }
    }
}
