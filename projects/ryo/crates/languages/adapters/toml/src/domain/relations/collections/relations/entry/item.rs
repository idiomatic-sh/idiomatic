//! The `entry` relation of the language: every key of a document, with what its value is. A key is written once, where it first
//! opens its mapping or where it is the last part of a key-value: a header or a dotted key that says a key again writes no second
//! entry, and the restated key stays in `syntax_tree` as written. A key-value whose value TOML cannot read keeps its entry, and the
//! relation says the value is read in part.

use crate::domain::file_view::types::TomlFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::Entry;

/// The filler of the `entry` relation, which reads its rows from a file's tree.
pub(crate) struct EntryItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    EntryItem<I> => Entry, file('f, TomlFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let document = readers.documents().modelled(file);
        readers.values().entry_rows(document, words, rows);
    }
}
