//! The `comment` relation of the language: every comment of a file read as json with comments,
//! with its text after the `//` or between the `/*` and the `*/`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, JsonFile};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Comment, Flag, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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

impl<I> FillItem for CommentItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Comment;
    type File<'a> = JsonFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method CommentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <Comment as RelationsItem>::Row;
            let syntax = file.syntax;
            for extra in [Extra::LineComment, Extra::BlockComment] {
                for &id in syntax.table.ids_of_kind(kind_bits(Kind::Extra(extra))) {
                    rows.write(Row {
                        id: FileViewService.node_cell(&syntax, id),
                        text: WalkedValuesService.comment_text(&syntax, words, id),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                        doc: Flag::Lowered,
                    });
                }
            }
        }
    }
}
