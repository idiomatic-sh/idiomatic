//! Emit each explicit visibility for the declarations that it governs.

use super::types::Declaring;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::syntax::service::kind_bits;
use ryo_language::{ByteSpan, VisibilityRow};

use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

/// Write the visibility relation using the reader and recorder chosen for this walk.
pub(crate) struct VisibilitiesService<V, I, E, D, C, N> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Element traversal.
    elements: E,
    /// Declaration reader.
    declarations: D,
    /// Node identities.
    cells: C,
    /// Finish the staged visibility through the selected worker.
    names: N,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    D: crate::domain::declarations::interface::ReadDeclarations,
    C: ryo_language::Cells,
    N: ryo_language::NameCompletion,
> VisibilitiesService<V, I, E, D, C, N>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(
        reader: V,
        instruments: I,
        elements: E,
        declarations: D,
        cells: C,
        names: N,
    ) -> Self {
        Self {
            reader,
            instruments,
            elements,
            declarations,
            cells,
            names,
        }
    }
    /// Whether the node at `at` is an item, a field or a variant that `defines` has a row for, known by its own node.
    fn declares(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Declaring {
        let syntax = self.reader.syntax();
        let element = syntax.kind(tree, at);
        let named =
            self.declarations.named_kind(element).is_some() || element == Kind::Node(Node::Fn);
        let declares = if named {
            syntax.child(tree, at, Kind::Node(Node::Name)).is_some()
        } else {
            element == Kind::Node(Node::TupleField)
                || (element == Kind::Node(Node::ExternCrate)
                    && (syntax.child(tree, at, Kind::Node(Node::Rename)).is_some()
                        || syntax.child(tree, at, Kind::Node(Node::NameRef)).is_some()))
        };
        if declares {
            Declaring::Declares
        } else {
            Declaring::Silent
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    D: crate::domain::declarations::interface::ReadDeclarations,
    C: ryo_language::Cells,
    N: ryo_language::NameCompletion,
> super::interface::Visibilities for VisibilitiesService<V, I, E, D, C, N>
{
    fn visibility_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<VisibilityRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VisibilitiesService.visibility_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let vis_kind = kind_bits(Kind::Node(Node::Visibility));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != vis_kind {
                continue;
            }
            for declaration in self.visible(&tree, at) {
                let from = syntax.stage_collapsed(&tree, symbols, at);
                let text = self.names.end_name(symbols, tree.source, from);
                rows.write(VisibilityRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    declaration: self.cells.node_id(tree.file, declaration),
                    text: self.reader.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax.start(&tree, at),
                        end: syntax.end(&tree, at),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }

    fn visible<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        let syntax = self.reader.syntax();
        let holder = syntax.parent(tree, at);
        let element = syntax.kind(tree, holder);
        let used = element == Kind::Node(Node::Use);
        let until = syntax.end(tree, holder);
        let leaves = self
            .elements
            .positions(tree.elements)
            .skip(if used {
                usize::try_from(u32::from(holder))
                    .unwrap_or(usize::MAX)
                    .saturating_add(1)
            } else {
                usize::MAX
            })
            .take_while(move |each| syntax.start(tree, *each) < until)
            .filter(move |each| {
                syntax.kind(tree, *each) == Kind::Node(Node::UseTree)
                    && self.declarations.imported(tree, *each).is_some()
            });
        let own = (element != Kind::Node(Node::Use)
            && self.declares(tree, holder) == Declaring::Declares)
            .then_some(holder);
        own.into_iter().chain(leaves)
    }
}
