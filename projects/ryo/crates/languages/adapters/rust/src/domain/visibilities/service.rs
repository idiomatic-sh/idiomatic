//! Emit each explicit visibility for the declarations that it governs.
use super::interface::VisibilitiesServicePort;
use super::types::Declaring;
use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::{service as syntax, types as syntax_types};
use ryo_language::author::concepts::names::service::NameCompletionService;
use ryo_language::{
    ByteSpan, Cells, Dictionary, ElementReads, ElementReadsService, Instruments, PointName,
    Position, Rows, Tree, VisibilityRow,
};

/// The declarations the visibility at `at` is written on, each by the node its `defines` row is known by: the item, field or variant
/// that holds it, or, for a `use`, each name its tree binds.
fn visible<'a>(tree: &'a Tree<'a>, at: Position) -> impl Iterator<Item = Position> + 'a {
    let holder = syntax::parent(tree, at);
    let element = syntax::kind(tree, holder);
    let used = element == Kind::Node(Node::Use);
    let until = syntax::end(tree, holder);
    let leaves = ElementReads::positions(&ElementReadsService, tree.elements)
        .skip(if used {
            usize::try_from(u32::from(holder))
                .unwrap_or(usize::MAX)
                .saturating_add(1)
        } else {
            usize::MAX
        })
        .take_while(move |each| syntax::start(tree, *each) < until)
        .filter(move |each| {
            syntax::kind(tree, *each) == Kind::Node(Node::UseTree)
                && DeclarationsService.imported(tree, *each).is_some()
        });
    let own = (element != Kind::Node(Node::Use) && declares(tree, holder) == Declaring::Declares)
        .then_some(holder);
    own.into_iter().chain(leaves)
}

/// Whether the node at `at` is an item, a field or a variant that `defines` has a row for, known by its own node.
fn declares(tree: &Tree<'_>, at: Position) -> Declaring {
    let element = syntax::kind(tree, at);
    let named =
        DeclarationsService.named_kind(element).is_some() || element == Kind::Node(Node::Fn);
    let declares = if named {
        syntax::child(tree, at, Kind::Node(Node::Name)).is_some()
    } else {
        element == Kind::Node(Node::TupleField)
            || (element == Kind::Node(Node::ExternCrate)
                && (syntax::child(tree, at, Kind::Node(Node::Rename)).is_some()
                    || syntax::child(tree, at, Kind::Node(Node::NameRef)).is_some()))
    };
    if declares {
        Declaring::Declares
    } else {
        Declaring::Silent
    }
}

/// Reads visibility rows for one requested file.
#[derive(Debug)]
pub(super) struct VisibilitiesService<I, V, E, C> {
    /// Kit selected when linking the provider.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read visited syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
}

impl<I: Instruments, V, E, C> VisibilitiesService<I, V, E, C> {
    /// Bind the worker kit and file access once.
    pub(super) const fn new(instruments: I, view: V, elements: E, cells: C) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
        }
    }
}

impl<I: Instruments, V: FileViewServicePort, E: ElementReads, C: Cells> VisibilitiesServicePort
    for VisibilitiesService<I, V, E, C>
{
    fn visibility_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<VisibilityRow>,
    ) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(VisibilitiesService.visibility_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let names = NameCompletionService::new(&self.instruments);
        let vis_kind = syntax_types::kind_bits(Kind::Node(Node::Visibility));
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if self.elements.kind_at(tree.elements, at) != vis_kind {
                continue;
            }
            for declaration in self.visible(&tree, at) {
                let from = syntax::stage_collapsed(&tree, symbols, at);
                let text = names.end_name(symbols, tree.source, from);
                rows.write(VisibilityRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    declaration: self.cells.node_id(tree.file, declaration),
                    text: self.view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, at),
                        end: syntax::end(&tree, at),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }

    fn visible<'a>(&self, tree: &'a Tree<'a>, at: Position) -> impl Iterator<Item = Position> + 'a {
        visible(tree, at)
    }
}
