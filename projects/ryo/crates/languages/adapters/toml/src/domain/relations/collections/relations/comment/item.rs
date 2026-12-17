//! The `comment` relation of the language: every comment, with its text after the `#`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlFile;
use crate::domain::syntax::types::{Kind, kind_bits};
use crate::domain::tokens::types::Token;
use ryo_language::Comment;
use ryo_language::CommentRow;
use ryo_language::Flag;
use ryo_language::NameText;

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

ryo_language::fills! {
    CommentItem<I, V: FileViewServicePort<Instruments = I>> => Comment,
    file<'f>(TomlFile<'f>) |file, words, rows, _kit, owner| {
        let syntax = file.syntax;
        for &id in &syntax.table[kind_bits(Kind::Token(Token::Comment))] {
            // The comment's text is what follows its `#`.
            let text = owner.view.written(&syntax, id).0.get(1..).unwrap_or_default();
            rows.write(CommentRow {
                id: owner.view.node_cell(&syntax, id),
                text: owner.view.word(words, NameText::from(text)),
                file: syntax.file,
                span: owner.view.span_at(&syntax, id),
                doc: Flag::Lowered,
            });
        }
    }
}
