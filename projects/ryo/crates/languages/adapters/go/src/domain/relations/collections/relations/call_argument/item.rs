//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments. A call of a type written
//! out converts, and has no row, as it has none of `static_call`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::go_names::types::Callee;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, node_cell, nodes, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{CallArgument, Integer, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `call_argument` relation to, which reads its rows from a file's tree.
pub(crate) struct CallArgumentItem;

ryo_language::fills! {
    CallArgumentItem => CallArgument, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <CallArgument as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::CallExpr))) {
            let Some(callee) = nodes(&tree, at).next() else { continue };
            if GoNamesService.callee_of(&tree, callee) == Callee::Conversion {
                continue;
            }
            for (position, argument) in GoNamesService.arguments_of(&tree, at).enumerate() {
                rows.write(Row {
                    call: node_cell(&tree, at),
                    position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                    expression: node_cell(&tree, argument),
                    passes: GoNamesService.passed(&tree, &words, argument),
                    file: tree.file,
                    span: span_of(&tree, argument),
                });
            }
        }
    }
}
