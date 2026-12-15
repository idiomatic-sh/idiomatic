//! The `scope` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Scope;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `scope` relation is registered on.
pub(super) struct ScopeItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    values: V,
}

impl<I, V> ScopeItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, values: V) -> Self {
        Self {
            instruments,
            values,
        }
    }
}

impl<I, V> FillItem for ScopeItem<I, V>
where
    I: Instruments,
    V: WalkedValuesServicePort<I> + 'static,
{
    type Instruments = I;
    type Relation = Scope;
    type File<'a> = HtmlFile<'a>;

    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            for row in self.values.scope_rows(file){rows.write(row);}
        }
    }
}
