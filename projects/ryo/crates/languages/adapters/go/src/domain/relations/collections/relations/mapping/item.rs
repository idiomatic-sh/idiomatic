//! The `mapping` relation of the language: every mapping of a `go.mod`, once: the file, which holds the `require` lines of its own,
//! and each `require` block. A go source is no keyed document and writes no mapping.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::modules::interface::Modules as _;
use crate::domain::relations::interface::ReadViewsModules;

use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Integer, Mapping, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `mapping` relation to, which reads its rows from a file's tree.
pub(crate) struct MappingItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    MappingItem<I> => Mapping, file('f, GoFile<'f, I>) readers(readers: ReadViewsModules) |file, _words, rows| {
        /// One row of the relation.
        type Row = <Mapping as RelationsItem>::Row;
        let tree = file.tree;
        for wanted in [Kind::Extra(Extra::ModFile), Kind::Extra(Extra::ModLineBlock)] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                let Some(mapping) = readers.modules().mapping_of(&tree, at) else { continue };
                rows.write(Row {
                    id: readers.views().node_id(tree.file,at),
                    kind: mapping.kind,
                    ordinal: Integer::from(0),
                    owner: readers.views().node_id(tree.file,mapping.owner),
                    file: tree.file,
                });
            }
        }
    }
}
