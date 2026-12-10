//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the unknown
//! value of a dynamic callee. A call of a type written out (`[]byte(s)`) converts, and has no row.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::go_names::types::{Callee, Unresolved};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{kind_bits, node_cell, nodes, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{RelationsItem, StaticCall, TreeRead as _};

/// The reader the `parse` contract hands the `static_call` relation to, which reads its rows from a file's tree.
pub(crate) struct StaticCallItem;

ryo_language::fills! {
    StaticCallItem => StaticCall, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <StaticCall as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::CallExpr))) {
            let Some(callee) = nodes(&tree, at).next() else { continue };
            let target = match GoNamesService.callee_of(&tree, callee) {
                Callee::Named => {
                    let Some(target) = GoNamesService.dotted(&tree, &words, callee) else { continue };
                    target
                }
                Callee::Dynamic => GoNamesService.unknown(Unresolved::DynamicCallee),
                Callee::Conversion => continue,
            };
            rows.write(Row {
                occurrence: node_cell(&tree, at),
                owner: ScopesService.owner(&tree, at),
                target,
                file: tree.file,
                span: span_of(&tree, callee),
            });
        }
    }
}
