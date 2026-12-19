//! The `reference` relation, read from the HTML DOM: every URL-valued attribute, with what it points at resolved to a path of the run
//! as a link is (`href="../guide.html#setup"` in `docs/a.html` points at `guide.html#setup`).

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Reference;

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

ryo_language::fills! {
    ReferenceItem<I, V: WalkedValuesServicePort<I>> => Reference,
    file<'f>(HtmlFile<'f>) |file, words, rows, _kit, owner| {
        for row in owner.values.reference_rows(file, words) {
            rows.write(row);
        }

    }
}
