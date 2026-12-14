//! The `sequence_element` relation of the language: every value of an array, and every member of an array of tables, in its place:
//! the two spellings of a sequence give the same rows.

use crate::domain::file_view::types::{FileViews, TomlFile};
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_documents::service::WalkedDocumentsService;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::SequenceElement;

/// The filler of the `sequence_element` relation, which reads its rows from a file's tree.
pub(super) struct SequenceElementItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> SequenceElementItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    SequenceElementItem<I> => SequenceElement, file<'f>(TomlFile<'f, FileViews<I>, I>) |file, words, rows, kit| {
        let document = WalkedDocumentsService.modelled(file);
        WalkedValuesService::new(kit).sequence_element_rows(document, words, rows);
    }
}
