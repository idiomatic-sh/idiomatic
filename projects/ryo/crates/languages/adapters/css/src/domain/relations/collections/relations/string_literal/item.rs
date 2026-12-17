//! The `string_literal` relation of the language: every string-token, as the library decoded it (its quotes and escapes resolved),
//! owned by the declaration or rule it is written in. A url-token is no string: `reference` reads the path it points at. The string
//! an `@import` names its stylesheet by is an import specifier.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::StringLiteral;

/// The item the engine's fill of the relation is registered on.
pub(super) struct StringLiteralItem<I, R> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Reader selected when the worker was built.
    targets: R,
}

impl<I, R> StringLiteralItem<I, R> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, targets: R) -> Self {
        Self {
            instruments,
            targets,
        }
    }
}

ryo_language::fills! {
    StringLiteralItem<I, R: WalkedTargetsServicePort<I>> => StringLiteral,
    file<'f>(CssFile<'f>) |file, words, rows, _kit, owner| {
        for row in owner.targets.string_literal_rows(file.syntax, words) {
            rows.write(row);
        }
    }
}
