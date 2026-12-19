//! The `mapping` relation of the language: every object, once. The object that is the whole
//! document is the file's root mapping, `standard`, anchored at the root; the value of a member
//! is `inline`, and an element of an array a `sequence-member`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Mapping;
use ryo_language::RelationsItem;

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

ryo_language::fills! {
    MappingItem<I, V: FileViewServicePort<Instruments = I>, W: WalkedValuesServicePort<I>> => Mapping,
    file<'f>(JsonFile<'f>) |file, _words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <Mapping as RelationsItem>::Row;
        let ModelledFile { model, syntax } = owner.values.modelled(file);
        for &id in &syntax.table[ryo_language::KindBits::from(Kind::Node(Node::Object))] {
            rows.write(Row {
                id: owner.view.node_cell(&syntax, owner.values.mapping_id(&syntax, id)),
                kind: owner.values.mapping_kind(&syntax, id),
                ordinal: owner.values.mapping_ordinal(&syntax, model, id),
                owner: owner.view.node_cell(&syntax, owner.values.holder(&syntax, id)),
                file: syntax.file,
            });
        }
    }
}
