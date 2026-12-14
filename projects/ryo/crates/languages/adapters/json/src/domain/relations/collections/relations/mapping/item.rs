//! The `mapping` relation of the language: every object, once. The object that is the whole
//! document is the file's root mapping, `standard`, anchored at the root; the value of a member
//! is `inline`, and an element of an array a `sequence-member`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Mapping, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct MappingItem<I, V, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Syntax operations.
    view: V,
    /// JSON value and ordinal queries.
    values: W,
}

impl<I, V, W> MappingItem<I, V, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V, values: W) -> Self {
        Self {
            instruments,
            view,
            values,
        }
    }
}

impl<I, V, W> FillItem for MappingItem<I, V, W>
where
    I: Instruments,
    V: FileViewServicePort<I>,
    W: WalkedValuesServicePort<I>,
{
    type Instruments = I;
    type Relation = Mapping;
    type File<'a> = JsonFile<'a, I>;

    ryo_language::fills! {
        method MappingItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <Mapping as RelationsItem>::Row;
            let ModelledFile { model, syntax } = self.values.modelled(file);
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Object))) {
                rows.write(Row {
                    id: self.view.node_cell(&syntax, self.values.mapping_id(&syntax, id)),
                    kind: self.values.mapping_kind(&syntax, id),
                    ordinal: self.values.mapping_ordinal(&syntax, model, id),
                    owner: self.view.node_cell(&syntax, self.values.holder(&syntax, id)),
                    file: syntax.file,
                });
            }
        }
    }
}
