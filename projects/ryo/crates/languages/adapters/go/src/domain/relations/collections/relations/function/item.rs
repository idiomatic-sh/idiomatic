//! The `function` relation of the language: every `func` declaration at any depth, methods included; a function literal is no function.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::nodes::types::Node;
use crate::domain::signatures::interface::Signatures as _;
use crate::domain::signatures::service::SignaturesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Function, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `function` relation to, which reads its rows from a file's tree.
pub(crate) struct FunctionItem;

ryo_language::fills! {
    FunctionItem => Function, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Function as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::FuncDecl))) {
            let Some(identifier) = SignaturesService.signature(&tree, at).name else { continue };
            let Some(name) = GoNamesService.name_of(&tree, &words, identifier) else { continue };
            rows.write(Row {
                id: node_cell(&tree, at),
                name,
                file: tree.file,
                span: span_of(&tree, at),
            });
        }
    }
}
