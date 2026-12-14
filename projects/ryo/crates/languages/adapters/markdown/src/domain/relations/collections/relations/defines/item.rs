//! The `defines` relation of the language: a heading is a section, the definition of a link reference or of a footnote is a label, and
//! so is an anchor raw HTML gives. A section is named by its title, and held by the section around it.

use crate::domain::file_view::types::{FileViews, MarkdownFile};
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::Defines;

/// The item the engine's fill of the relation is registered on.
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
    DefinesItem<I> => Defines, file<'f>(MarkdownFile<'f, FileViews<I>, I>) |file, words, rows, kit| {
        let document = WalkedModelService.sectioned(file);
        WalkedProseService::new(kit).defines_rows(document, words, rows);
    }
}
