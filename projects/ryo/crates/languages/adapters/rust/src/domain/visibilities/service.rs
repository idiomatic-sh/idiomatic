//! Emit each explicit visibility for the declarations that it governs.

use super::types::Declaring;
use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use ryo_language::{ByteSpan, Cells as _, CellsService, VisibilityRow};

use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, end, kind, kind_bits, parent, stage_collapsed, start};
use crate::domain::syntax::types::Kind;
use ryo_language::Tree;
use ryo_language::author::concepts::names::service::NameCompletionService;

/// The declarations the visibility at `at` is written on, each by the node its `defines` row is known by: the item, field or variant
/// that holds it, or, for a `use`, each name its tree binds.
fn visible<'a>(
    tree: &'a Tree<'a>,
    at: ryo_language::Position,
) -> impl Iterator<Item = ryo_language::Position> + 'a {
    let holder = parent(tree, at);
    let element = kind(tree, holder);
    let used = element == Kind::Node(Node::Use);
    let until = end(tree, holder);
    let leaves =
        ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
            .skip(if used {
                usize::try_from(u32::from(holder))
                    .unwrap_or(usize::MAX)
                    .saturating_add(1)
            } else {
                usize::MAX
            })
            .take_while(move |each| start(tree, *each) < until)
            .filter(move |each| {
                kind(tree, *each) == Kind::Node(Node::UseTree)
                    && DeclarationsService.imported(tree, *each).is_some()
            });
    let own = (element != Kind::Node(Node::Use) && declares(tree, holder) == Declaring::Declares)
        .then_some(holder);
    own.into_iter().chain(leaves)
}

/// Whether the node at `at` is an item, a field or a variant that `defines` has a row for, known by its own node.
fn declares(tree: &Tree<'_>, at: ryo_language::Position) -> Declaring {
    let element = kind(tree, at);
    let named =
        DeclarationsService.named_kind(element).is_some() || element == Kind::Node(Node::Fn);
    let declares = if named {
        child(tree, at, Kind::Node(Node::Name)).is_some()
    } else {
        element == Kind::Node(Node::TupleField)
            || (element == Kind::Node(Node::ExternCrate)
                && (child(tree, at, Kind::Node(Node::Rename)).is_some()
                    || child(tree, at, Kind::Node(Node::NameRef)).is_some()))
    };
    if declares {
        Declaring::Declares
    } else {
        Declaring::Silent
    }
}

/// Write the visibility relation using the reader and recorder chosen for this walk.
pub(crate) struct VisibilitiesService<I, V> {
    /// Selected file access.
    reader: V,
    /// Recorder shared with the walk.
    instruments: I,
}

impl<I: ryo_language::Instruments, V: ReadFile> VisibilitiesService<I, V> {
    /// Bind the writer to its worker.
    #[must_use = "keep the writer with the worker"]
    pub(crate) const fn new(reader: V, instruments: I) -> Self {
        Self {
            reader,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, V: ReadFile> super::interface::Visibilities
    for VisibilitiesService<I, V>
{
    fn visibility_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<VisibilityRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VisibilitiesService.visibility_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let names = NameCompletionService::new(&self.instruments);
        let vis_kind = kind_bits(Kind::Node(Node::Visibility));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != vis_kind {
                continue;
            }
            for declaration in self.visible(&tree, at) {
                let from = stage_collapsed(&tree, symbols, at);
                let text = names.end_name(symbols, tree.source, from);
                rows.write(VisibilityRow {
                    occurrence: CellsService.node_id(tree.file, at),
                    declaration: CellsService.node_id(tree.file, declaration),
                    text: self.reader.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, at),
                        end: end(&tree, at),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }

    fn visible<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        visible(tree, at)
    }
}
