//! The `inherits` relation of the language: each type embedded in a struct and each interface embedded in an interface, by the dotted
//! name it writes, without its pointer and its type arguments. A union or a `~T` in an interface is a constraint, and no base.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{GoFile, WalkedTree};
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::Roles as _;
use crate::domain::roles::service::RolesService;
use crate::domain::signatures::interface::Signatures as _;
use crate::domain::signatures::service::SignaturesService;
use crate::domain::signatures::types::Listing;
use crate::domain::syntax::service::{ancestors, kind, kind_bits, node_cell, parent, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{Inherits, Position, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `inherits` relation to, which reads its rows from a file's tree.
pub(crate) struct InheritsItem<I>(core::marker::PhantomData<I>);

/// The type declaration that holds the embedded field at `field` of a walked file, or the struct or interface type that does.
fn walked_declaration(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    field: Position,
) -> Position {
    let list = parent(tree, field);
    ancestors(tree, field)
        .find(|each| kind(tree, *each) == Kind::Node(Node::TypeSpec))
        .unwrap_or_else(|| parent(tree, list))
}

ryo_language::fills! {
    InheritsItem<I> => Inherits, file('f, GoFile<'f, I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <Inherits as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Field))) {
            if !matches!(
                SignaturesService.listing(&tree, parent(&tree, at)),
                Some(Listing::Members | Listing::Methods)
            ) {
                continue;
            }
            if RolesService.field_names(&tree, at).next().is_some() {
                continue;
            }
            let Some(base) = RolesService.field_type(&tree, at) else { continue };
            let Some(target) = GoNamesService.base_of(&tree, &words, base) else { continue };
            rows.write(Row {
                occurrence: node_cell(&tree, base),
                declaration: node_cell(&tree, walked_declaration(&tree, at)),
                target,
                file: tree.file,
                span: span_of(&tree, base),
            });
        }
    }
}
