//! The `string_literal` relation of the language: every string, interpreted or raw, with the text its escapes and its quotes stand
//! for. An import path and a struct tag are strings; an import path is marked as an import specifier. One whose escapes make a byte
//! that is no UTF-8 has the unknown value of a string that is no text.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{RelationsItem, StringLiteral, TreeRead as _};

/// The reader the `parse` contract hands the `string_literal` relation to, which reads its rows from a file's tree.
pub(crate) struct StringLiteralItem;

ryo_language::fills! {
    StringLiteralItem => StringLiteral, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <StringLiteral as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::BasicLit))) {
            if GoNamesService.string_token(&tree, at).is_none() {
                continue;
            }
            rows.write(Row {
                occurrence: node_cell(&tree, at),
                owner: ScopesService.owner(&tree, at),
                value: GoNamesService.string_or_unknown(&tree, &words, at),
                file: tree.file,
                span: span_of(&tree, at),
                import: GoNamesService.specifier(&tree, at),
            });
        }
    }
}
