//! The `comment` relation of the language: every comment, with its text after the `#`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::TomlFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Comment, CommentRow, Flag, NameText, TreeRead as _};

/// The filler of the `comment` relation, which reads its rows from a file's tree.
pub(crate) struct CommentItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    CommentItem<I> => Comment, file('f, TomlFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let view = readers.view();
        let syntax = file.syntax;
        for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::Comment))) {
            // The comment's text is what follows its `#`.
            let text = view.written(&syntax, id).0.get(1..).unwrap_or_default();
            rows.write(CommentRow {
                id: view.node_cell(&syntax, id),
                text: view.word(words, NameText::from(text)),
                file: syntax.file,
                span: view.span_at(&syntax, id),
                doc: Flag::Lowered,
            });
        }
    }
}
