//! The `sequence_element` relation of the language: every value of an array, and every member of an array of tables, in its place:
//! the two spellings of a sequence give the same rows.

use crate::domain::file_view::types::TomlFile;
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::SequenceElement;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The filler of the `sequence_element` relation, which reads its rows from a file's tree.
pub(super) struct SequenceElementItem<I, D, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Selected by the provider.
    values: W,
    /// Selected by the provider.
    walked: D,
}

impl<I, D, W> SequenceElementItem<I, D, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, values: W, walked: D) -> Self {
        Self {
            instruments,
            values,
            walked,
        }
    }
}

impl<I, D, W> FillItem for SequenceElementItem<I, D, W>
where
    I: Instruments,
    W: WalkedValuesServicePort<I>,
    D: WalkedDocumentsServicePort<I>,
{
    type Instruments = I;
    type Relation = SequenceElement;
    type File<'a> = TomlFile<'a>;

    ryo_language::fills! {
        method SequenceElementItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let document = self.walked.modelled(file);
            for entry in self.values.sequence_element_rows(document, words) {
                rows.write(entry);
            }
        }
    }
}
