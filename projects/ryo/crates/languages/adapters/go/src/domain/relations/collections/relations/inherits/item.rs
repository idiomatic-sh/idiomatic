//! The `inherits` relation of the language: each type embedded in a struct and each interface embedded in an interface, by the dotted
//! name it writes, without its pointer and its type arguments. A union or a `~T` in an interface is a constraint, and no base.

use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::WalkWords;
use crate::domain::file_view::types::{GoFile, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signature_lookup::types::Listing;
use crate::domain::syntax::types::Ancestors;
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::Element;
use ryo_language::Inherits;
use ryo_language::Position;
use ryo_language::RelationsItem;
/// The reader the `parse` contract hands the `inherits` relation to, which reads its rows from a file's tree.
pub(super) struct InheritsItem<I, R, F, S> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
    /// Field names and types.
    fields: F,
    /// Embedding list classifier.
    signatures: S,
}
impl<I, R, F, S> InheritsItem<I, R, F, S> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R, fields: F, signatures: S) -> Self {
        Self {
            instruments,
            reader,
            fields,
            signatures,
        }
    }
}

/// The type declaration that holds the embedded field at `field` of a walked file, or the struct or interface type that does.
fn walked_declaration(tree: &WalkedTree<'_>, field: Position) -> Position {
    let list = Element::from((tree.table, field)).parent;
    Ancestors::from((tree.table, field))
        .find(|each| Kind::from((tree.table, *each)) == Kind::Node(Node::TypeSpec))
        .unwrap_or_else(|| Element::from((tree.table, list)).parent)
}

ryo_language::fills! {
    InheritsItem<I,R:GoNamesServicePort,F:FieldsServicePort,S:SignatureLookupServicePort> => Inherits, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Inherits as RelationsItem>::Row;
            let tree = file.tree;
            let words = WalkWords::from((words,&mut *file.scratch));
            for &at in &tree.table[kind_bits(Kind::Node(Node::Field))] {
                if !matches!(
                    owner.signatures.listing(&tree, Element::from((tree.table,at)).parent),
                    crate::domain::signature_lookup::types::FieldListing::Present(
                        Listing::Members | Listing::Methods
                    )
                ) {
                    continue;
                }
                if owner.fields.field_names(&tree, at).next().is_some() {
                    continue;
                }
                let crate::domain::fields::types::FieldType::Present(base) =
                    owner.fields.field_type(&tree, at)
                else {
                    continue;
                };
                let crate::domain::go_names::types::ResolvedSymbol::Present(target) =
                    owner.reader.base_of(&tree, &words, base)
                else {
                    continue;
                };
                rows.write(Row {
                    occurrence: owner.reader.node(&tree, base),
                    declaration: owner.reader.node(&tree, walked_declaration(&tree, at)),
                    target,
                    file: tree.file,
                    span: Element::from((tree.table,base)).span,
                });
            }
    }
}
