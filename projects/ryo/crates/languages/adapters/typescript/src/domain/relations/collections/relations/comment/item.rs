//! TypeScript comment rows from its standard syntax tree.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax::types::CommentText;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Comment;
use ryo_language::Flag;
use ryo_language::RelationsItem;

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
ryo_language::fills! {
    CommentItem<I, V: FileViewServicePort<Instruments = I>, N: NameFactsServicePort<Instruments = I>> => Comment,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <Comment as RelationsItem>::Row;
        for at in owner.views.of_kinds(
            file,
            &[
                Kind::Token(Token::Line),
                Kind::Token(Token::Block),
                Kind::Extra(Extra::Hashbang),
            ],
        ) {
            let raw = owner.views.written(file, at);
            rows.write(Row {
                id: owner.views.node_cell(file, at),
                text: owner.views.word(words, owner.names.comment_content(raw)),
                file: file.file,
                span: owner.views.span_at(file, at),
                doc: Flag::from(CommentText(raw)),
            });
        }
    }
}
