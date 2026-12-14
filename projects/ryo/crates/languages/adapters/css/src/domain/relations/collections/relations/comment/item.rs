//! The `comment` relation of the language: every comment, with its text between `/*` and `*/` as the library read it.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::CssFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Comment, CommentRow, Flag, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct CommentItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> CommentItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    CommentItem<I> => Comment, file<'f>(CssFile<'f, I>) |file, words, rows| {
        let syntax = file.syntax;
        for &id in syntax.table.ids_of_kind(kind_bits(Kind::Extra(Extra::Comment))) {
            let Some(text) = FileViewService.decoded(&syntax, id) else {
                continue;
            };
            rows.write(CommentRow {
                id: FileViewService.node_cell(&syntax, id),
                text: FileViewService.word(words, text),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, id),
                doc: Flag::Lowered,
            });
        }
    }
}
