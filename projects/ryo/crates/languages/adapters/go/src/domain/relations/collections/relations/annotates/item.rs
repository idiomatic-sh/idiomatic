//! The `annotates` relation of the language: the type of each named parameter, result, receiver and field, and of each name a `var` or
//! `const` gives a type, as written; for what has no name (a result of a type alone), the type of the field.

use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::service::DefinitionsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of, spanned};
use crate::domain::syntax::types::Kind;
use ryo_language::{Annotates, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `annotates` relation to, which reads its rows from a file's tree.
pub(crate) struct AnnotatesItem;

ryo_language::fills! {
    AnnotatesItem => Annotates, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Annotates as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for wanted in [Kind::Node(Node::Field), Kind::Node(Node::ValueSpec)] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                for annotated in DefinitionsService.annotations(&tree, at) {
                    rows.write(Row {
                        occurrence: node_cell(&tree, annotated.annotation),
                        owner: node_cell(&tree, annotated.target),
                        annotation: spanned(&tree, &words, annotated.annotation),
                        file: tree.file,
                        span: span_of(&tree, annotated.annotation),
                    });
                }
            }
        }
    }
}
