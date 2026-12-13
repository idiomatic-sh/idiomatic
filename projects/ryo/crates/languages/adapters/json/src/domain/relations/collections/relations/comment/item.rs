//! The `comment` relation of the language: every comment of a file read as json with comments,
//! with its text after the `//` or between the `/*` and the `*/`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::JsonFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::{Comment, Flag, RelationsItem, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct CommentItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    CommentItem<I> => Comment, file('f, JsonFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        /// One row of the relation.
        type Row = <Comment as RelationsItem>::Row;
        let syntax = file.syntax;
        for extra in [Extra::LineComment, Extra::BlockComment] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Extra(extra))) {
                rows.write(Row {
                    id: readers.view().node_cell(&syntax, id),
                    text: readers.values().comment_text(&syntax, words, id),
                    file: syntax.file,
                    span: readers.view().span_at(&syntax, id),
                    doc: Flag::Lowered,
                });
            }
        }
    }
}
