//! The `scope` relation of the language: the file, and each function, method and function literal, each under the scope that
//! encloses it, the file's for the outermost; the file encloses itself. A `go.mod` is a file of the module too, and encloses itself.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::GoWalk;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{RelationsItem, Scope, TreeRead as _};

/// The reader the `parse` contract hands the `scope` relation to, which reads its rows from a file's tree.
pub(crate) struct ScopeItem;

ryo_language::fills! {
    ScopeItem => Scope, walk(GoWalk) |file, _words, rows| {
        /// One row of the relation.
        type Row = <Scope as RelationsItem>::Row;
        let tree = file.tree;
        for wanted in [
            Kind::Node(Node::File),
            Kind::Extra(Extra::ModFile),
            Kind::Node(Node::FuncDecl),
            Kind::Node(Node::FuncLit),
        ] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                rows.write(Row {
                    parent: ScopesService.scope_owner(&tree, at),
                    child: node_cell(&tree, at),
                    file: tree.file,
                    span: span_of(&tree, at),
                });
            }
        }
    }
}
