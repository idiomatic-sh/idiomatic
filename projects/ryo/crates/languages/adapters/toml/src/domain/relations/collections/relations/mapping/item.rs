//! The `mapping` relation of the language: every logical table of a document, once, by the element that first opens it: the root
//! for the document's own table, a header, an array table member, an inline table, or the part of a key that implies it.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ModelledFile, TomlFile};
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use ryo_language::Mapping;
use ryo_language::MappingRow;

/// The filler of the `mapping` relation, which reads its rows from a file's tree.
pub(super) struct MappingItem<I, V, D> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Selected by the provider.
    walked: D,
    /// Selected by the provider.
    view: V,
}

impl<I, V, D> MappingItem<I, V, D> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, walked: D, view: V) -> Self {
        Self {
            instruments,
            walked,
            view,
        }
    }
}

ryo_language::fills! {
    MappingItem<I, V: FileViewServicePort<Instruments = I>, D: WalkedDocumentsServicePort<I>> => Mapping,
    file<'f>(TomlFile<'f>) |file, _words, rows, _kit, owner| {
        let ModelledFile { model, syntax } = owner.walked.modelled(file);
        for fact in &model.mappings {
            rows.write(MappingRow {
                id: owner.view.node_cell(&syntax, fact.id),
                kind: fact.kind,
                ordinal: fact.ordinal,
                owner: owner.view.node_cell(&syntax, fact.owner),
                file: syntax.file,
            });
        }
    }
}
