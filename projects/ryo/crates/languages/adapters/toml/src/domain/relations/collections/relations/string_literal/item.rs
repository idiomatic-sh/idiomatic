//! The `string_literal` relation of the language: every string value, as the library decoded it, in its place. A quoted key is a key,
//! not a string literal: `entry` reads it. A string whose escapes the library refuses has no value, and the relation says so.

use crate::domain::file_view::types::TomlFile;
use crate::domain::walked_values::constants::UNDECODED;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use crate::domain::walked_values::types::StringLiteralCandidate;
use ryo_language::Missing;
use ryo_language::ReportText;
use ryo_language::StringLiteral;

/// The filler of the `string_literal` relation, which reads its rows from a file's tree.
pub(super) struct StringLiteralItem<I, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Selected by the provider.
    values: W,
}

impl<I, W> StringLiteralItem<I, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, values: W) -> Self {
        Self {
            instruments,
            values,
        }
    }
}

ryo_language::fills! {
    StringLiteralItem<I, W: WalkedValuesServicePort<I>> => StringLiteral,
    file<'f>(TomlFile<'f>) |file, words, rows, _kit, owner| {
        for entry in owner.values.string_literal_rows(file.syntax, words) {
            match entry {
                StringLiteralCandidate::Row(row) => rows.write(row),
                StringLiteralCandidate::Undecoded => {
                    rows.partial(ReportText::from(UNDECODED), Missing::Any);
                }
            }
        }
    }
}
