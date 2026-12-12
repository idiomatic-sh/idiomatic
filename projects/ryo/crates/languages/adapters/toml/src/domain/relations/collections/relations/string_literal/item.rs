//! The `string_literal` relation of the language: every string value, as the library decoded it, in its place. A quoted key is a key,
//! not a string literal: `entry` reads it. A string whose escapes the library refuses has no value, and the relation says so.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TomlWalk;
use crate::domain::model::types::Stringness;
use crate::domain::relations::constants::UNDECODED;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{
    Flag, Missing, NameText, ReportText, StringLiteral, StringLiteralRow, TreeRead as _,
};

/// The filler of the `string_literal` relation, which reads its rows from a file's tree.
pub(crate) struct StringLiteralItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, walk(TomlWalk<(), I>) |file, words, rows| {
        let syntax = file.syntax;
        for kind in [
            Token::BasicString,
            Token::LiteralString,
            Token::MlBasicString,
            Token::MlLiteralString,
        ] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(kind))) {
                if WalkedValuesService.stringness(&syntax, id) != Stringness::Value {
                    continue;
                }
                match FileViewService.decoded(&syntax, id) {
                    Some(value) => rows.write(StringLiteralRow {
                        occurrence: FileViewService.node_cell(&syntax, id),
                        owner: FileViewService.node_cell(&syntax, FileViewService.parent(&syntax, id)),
                        value: FileViewService.word(words, NameText::from(value.0)),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                        import: Flag::Lowered,
                    }),
                    None => rows.partial(ReportText::from(UNDECODED), Missing::Any),
                }
            }
        }
    }
}
