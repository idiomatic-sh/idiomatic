//! The `prose` relation of the language: the text a reader reads, in runs: a paragraph, the title of a heading, a cell of a table, and
//! the text an item of a list holds itself. Its markup is joined, its code, math and raw HTML are masked.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::Prose;

/// The item the engine's fill of the relation is registered on.
pub(super) struct ProseItem<I, M, P> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound model operations.
    model: M,
    /// Worker-bound prose operations.
    prose: P,
}

impl<I, M, P> ProseItem<I, M, P> {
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
    ProseItem<I, M: WalkedModelServicePort<I>,    P: WalkedProseServicePort<I>> => Prose,
    file<'f>(MarkdownFile<'f>) |file, words, rows, _kit, owner| {
            let document = owner.model.sectioned(file);
            for row in owner.prose.prose_rows(document, words) {
                rows.write(row);
            }
    }
}
