//! The `scope` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Scope;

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

ryo_language::fills! {
    ScopeItem<I> => Scope, file<'f>(HtmlFile<'f, I>) |file, _words, rows, kit| {
        WalkedValuesService::new(kit).scope_rows(file, rows);
    }
}
