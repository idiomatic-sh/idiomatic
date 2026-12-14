//! The `mapping` relation of the language: every object, once. The object that is the whole
//! document is the file's root mapping, `standard`, anchored at the root; the value of a member
//! is `inline`, and an element of an array a `sequence-member`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Mapping, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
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
    type File<'a> = JsonFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method MappingItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <Mapping as RelationsItem>::Row;
            let ModelledFile { model, syntax } = WalkedValuesService.modelled(file);
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Object))) {
                rows.write(Row {
                    id: FileViewService.node_cell(&syntax, WalkedValuesService.mapping_id(&syntax, id)),
                    kind: WalkedValuesService.mapping_kind(&syntax, id),
                    ordinal: WalkedValuesService.mapping_ordinal(&syntax, model, id),
                    owner: FileViewService.node_cell(&syntax, WalkedValuesService.holder(&syntax, id)),
                    file: syntax.file,
                });
            }
        }
    }
}
