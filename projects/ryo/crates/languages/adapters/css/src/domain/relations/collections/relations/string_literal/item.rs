//! The `string_literal` relation of the language: every string-token, as the library decoded it (its quotes and escapes resolved),
//! owned by the declaration or rule it is written in. A url-token is no string: `reference` reads the path it points at. The string
//! an `@import` names its stylesheet by is an import specifier.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::{WalkedTargets as _, WriteTargets as _};
use crate::domain::walked_targets::service::WalkedTargetsService;
use ryo_language::StringLiteral;

/// The item the engine's fill of the relation is registered on.
pub(super) struct StringLiteralItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> StringLiteralItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, file<'f>(CssFile<'f, I>) |file, words, rows, kit| {
        WalkedTargetsService.writer(kit).string_literal_rows(file.syntax, words, rows);
    }
}
