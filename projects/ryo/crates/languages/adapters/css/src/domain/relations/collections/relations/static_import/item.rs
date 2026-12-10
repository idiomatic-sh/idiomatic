//! The `static_import` relation of the language: every `@import`, by the path of the run it imports (the adapter resolves the url the
//! library decoded against the stylesheet's own path). An `@import` brings in every rule of the stylesheet it names and binds no name
//! it could list: its binding is the unknown value of that.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::CssWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_targets::interface::WalkedTargets as _;
use crate::domain::walked_targets::service::WalkedTargetsService;
use ryo_language::{
    StaticImport, StaticImportRow, Terms as _, TermsService, TreeRead as _, UnknownReason,
    unknown_reason_from_le_bytes,
};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct StaticImportItem;

/// The number of `imports-every-rule` in the language's list of reasons, `UNKNOWN_REASONS`.
const EVERY_RULE: UnknownReason = unknown_reason_from_le_bytes(48_u8.to_le_bytes());

ryo_language::fills! {
    StaticImportItem => StaticImport, walk(CssWalk) |file, words, rows| {
        let syntax = file.syntax;
        for &at in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::AtRule))) {
            let Some(token) = WalkedTargetsService.import_token(&syntax, at) else {
                continue;
            };
            let Some(target) = FileViewService.decoded(&syntax, token) else {
                continue;
            };
            rows.write(StaticImportRow {
                occurrence: FileViewService.node_cell(&syntax, at),
                owner: FileViewService.node_cell(&syntax, WalkedTargetsService.owner(&syntax, at)),
                binding: TermsService.unknown_symbol(EVERY_RULE),
                target: FileViewService.word(words, target),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, at),
            });
        }
    }
}
