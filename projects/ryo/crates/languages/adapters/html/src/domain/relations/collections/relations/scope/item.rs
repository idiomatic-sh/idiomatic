//! The `scope` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Scope;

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

ryo_language::fills! {
    ScopeItem<I, V: WalkedValuesServicePort<I>> => Scope,
    file<'f>(HtmlFile<'f>) |file, _words, rows, _kit, owner| {
        for row in owner.values.scope_rows(file) {
            rows.write(row);
        }

    }
}
