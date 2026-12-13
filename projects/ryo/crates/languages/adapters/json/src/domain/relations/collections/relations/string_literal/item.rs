//! The `string_literal` relation of the language: every string value, as the library decoded it,
//! in its place. The name of a member is a key, not a string literal: `entry` reads it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{ElementText, JsonFile};
use crate::domain::relations::constants::UNDECODED;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::{Flag, Missing, RelationsItem, ReportText, StringLiteral, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct StringLiteralItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, file('f, JsonFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        /// One row of the relation.
        type Row = <StringLiteral as RelationsItem>::Row;
        let syntax = file.syntax;
        for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::String))) {
            if readers.values().keyness(&syntax, id) != Keyness::Other {
                continue;
            }
            match readers.view().decoded(&syntax, id) {
                Some(value) => rows.write(Row {
                    occurrence: readers.view().node_cell(&syntax, id),
                    owner: readers.view().node_cell(&syntax, readers.view().parent(&syntax, id)),
                    value: readers.view().word(words, ElementText(value.0)),
                    file: syntax.file,
                    span: readers.view().span_at(&syntax, id),
                    import: Flag::Lowered,
                }),
                None => rows.partial(ReportText::from(UNDECODED), Missing::Any),
            }
        }
    }
}
