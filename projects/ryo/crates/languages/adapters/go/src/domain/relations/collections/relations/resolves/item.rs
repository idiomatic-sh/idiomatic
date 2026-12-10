//! The `resolves` relation of the language: each identifier written as a type, with the `type` declaration of the file or the block
//! that binds it where it is written. A name qualified by a package (`pkg.Type`) and a type of another file of the package are not
//! resolved.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::nodes::types::Node;
use crate::domain::specs::interface::Specs as _;
use crate::domain::specs::service::SpecsService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{RelationsItem, Resolves, TreeRead as _};

/// The reader the `parse` contract hands the `resolves` relation to, which reads its rows from a file's tree.
pub(crate) struct ResolvesItem;

ryo_language::fills! {
    ResolvesItem => Resolves, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Resolves as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Ident))) {
            let Some(typed) = SpecsService.written_as_type(&tree, at) else { continue };
            let Some(name) = GoNamesService.name_of(&tree, &words, typed) else { continue };
            let Some(definition) = SpecsService.binding_of(&tree, &words, at, name) else { continue };
            rows.write(Row {
                occurrence: node_cell(&tree, at),
                owner: SpecsService.holder(&tree, at),
                name,
                definition: node_cell(&tree, definition),
                file: tree.file,
                span: span_of(&tree, at),
            });
        }
    }
}
