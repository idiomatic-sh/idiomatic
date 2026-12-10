//! The `assigns` relation of the language: the string whose value is known that `=`, `:=`, `var` or `const` binds to a name, linked to
//! the name and the string, owned by the function it is in or the file's start. Each name is paired with the value at its place.

use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::service::DefinitionsService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Assigns, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `assigns` relation to, which reads its rows from a file's tree.
pub(crate) struct AssignsItem;

ryo_language::fills! {
    AssignsItem => Assigns, walk(GoWalk) |file, _words, rows| {
        /// One row of the relation.
        type Row = <Assigns as RelationsItem>::Row;
        let tree = file.tree;
        for wanted in [Kind::Node(Node::AssignStmt), Kind::Node(Node::ValueSpec)] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                for assigned in DefinitionsService.assignments(&tree, at) {
                    rows.write(Row {
                        occurrence: node_cell(&tree, at),
                        binding: node_cell(&tree, assigned.binding),
                        value: node_cell(&tree, assigned.value),
                        owner: ScopesService.owner(&tree, at),
                        file: tree.file,
                        span: span_of(&tree, assigned.value),
                    });
                }
            }
        }
    }
}
