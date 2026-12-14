//! The `prose` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Prose;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `prose` relation is registered on.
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
    type File<'a> = HtmlFile<'a, I>;

    ryo_language::fills! {
        method ProseItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            WalkedValuesService::new(kit).prose_rows(file, words, rows);
        }
    }
}
