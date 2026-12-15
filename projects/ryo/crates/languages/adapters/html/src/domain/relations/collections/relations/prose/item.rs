//! The `prose` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Prose;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `prose` relation is registered on.
pub(super) struct ProseItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    values: V,
}

impl<I, V> ProseItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, values: V) -> Self {
        Self {
            instruments,
            values,
        }
    }
}

impl<I, V> FillItem for ProseItem<I, V>
where
    I: Instruments,
    V: WalkedValuesServicePort<I> + 'static,
{
    type Instruments = I;
    type Relation = Prose;
    type File<'a> = HtmlFile<'a>;

    ryo_language::fills! {
        method ProseItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            for row in self.values.prose_rows(file, words){rows.write(row);}
        }
    }
}
