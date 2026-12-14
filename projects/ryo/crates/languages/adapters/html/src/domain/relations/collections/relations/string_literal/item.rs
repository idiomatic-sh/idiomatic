//! The `string_literal` relation, read from the HTML DOM.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Flag, StringLiteral, StringLiteralRow};

/// The item the engine's fill of the `string_literal` relation is registered on.
pub(super) struct StringLiteralItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> StringLiteralItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for StringLiteralItem<I>
where
    I: Instruments,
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
            for at in FileViewService.elements(tree) {
                if FileViewService.kind(tree, at) == Kind::Node(Node::Attribute) {
                    rows.write(StringLiteralRow {
                        occurrence: FileViewService.node_cell(file.file, at),
                        owner: FileViewService.node_cell(file.file, FileViewService.parent(tree, at)),
                        value: FileViewService.word(words, FileViewService.property(tree, at, Property::Value)),
                        file: file.file,
                        span: FileViewService.span_at(tree, at),
                        import: Flag::Lowered,
                    });
                }
            }
        }
    }
}
