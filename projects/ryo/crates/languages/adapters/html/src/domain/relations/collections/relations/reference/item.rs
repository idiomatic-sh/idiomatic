//! The `reference` relation, read from the HTML DOM: every URL-valued attribute, with what it points at resolved to a path of the run
//! as a link is (`href="../guide.html#setup"` in `docs/a.html` points at `guide.html#setup`).

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Reference;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `reference` relation is registered on.
pub(super) struct ReferenceItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    values: V,
}

impl<I, V> ReferenceItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, values: V) -> Self {
        Self {
            instruments,
            values,
        }
    }
}

impl<I, V> FillItem for ReferenceItem<I, V>
where
    I: Instruments,
    V: WalkedValuesServicePort<I> + 'static,
{
    type Instruments = I;
    type Relation = Reference;
    type File<'a> = HtmlFile<'a>;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            for row in self.values.reference_rows(file, words){rows.write(row);}
        }
    }
}
