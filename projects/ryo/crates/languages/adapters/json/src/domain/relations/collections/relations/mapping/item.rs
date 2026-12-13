//! The `mapping` relation of the language: every object, once. The object that is the whole
//! document is the file's root mapping, `standard`, anchored at the root; the value of a member
//! is `inline`, and an element of an array a `sequence-member`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::{Mapping, RelationsItem, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct MappingItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    MappingItem<I> => Mapping, file('f, JsonFile<'f, I>) readers(readers: ReadFile) |file, _words, rows| {
        /// One row of the relation.
        type Row = <Mapping as RelationsItem>::Row;
        let ModelledFile { model, syntax } = readers.values().modelled(file);
        for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Object))) {
            rows.write(Row {
                id: readers.view().node_cell(&syntax, readers.values().mapping_id(&syntax, id)),
                kind: readers.values().mapping_kind(&syntax, id),
                ordinal: readers.values().mapping_ordinal(&syntax, model, id),
                owner: readers.view().node_cell(&syntax, readers.values().holder(&syntax, id)),
                file: syntax.file,
            });
        }
    }
}
