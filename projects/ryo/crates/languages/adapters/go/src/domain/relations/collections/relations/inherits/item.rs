//! The `inherits` relation of the language: each type embedded in a struct and each interface embedded in an interface, by the dotted
//! name it writes, without its pointer and its type arguments. A union or a `~T` in an interface is a constraint, and no base.

use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signature_lookup::types::Listing;
use crate::domain::syntax::service::{ancestors, kind, kind_bits, node_cell, parent, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::FillItem;
use ryo_language::{Inherits, Position, RelationsItem, TreeRead as _};

/// The reader the `parse` contract hands the `inherits` relation to, which reads its rows from a file's tree.
pub(super) struct InheritsItem<I, V, R, F, S> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
    /// Field names and types.
    fields: F,
    /// Embedding list classifier.
    signatures: S,
}
impl<I, V, R, F, S> InheritsItem<I, V, R, F, S> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V, reader: R, fields: F, signatures: S) -> Self {
        Self {
            instruments,
            views,
            reader,
            fields,
            signatures,
        }
    }
}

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

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<I> + Send + Sync + 'static,
    R: GoNamesServicePort + Send + Sync + 'static,
    F: FieldsServicePort + Send + Sync + 'static,
    S: SignatureLookupServicePort + Send + Sync + 'static,
> FillItem for InheritsItem<I, V, R, F, S>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Inherits;
    ryo_language::fills! {
        method InheritsItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::InheritsRow>,
        ) {
            /// One row of the relation.
            type Row = <Inherits as RelationsItem>::Row;
            let tree = file.tree;
            let words = self.views.words(words, file.scratch);
            for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Field))) {
                if !matches!(
                    self.signatures.listing(&tree, parent(&tree, at)),
                    Some(Listing::Members | Listing::Methods)
                ) {
                    continue;
                }
                if self.fields.field_names(&tree, at).next().is_some() {
                    continue;
                }
                let Some(base) = self.fields.field_type(&tree, at) else { continue };
                let Some(target) = self.reader.base_of(&tree, &words, base) else { continue };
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
}
