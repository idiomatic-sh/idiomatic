//! The `reference` relation of the language: a name used where it is not declared, and a dotted name used, by the whole dotted text:
//! `a.b.c` is one reference, not also `a`. The names a declaration writes are no reference, and neither is the name after a dot or a
//! label. The key of a composite literal is a field or a variable, which the language cannot tell apart without types: its target is the
//! unknown value of an ambiguous key.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::go_names::types::Unresolved;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::slots::interface::Slots as _;
use crate::domain::slots::service::SlotsService;
use crate::domain::slots::types::Referencing;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Reference, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `reference` relation to, which reads its rows from a file's tree.
pub(crate) struct ReferenceItem;

ryo_language::fills! {
    ReferenceItem => Reference, walk(GoWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <Reference as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for wanted in [Kind::Node(Node::Ident), Kind::Node(Node::SelectorExpr)] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                let target = match SlotsService.referencing(&tree, at) {
                    Referencing::Used => {
                        let Some(target) = GoNamesService.dotted(&tree, &words, at) else { continue };
                        target
                    }
                    Referencing::Unclear => GoNamesService.unknown(Unresolved::AmbiguousKey),
                    Referencing::Other => continue,
                };
                rows.write(Row {
                    occurrence: node_cell(&tree, at),
                    owner: ScopesService.owner(&tree, at),
                    target,
                    file: tree.file,
                    span: span_of(&tree, at),
                });
            }
        }
    }
}
