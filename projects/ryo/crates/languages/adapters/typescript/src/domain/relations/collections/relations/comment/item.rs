//! TypeScript comment rows from its standard syntax tree.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::relations::interface::CommentReaders;
use crate::domain::syntax::interface::SyntaxFlags as _;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Reads the `comment` rows of one TypeScript file from its syntax tree.
pub(crate) struct CommentItem<I>(core::marker::PhantomData<I>);

// The engine fills `comment` from the walked file: every row of the file, once.
ryo_language::fills! {
    CommentItem<I> => ryo_language::Comment, file('f, TypeScriptFile<'f, I>)
    readers(readers: CommentReaders) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Comment as ryo_language::RelationsItem>::Row;
        for at in readers.views().of_kinds(
            file,
            &[
                Kind::Token(Token::Line),
                Kind::Token(Token::Block),
                Kind::Extra(Extra::Hashbang),
            ],
        ) {
            let raw = readers.views().written(file, at);
            rows.write(Row {
                id: readers.views().node_cell(file, at),
                text: readers.views().word(words, readers.names().comment_content(raw)),
                file: file.file,
                span: readers.views().span_at(file, at),
                doc: readers.flags().documentation_of(raw),
            });
        }
    }
}
