//! The `entry` relation of the language: every key of a document, with what its value is. A key is written once, where it first
//! opens its mapping or where it is the last part of a key-value: a header or a dotted key that says a key again writes no second
//! entry, and the restated key stays in `syntax_tree` as written. A key-value whose value TOML cannot read keeps its entry, and the
//! relation says the value is read in part.

use crate::domain::file_view::types::TomlFile;
use crate::domain::model::types::Readability;
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use crate::domain::walked_values::constants::UNREADABLE_VALUE;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Entry;
use ryo_language::Missing;
use ryo_language::ReportText;

/// The filler of the `entry` relation, which reads its rows from a file's tree.
pub(super) struct EntryItem<I, D, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Selected by the provider.
    values: W,
    /// Selected by the provider.
    walked: D,
}

impl<I, D, W> EntryItem<I, D, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, values: W, walked: D) -> Self {
        Self {
            instruments,
            values,
            walked,
        }
    }
}

ryo_language::fills! {
    EntryItem<I, D: WalkedDocumentsServicePort<I>, W: WalkedValuesServicePort<I>> => Entry,
    file<'f>(TomlFile<'f>) |file, words, rows, _kit, owner| {
        let document = owner.walked.modelled(file);
        for entry in owner.values.entry_rows(document, words) {
            if entry.readability == Readability::Unreadable {
                rows.partial(ReportText::from(UNREADABLE_VALUE), Missing::Any);
            }
            rows.write(entry.row);
        }
    }
}
