//! The `static_import` relation of the language: every import, by the path it imports. Its binding is the name it gives the package;
//! an import without one binds the name the package declares, which the file does not say, and `import . "p"` binds every exported
//! name of `p`: each has the unknown value of that.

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
use ryo_language::{RelationsItem, StaticImport, TreeRead as _};

/// The reader the `parse` contract hands the `static_import` relation to, which reads its rows from a file's tree.
pub(crate) struct StaticImportItem;

ryo_language::fills! {
    StaticImportItem => StaticImport, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <StaticImport as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::ImportSpec))) {
            let Some(target) = GoNamesService.import_target(&tree, &words, at) else { continue };
            rows.write(Row {
                occurrence: node_cell(&tree, at),
                owner: ScopesService.owner(&tree, at),
                binding: GoNamesService.import_binding(&tree, &words, at),
                target,
                file: tree.file,
                span: span_of(&tree, at),
            });
        }
    }
}
