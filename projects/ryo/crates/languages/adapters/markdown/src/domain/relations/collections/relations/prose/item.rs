//! The `prose` relation of the language: the text a reader reads, in runs: a paragraph, the title of a heading, a cell of a table, and
//! the text an item of a list holds itself. Its markup is joined, its code, math and raw HTML are masked.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::Prose;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ProseItem<I, M, P> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound model operations.
    model: M,
    /// Worker-bound prose operations.
    prose: P,
}

impl<I, M, P> ProseItem<I, M, P> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, model: M, prose: P) -> Self {
        Self {
            instruments,
            model,
            prose,
        }
    }
}

impl<I, M, P> FillItem for ProseItem<I, M, P>
where
    I: Instruments,
    M: WalkedModelServicePort<I>,
    P: WalkedProseServicePort<I>,
{
    type Instruments = I;
    type Relation = Prose;
    type File<'a> = MarkdownFile<'a>;

    ryo_language::fills! {
        method ProseItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let document = self.model.sectioned(file);
            for row in self.prose.prose_rows(document, words) {
                rows.write(row);
            }
        }
    }
}
