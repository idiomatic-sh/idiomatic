//! The `prose` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Prose;

/// The item the engine's fill of the `prose` relation is registered on.
pub(super) struct ProseItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ProseItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    ProseItem<I> => Prose, file<'f>(HtmlFile<'f, I>) |file, words, rows, kit| {
        WalkedValuesService::new(kit).prose_rows(file, words, rows);
    }
}
