//! The `reference` relation of the language: every `url(..)` outside an `@import` and an `@namespace`, by the path of the run it
//! points at (the adapter resolves the url the library decoded against the stylesheet's own path), owned by the declaration or rule it
//! is written in.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::CssWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_targets::interface::WalkedTargets as _;
use crate::domain::walked_targets::service::WalkedTargetsService;
use ryo_language::{Reference, ReferenceRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ReferenceItem;

ryo_language::fills! {
    ReferenceItem => Reference, walk(CssWalk) |file, words, rows| {
        let syntax = file.syntax;
        for element in [Kind::Token(Token::Url), Kind::Node(Node::Function)] {
            for &at in syntax.table.ids_of_kind(kind_bits(element)) {
                let Some(token) = WalkedTargetsService.url_token(&syntax, at) else {
                    continue;
                };
                let Some(url) = WalkedTargetsService.reference(&syntax, at) else {
                    continue;
                };
                let Some(target) = FileViewService.decoded(&syntax, token) else {
                    continue;
                };
                rows.write(ReferenceRow {
                    occurrence: FileViewService.node_cell(&syntax, url),
                    owner: FileViewService.node_cell(&syntax, WalkedTargetsService.owner(&syntax, url)),
                    target: FileViewService.word(words, target),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, url),
                });
            }
        }
    }
}
