//! The `defines` relation of the language: a heading is a section, the definition of a link reference or of a footnote is a label, and
//! so is an anchor raw HTML gives. A section is named by its title, and held by the section around it.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::Defines;

/// The item the engine's fill of the relation is registered on.
pub(super) struct DefinesItem<I, M, P> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound model operations.
    model: M,
    /// Worker-bound prose operations.
    prose: P,
}

impl<I, M, P> DefinesItem<I, M, P> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, model: M, prose: P) -> Self {
        Self {
            instruments,
            model,
            prose,
        }
    }
}

ryo_language::fills! {
    DefinesItem<I, M: WalkedModelServicePort<I>,    P: WalkedProseServicePort<I>> => Defines,
    file<'f>(MarkdownFile<'f>) |file, words, rows, _kit, owner| {
            let document = owner.model.sectioned(file);
            for row in owner.prose.defines_rows(document, words) {
                rows.write(row);
            }
    }
}
