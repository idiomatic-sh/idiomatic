//! The `string_literal` relation of the language: every string value, as the library decoded it, in its place. A quoted key is a key,
//! not a string literal: `entry` reads it. A string whose escapes the library refuses has no value, and the relation says so.

use crate::domain::file_view::types::{FileViews, TomlFile};
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::StringLiteral;

/// The filler of the `string_literal` relation, which reads its rows from a file's tree.
pub(crate) struct StringLiteralItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, file('f, TomlFile<'f, FileViews<I>, I>) |file, words, rows, kit| {
        WalkedValuesService::new(kit).string_literal_rows(file.syntax, words, rows);
    }
}
