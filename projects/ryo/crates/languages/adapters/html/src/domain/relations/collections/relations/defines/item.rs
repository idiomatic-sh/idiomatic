//! The `defines` relation, read from the HTML DOM: a sectioning element titled by a heading is a section, named by its title and held
//! by the section around it; an `id`, or the `name` of an anchor element, is a label.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Defines;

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

ryo_language::fills! {
    DefinesItem<I, V: WalkedValuesServicePort<I>> => Defines,
    file<'f>(HtmlFile<'f>) |file, words, rows, _kit, owner| {
        for row in owner.values.defines_rows(file, words) {
            rows.write(row);
        }

    }
}
