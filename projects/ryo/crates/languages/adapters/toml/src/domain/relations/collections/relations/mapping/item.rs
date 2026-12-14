//! The `mapping` relation of the language: every logical table of a document, once, by the element that first opens it: the root
//! for the document's own table, a header, an array table member, an inline table, or the part of a key that implies it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, ModelledFile, TomlFile};
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_documents::service::WalkedDocumentsService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Mapping, MappingRow};

/// The filler of the `mapping` relation, which reads its rows from a file's tree.
pub(super) struct MappingItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> MappingItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for MappingItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Mapping;
    type File<'a> = TomlFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method MappingItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let ModelledFile { model, syntax } = WalkedDocumentsService.modelled(file);
            for fact in &model.mappings {
                rows.write(MappingRow {
                    id: FileViewService.node_cell(&syntax, fact.id),
                    kind: fact.kind,
                    ordinal: fact.ordinal,
                    owner: FileViewService.node_cell(&syntax, fact.owner),
                    file: syntax.file,
                });
            }
        }
    }
}
