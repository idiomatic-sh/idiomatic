//! The `string_literal` relation of the language: every string-token, as the library decoded it (its quotes and escapes resolved),
//! owned by the declaration or rule it is written in. A url-token is no string: `reference` reads the path it points at. The string
//! an `@import` names its stylesheet by is an import specifier.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::CssWalk;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_targets::interface::WalkedTargets as _;
use crate::domain::walked_targets::service::WalkedTargetsService;
use ryo_language::{StringLiteral, StringLiteralRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct StringLiteralItem;

ryo_language::fills! {
    StringLiteralItem => StringLiteral, walk(CssWalk) |file, words, rows| {
        let syntax = file.syntax;
        for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::String))) {
            let Some(value) = FileViewService.decoded(&syntax, id) else {
                continue;
            };
            rows.write(StringLiteralRow {
                occurrence: FileViewService.node_cell(&syntax, id),
                owner: FileViewService.node_cell(&syntax, WalkedTargetsService.owner(&syntax, id)),
                value: FileViewService.word(words, value),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, id),
                import: WalkedTargetsService.specifier(&syntax, id),
            });
        }
    }
}
