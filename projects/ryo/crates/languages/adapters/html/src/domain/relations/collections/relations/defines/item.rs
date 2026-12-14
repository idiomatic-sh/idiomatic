//! The `defines` relation, read from the HTML DOM: a sectioning element titled by a heading is a section, named by its title and held
//! by the section around it; an `id`, or the `name` of an anchor element, is a label.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Defines;

/// The item the engine's fill of the `defines` relation is registered on.
pub(super) struct DefinesItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> DefinesItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    DefinesItem<I> => Defines, file<'f>(HtmlFile<'f, I>) |file, words, rows, kit| {
        WalkedValuesService::new(kit).defines_rows(file, words, rows);
    }
}
