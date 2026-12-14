//! The `string_literal` relation, read from the HTML DOM.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Flag, StringLiteral, StringLiteralRow};

/// The item the engine's fill of the `string_literal` relation is registered on.
pub(super) struct StringLiteralItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    view: V,
}

impl<I, V> StringLiteralItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

impl<I, V> FillItem for StringLiteralItem<I, V>
where
    I: Instruments,
    V: FileViewServicePort<I> + 'static,
{
    type Instruments = I;
    type Relation = StringLiteral;
    type File<'a> = HtmlFile<'a, I>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let tree = file.tree;
            for at in self.view.elements(tree) {
                if self.view.kind(tree, at) == Kind::Node(Node::Attribute) {
                    rows.write(StringLiteralRow {
                        occurrence: self.view.node_cell(file.file, at),
                        owner: self.view.node_cell(file.file, self.view.parent(tree, at)),
                        value: self.view.word(words, self.view.property(tree, at, Property::Value)),
                        file: file.file,
                        span: self.view.span_at(tree, at),
                        import: Flag::Lowered,
                    });
                }
            }
        }
    }
}
