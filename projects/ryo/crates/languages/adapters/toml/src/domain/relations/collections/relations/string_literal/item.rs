//! The `string_literal` relation of the language: every string value, as the library decoded it, in its place. A quoted key is a key,
//! not a string literal: `entry` reads it. A string whose escapes the library refuses has no value, and the relation says so.

use crate::domain::file_view::types::TomlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::StringLiteral;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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

impl<I, W> FillItem for StringLiteralItem<I, W>
where
    I: Instruments,
    W: WalkedValuesServicePort<I>,
{
    type Instruments = I;
    type Relation = StringLiteral;
    type File<'a> = TomlFile<'a, I>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.values.string_literal_rows(file.syntax, words, rows);
        }
    }
}
