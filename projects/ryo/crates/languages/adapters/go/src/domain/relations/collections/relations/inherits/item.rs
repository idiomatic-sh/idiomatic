//! The `inherits` relation of the language: each type embedded in a struct and each interface embedded in an interface, by the dotted
//! name it writes, without its pointer and its type arguments. A union or a `~T` in an interface is a constraint, and no base.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{GoFile, WalkedTree};
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadViewsNamesRolesSignatures;
use crate::domain::roles::interface::Roles as _;
use crate::domain::signatures::interface::Signatures as _;
use crate::domain::signatures::types::Listing;
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Inherits, Position, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `inherits` relation to, which reads its rows from a file's tree.
pub(crate) struct InheritsItem<I>(core::marker::PhantomData<I>);

/// The type declaration that holds the embedded field at `field` of a walked file, or the struct or interface type that does.
fn walked_declaration(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    field: Position,
) -> Position {
    let list = tree.parent(field);
    tree.ancestors(field)
        .find(|each| tree.kind(*each) == Kind::Node(Node::TypeSpec))
        .unwrap_or_else(|| tree.parent(list))
}

ryo_language::fills! {
    InheritsItem<I> => Inherits, file('f, GoFile<'f, I>) readers(readers: ReadViewsNamesRolesSignatures) |file, words, rows| {
        /// One row of the relation.
        type Row = <Inherits as RelationsItem>::Row;
        let tree = file.tree;
        let words = readers.views().words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Field))) {
            if !matches!(
                readers.signatures().listing(&tree, tree.parent(at)),
                Some(Listing::Members | Listing::Methods)
            ) {
                continue;
            }
            if readers.roles().field_names(&tree, at).next().is_some() {
                continue;
            }
            let Some(base) = readers.roles().field_type(&tree, at) else { continue };
            let Some(target) = readers.names().base_of(&tree, &words, base) else { continue };
            rows.write(Row {
                occurrence: readers.views().node_id(tree.file,base),
                declaration: readers.views().node_id(tree.file,walked_declaration(&tree, at)),
                target,
                file: tree.file,
                span: tree.span_of(base),
            });
        }
    }
}
