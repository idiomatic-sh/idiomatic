//! The `mapping` relation of the language: every mapping of a `go.mod`, once: the file, which holds the `require` lines of its own,
//! and each `require` block. A go source is no keyed document and writes no mapping.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::module_lines::interface::ModuleLinesServicePort;
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::Integer;
use ryo_language::Mapping;
use ryo_language::RelationsItem;
/// The reader the `parse` contract hands the `mapping` relation to, which reads its rows from a file's tree.
pub(super) struct MappingItem<I, L, R> {
    /// Reader selected for the file worker.
    lines: L,
    /// Project row node identities through the worker.
    reader: R,
    /// Worker recorder.
    instruments: I,
}
impl<L, I, R> MappingItem<I, L, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, lines: L, reader: R) -> Self {
        Self {
            lines,
            reader,
            instruments,
        }
    }
}

ryo_language::fills! {
    MappingItem<I,L:ModuleLinesServicePort,R:GoNamesServicePort> => Mapping, file<'f>(GoFile<'f>) |file, _words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Mapping as RelationsItem>::Row;
            let tree = file.tree;
            for wanted in [Kind::Extra(Extra::ModFile), Kind::Extra(Extra::ModLineBlock)] {
                for &at in &tree.table[kind_bits(wanted)] {
                    let crate::domain::module_lines::types::FoundModuleMapping::Present(mapping) =
                        owner.lines.mapping_of(&tree, at)
                    else {
                        continue;
                    };
                    rows.write(Row {
                        id: owner.reader.node(&tree, at),
                        kind: mapping.kind,
                        ordinal: Integer::from(0),
                        owner: owner.reader.node(&tree, mapping.owner),
                        file: tree.file,
                    });
                }
            }
    }
}
