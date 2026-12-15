//! The `mapping` relation of the language: every mapping of a `go.mod`, once: the file, which holds the `require` lines of its own,
//! and each `require` block. A go source is no keyed document and writes no mapping.

use crate::domain::extras::types::Extra;

use crate::domain::module_lines::interface::ModuleLinesServicePort;
use crate::domain::syntax::service::node_cell;
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::FillItem;
use ryo_language::{Integer, Mapping, RelationsItem};

/// The reader the `parse` contract hands the `mapping` relation to, which reads its rows from a file's tree.
pub(super) struct MappingItem<L, I> {
    /// Reader selected for the file worker.
    lines: L,
    /// Worker recorder.
    instruments: I,
}
impl<L, I> MappingItem<L, I> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, lines: L) -> Self {
        Self { lines, instruments }
    }
}

impl<L: ModuleLinesServicePort, I: ryo_language::Instruments> FillItem for MappingItem<L, I> {
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a>;
    type Relation = Mapping;
    ryo_language::fills! {
        method MappingItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::MappingRow>,
        ) {
            /// One row of the relation.
            type Row = <Mapping as RelationsItem>::Row;
            let tree = file.tree;
            for wanted in [Kind::Extra(Extra::ModFile), Kind::Extra(Extra::ModLineBlock)] {
                for &at in &tree.table[kind_bits(wanted)] {
                    let Some(mapping) = self.lines.mapping_of(&tree, at) else { continue };
                    rows.write(Row {
                        id: node_cell(&tree, at),
                        kind: mapping.kind,
                        ordinal: Integer::from(0),
                        owner: node_cell(&tree, mapping.owner),
                        file: tree.file,
                    });
                }
            }
        }
    }
}
