//! The `prose` relation of the language: the text a reader reads, in runs: a paragraph, the title of a heading, a cell of a table, and
//! the text an item of a list holds itself. Its markup is joined, its code, math and raw HTML are masked.

use crate::domain::file_view::types::{FileViews, MarkdownFile};
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::Prose;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ProseItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ProseItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for ProseItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Prose;
    type File<'a> = MarkdownFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method ProseItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let document = WalkedModelService.sectioned(file);
            WalkedProseService::new(kit).prose_rows(document, words, rows);
        }
    }
}
