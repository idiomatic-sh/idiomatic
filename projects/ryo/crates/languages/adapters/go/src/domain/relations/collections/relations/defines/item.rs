//! The `defines` relation of the language: every name a file declares or brings in: functions and methods, types, constants and
//! variables, imported names, fields and methods of types, parameters, results and receivers, type parameters, and the names a short
//! variable declaration or a `range` clause declares, each in the function that holds it. The blank identifier declares nothing. An
//! import of `.` brings in names it cannot list: its name is the unknown value of a dot import.

use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::service::DefinitionsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Defines, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `defines` relation to, which reads its rows from a file's tree.
pub(crate) struct DefinesItem;

ryo_language::fills! {
    DefinesItem => Defines, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Defines as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for wanted in [
            Kind::Node(Node::FuncDecl),
            Kind::Node(Node::TypeSpec),
            Kind::Node(Node::ValueSpec),
            Kind::Node(Node::ImportSpec),
            Kind::Node(Node::Field),
            Kind::Node(Node::AssignStmt),
            Kind::Node(Node::RangeStmt),
            Kind::Node(Node::LabeledStmt),
        ] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                for declared in DefinitionsService.declarations(&tree, at) {
                    let Some(name) = DefinitionsService.declared_name(&tree, &words, &declared) else { continue };
                    rows.write(Row {
                        id: node_cell(&tree, at),
                        kind: declared.defined.kind,
                        refinement: DefinitionsService.word(&words, declared.defined.word),
                        name,
                        owner: node_cell(&tree, declared.owner),
                        file: tree.file,
                        span: span_of(&tree, declared.named),
                    });
                }
            }
        }
    }
}
