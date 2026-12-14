//! The `comment` relation of the language: every comment, with its text between `/*` and `*/` as the library read it.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::CssFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Comment, CommentRow, Flag, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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

impl<I, R> FillItem for CommentItem<I, R>
where
    I: Instruments,
    R: FileViewServicePort<I>,
{
    type Instruments = I;
    type Relation = Comment;
    type File<'a> = CssFile<'a, I>;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Extra(Extra::Comment))) {
                let Some(text) = self.view.decoded(&syntax, id) else {
                    continue;
                };
                rows.write(CommentRow {
                    id: self.view.node_cell(&syntax, id),
                    text: self.view.word(words, text),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
