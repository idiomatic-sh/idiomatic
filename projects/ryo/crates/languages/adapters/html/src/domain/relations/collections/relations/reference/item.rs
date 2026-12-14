//! The `reference` relation, read from the HTML DOM: every URL-valued attribute, with what it points at resolved to a path of the run
//! as a link is (`href="../guide.html#setup"` in `docs/a.html` points at `guide.html#setup`).

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Reference;

/// The item the engine's fill of the `reference` relation is registered on.
pub(super) struct ReferenceItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ReferenceItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    ReferenceItem<I> => Reference, file<'f>(HtmlFile<'f, I>) |file, words, rows, kit| {
        WalkedValuesService::new(kit).reference_rows(file, words, rows);
    }
}
