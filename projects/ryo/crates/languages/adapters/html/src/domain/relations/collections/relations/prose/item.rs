//! The `prose` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Prose;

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

ryo_language::fills! {
    ProseItem<I, V: WalkedValuesServicePort<I>> => Prose,
    file<'f>(HtmlFile<'f>) |file, words, rows, _kit, owner| {
        for row in owner.values.prose_rows(file, words) {
            rows.write(row);
        }

    }
}
