//! The `parameter` relation of the language: the receiver of a method, each parameter of a function, a method or a function literal,
//! and each of its named results, each in its place in its list. A parameter the declaration does not name has the unknown value of
//! that for its name.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::nodes::types::Node;
use crate::domain::signatures::interface::Signatures as _;
use crate::domain::signatures::service::SignaturesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of, word};
use crate::domain::syntax::types::Kind;
use ryo_language::{NameText, Parameter, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `parameter` relation to, which reads its rows from a file's tree.
pub(crate) struct ParameterItem;

ryo_language::fills! {
    ParameterItem => Parameter, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Parameter as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Field))) {
            for parameter in SignaturesService.parameters(&tree, &words, at) {
                let refinement = word(&words, NameText::from(parameter.word.0));
                rows.write(Row {
                    id: node_cell(&tree, parameter.named),
                    kind: parameter.kind,
                    refinement,
                    name: parameter.name,
                    ordinal: parameter.ordinal,
                    owner: node_cell(&tree, parameter.callable),
                    file: tree.file,
                    span: span_of(&tree, parameter.named),
                });
            }
        }
    }
}
