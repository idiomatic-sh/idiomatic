//! The `scope` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Scope;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `scope` relation is registered on.
pub(super) struct ScopeItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ScopeItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for ScopeItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Scope;
    type File<'a> = HtmlFile<'a, I>;

    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            WalkedValuesService::new(kit).scope_rows(file, rows);
        }
    }
}
