//! The `comment` relation of the language: every comment, line or general, with its text without the delimiters, and whether `go/doc`
//! reads it as documentation.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::relations::interface::ReadViewsNames;
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Comment, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `comment` relation to, which reads its rows from a file's tree.
pub(crate) struct CommentItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    CommentItem<I> => Comment, file('f, GoFile<'f, I>) readers(readers: ReadViewsNames) |file, words, rows| {
        /// One row of the relation.
        type Row = <Comment as RelationsItem>::Row;
        let tree = file.tree;
        let words = readers.views().words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Token(Token::Comment))) {
            rows.write(Row {
                id: readers.views().node_id(tree.file,at),
                text: readers.names().comment_text(&tree, &words, at),
                file: tree.file,
                span: tree.span_of(at),
                doc: readers.names().documentation(&tree, at),
            });
        }
    }
}
