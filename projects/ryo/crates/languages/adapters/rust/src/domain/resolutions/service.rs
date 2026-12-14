//! Resolve unqualified type names in the current file.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::{ByteSpan, ResolvesRow};

use crate::domain::syntax::service::{
    ancestors, child, end, kind, kind_bits, last_descendant, name_text, start,
};
use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

/// What holds the element at `at`: the nearest item it is written in, else the file.
#[must_use = "discarding the returned value drops computed data"]
fn holder(tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::Position {
    ancestors(tree, at)
        .find(|each| {
            matches!(
                kind(tree, *each),
                Kind::Node(
                    Node::Struct
                        | Node::Enum
                        | Node::Union
                        | Node::TypeAlias
                        | Node::Fn
                        | Node::Trait
                        | Node::Impl
                        | Node::Const
                        | Node::Static
                )
            )
        })
        .unwrap_or(ryo_language::Position::from(0))
}

/// Reads resolves rows for one requested file.
#[derive(Debug)]
pub(super) struct ResolutionsService<I, V, E, C, P, D> {
    /// Kit selected when linking the provider.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read visited syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Shared path reader.
    references: P,
    /// Companion reader for binding lookup.
    declarations: D,
}

impl<I: ryo_language::Instruments, V, E, C, P, D> ResolutionsService<I, V, E, C, P, D> {
    /// Bind the worker kit and file access once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        references: P,
        declarations: D,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            references,
            declarations,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort,
    E: ryo_language::ElementReads,
    C: ryo_language::Cells,
    P: ReferencesServicePort,
    D: crate::domain::declarations::interface::Declarations,
> super::interface::ResolutionsServicePort for ResolutionsService<I, V, E, C, P, D>
{
    fn resolves_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ResolvesRow> {
        let scope = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ResolutionsService.resolves_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let path_type_kind = kind_bits(Kind::Node(Node::PathType));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &scope;
                if self.elements.kind_at(tree.elements, at) != path_type_kind {
                    return None;
                }
                let name = self.plain_type_name(&tree, at)?;
                let definition = self.binding_of(&tree, at, name)?;
                let owner = self.holder(&tree, at);
                Some(ResolvesRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    owner,
                    name: self.view.cell(name, symbols, tree.source, words),
                    definition: self.cells.node_id(tree.file, definition),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, at),
                        end: end(&tree, at),
                    },
                })
            })
    }

    fn plain_type_name(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        let path = child(tree, at, Kind::Node(Node::Path))?;
        let mut parts = self.references.segments(tree, path);
        let name = parts.next()?;
        parts.next().is_none().then_some(name)
    }

    fn binding_of(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        ancestors(tree, at).find_map(|scope| {
            let named = |item: ryo_language::Position| {
                child(tree, item, Kind::Node(Node::Name)).and_then(|each| name_text(tree, each))
                    == Some(name)
            };
            match kind(tree, scope) {
                Kind::Node(Node::SourceFile | Node::ItemList | Node::StmtList) => self
                    .elements
                    .children(tree.elements, scope)
                    .find_map(|item| match kind(tree, item) {
                        Kind::Node(
                            Node::Struct | Node::Enum | Node::Union | Node::TypeAlias | Node::Trait,
                        ) => named(item).then_some(item),
                        Kind::Node(Node::Use) => (u32::from(item) + 1
                            ..=u32::from(last_descendant(tree, item)))
                            .map(ryo_language::Position::from)
                            .find(|each| {
                                kind(tree, *each) == Kind::Node(Node::UseTree)
                                    && self
                                        .declarations
                                        .imported(tree, *each)
                                        .is_some_and(|bound| bound.name == name)
                            }),
                        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
                    }),
                Kind::Node(
                    Node::Fn
                    | Node::Struct
                    | Node::Enum
                    | Node::Union
                    | Node::Trait
                    | Node::TypeAlias
                    | Node::Impl,
                ) => {
                    let list = child(tree, scope, Kind::Node(Node::GenericParamList))?;
                    self.elements.children(tree.elements, list).find(|each| {
                        kind(tree, *each) == Kind::Node(Node::TypeParam) && named(*each)
                    })
                }
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
            }
        })
    }

    fn holder(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
        self.cells.node_id(tree.file, holder(tree, at))
    }
}
