//! Emit each explicit visibility for the declarations that it governs.
use super::interface::VisibilitiesServicePort;
use super::types::Declaring;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::declarations::types::{FoundDeclaration, NamedKind};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

use ryo_language::VisibilityRow;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
/// Rust visibilities and their worker-bound policies.
#[derive(Clone)]
pub(super) struct VisibilitiesService<I, V, E, C, A, N, D> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Syntax navigation selected by the worker.
    navigation: A,
    /// Derived name policy.
    names: N,
    /// Rust declaration semantics.
    declarations: D,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    A: NavigationServicePort,
    N: Names,
    D: DeclarationsServicePort,
> VisibilitiesService<I, V, E, C, A, N, D>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        navigation: A,
        names: N,
        declarations: D,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            navigation,
            names,
            declarations,
        }
    }
    /// Check whether this syntax introduces a visible declaration.
    fn declares(&self, tree: &Tree<'_>, at: Position) -> Declaring {
        let element = self.navigation.kind(tree, at);
        let named = matches!(
            self.declarations.named_kind(element),
            NamedKind::Declared(_)
        ) || element == Kind::Node(Node::Fn);
        let declares = if named {
            matches!(
                self.navigation.child(tree, at, Kind::Node(Node::Name)),
                FoundPosition::Found(_)
            )
        } else {
            element == Kind::Node(Node::TupleField)
                || (element == Kind::Node(Node::ExternCrate)
                    && (matches!(
                        self.navigation.child(tree, at, Kind::Node(Node::Rename)),
                        FoundPosition::Found(_)
                    ) || matches!(
                        self.navigation.child(tree, at, Kind::Node(Node::NameRef)),
                        FoundPosition::Found(_)
                    )))
        };
        if declares {
            Declaring::Declares
        } else {
            Declaring::Silent
        }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    A: NavigationServicePort,
    N: Names,
    D: DeclarationsServicePort,
> VisibilitiesServicePort for VisibilitiesService<I, V, E, C, A, N, D>
{
    fn visible<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let holder = self.navigation.parent(tree, at);
        let element = self.navigation.kind(tree, holder);
        let used = element == Kind::Node(Node::Use);
        let until = self.navigation.end(tree, holder);
        let leaves = ElementReads::positions(&self.elements, tree.elements)
            .skip(if used {
                usize::try_from(u32::from(holder))
                    .unwrap_or(usize::MAX)
                    .saturating_add(1)
            } else {
                usize::MAX
            })
            .take_while(move |each| self.navigation.start(tree, *each) < until)
            .filter(move |each| {
                self.navigation.kind(tree, *each) == Kind::Node(Node::UseTree)
                    && matches!(
                        self.declarations.imported(tree, *each),
                        FoundDeclaration::Declared(_)
                    )
            });
        let own = (element != Kind::Node(Node::Use)
            && self.declares(tree, holder) == Declaring::Declares)
            .then_some(holder);
        own.into_iter().chain(leaves)
    }
    fn visibility_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = VisibilityRow> + 'a {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(VisibilitiesService.visibility_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;

        let vis_kind = syntax_types::kind_bits(Kind::Node(Node::Visibility));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |&at| {
                let _span = &span;
                self.elements.kind_at(tree.elements, at) == vis_kind
            })
            .flat_map(move |at| self.visible(tree, at).map(move |item| (at, item)))
            .map(move |(at, declaration)| {
                let from = self.navigation.stage_collapsed(tree, symbols, at);
                let text = self.names.end_name(symbols, tree.source, from);
                VisibilityRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    declaration: self.cells.node_id(tree.file, declaration),
                    text: self.view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, at),
                        end: self.navigation.end(tree, at),
                    },
                }
            })
    }
}
