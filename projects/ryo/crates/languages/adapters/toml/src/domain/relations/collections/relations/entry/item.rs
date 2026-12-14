//! The `entry` relation of the language: every key of a document, with what its value is. A key is written once, where it first
//! opens its mapping or where it is the last part of a key-value: a header or a dotted key that says a key again writes no second
//! entry, and the restated key stays in `syntax_tree` as written. A key-value whose value TOML cannot read keeps its entry, and the
//! relation says the value is read in part.

use crate::domain::file_view::types::{FileViews, TomlFile};
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_documents::service::WalkedDocumentsService;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Entry;

/// The filler of the `entry` relation, which reads its rows from a file's tree.
pub(super) struct EntryItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> EntryItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    EntryItem<I> => Entry, file<'f>(TomlFile<'f, FileViews<I>, I>) |file, words, rows, kit| {
        let document = WalkedDocumentsService.modelled(file);
        WalkedValuesService::new(kit).entry_rows(document, words, rows);
    }
}
