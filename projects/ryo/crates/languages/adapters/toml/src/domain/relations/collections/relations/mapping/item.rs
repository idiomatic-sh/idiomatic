//! The `mapping` relation of the language: every logical table of a document, once, by the element that first opens it: the root
//! for the document's own table, a header, an array table member, an inline table, or the part of a key that implies it.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ModelledFile, TomlFile};
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Mapping, MappingRow};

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

impl<I, V, D> FillItem for MappingItem<I, V, D>
where
    I: Instruments,
    D: WalkedDocumentsServicePort<I>,
    V: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = Mapping;
    type File<'a> = TomlFile<'a>;

    ryo_language::fills! {
        method MappingItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let ModelledFile { model, syntax } = self.walked.modelled(file);
            for fact in &model.mappings {
                rows.write(MappingRow {
                    id: self.view.node_cell(&syntax, fact.id),
                    kind: fact.kind,
                    ordinal: fact.ordinal,
                    owner: self.view.node_cell(&syntax, fact.owner),
                    file: syntax.file,
                });
            }
        }
    }
}
