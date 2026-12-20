//! The `comment` relation of the language: every comment, with its text between `/*` and `*/` as the library read it.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{CssFile, DecodedToken};
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::Comment;
use ryo_language::CommentRow;
use ryo_language::Flag;

/// The item the engine's fill of the relation is registered on.
pub(super) struct CommentItem<I, R> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Reader selected when the worker was built.
    view: R,
}

impl<I, R> CommentItem<I, R> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: R) -> Self {
        Self { instruments, view }
    }
}

ryo_language::fills! {
    CommentItem<I, R: FileViewServicePort<Instruments = I>> => Comment,
    file<'f>(CssFile<'f>) |file, words, rows, _kit, owner| {
        let syntax = file.syntax;
        for &id in &syntax.table[kind_bits(Kind::Extra(Extra::Comment))] {
            let DecodedToken::Recorded(text) = owner.view.decoded(&syntax, id) else {
                continue;
            };
            rows.write(CommentRow {
                id: owner.view.node_cell(&syntax, id),
                text: owner.view.word(words, text),
                file: syntax.file,
                span: owner.view.span_at(&syntax, id),
                doc: Flag::Lowered,
            });
        }
    }
}
