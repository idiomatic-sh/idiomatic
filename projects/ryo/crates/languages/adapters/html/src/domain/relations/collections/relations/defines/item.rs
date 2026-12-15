//! The `defines` relation, read from the HTML DOM: a sectioning element titled by a heading is a section, named by its title and held
//! by the section around it; an `id`, or the `name` of an anchor element, is a label.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Defines;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `defines` relation is registered on.
pub(super) struct DefinesItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    values: V,
}

impl<I, V> DefinesItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, values: V) -> Self {
        Self {
            instruments,
            values,
        }
    }
}

impl<I, V> FillItem for DefinesItem<I, V>
where
    I: Instruments,
    V: WalkedValuesServicePort<I> + 'static,
{
    type Instruments = I;
    type Relation = Defines;
    type File<'a> = HtmlFile<'a>;

    ryo_language::fills! {
        method DefinesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            for row in self.values.defines_rows(file, words){rows.write(row);}
        }
    }
}
