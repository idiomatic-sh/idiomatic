//! Resolve unqualified type names in the current file.

use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use ryo_language::{ByteSpan, ResolvesRow};

use crate::domain::syntax::service::{
    ancestors, child, end, kind, kind_bits, last_descendant, name_text, start,
};
use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

/// The one name the path type at `at` writes: a type of a path of a single name, with no qualifier before it.
#[must_use = "discarding the returned value drops computed data"]
fn plain_type_name(tree: &Tree<'_>, at: ryo_language::Position) -> Option<ryo_language::Symbol> {
    let path = child(tree, at, Kind::Node(Node::Path))?;
    let (mut counted, mut only) = (0_i32, ryo_language::NO_SYMBOL);
    ReferencesService.segments(tree, path, &mut |segment| {
        counted += 1_i32;
        only = segment;
    });
    (counted == 1).then_some(only)
}

/// What the scope `scope` binds `name` to, when it does: a type the scope declares, a name a `use` of it brings in, or a type
/// parameter of the item it is.
fn binds(
    tree: &Tree<'_>,
    scope: ryo_language::Position,
    name: ryo_language::Symbol,
) -> Option<ryo_language::Position> {
    let named = |item: ryo_language::Position| {
        child(tree, item, Kind::Node(Node::Name)).and_then(|each| name_text(tree, each))
            == Some(name)
    };
    match kind(tree, scope) {
        Kind::Node(Node::SourceFile | Node::ItemList | Node::StmtList) => {
            ryo_language::ElementReads::children(
                &ryo_language::ElementReadsService,
                tree.elements,
                scope,
            )
            .find_map(|item| match kind(tree, item) {
                Kind::Node(
                    Node::Struct | Node::Enum | Node::Union | Node::TypeAlias | Node::Trait,
                ) => named(item).then_some(item),
                Kind::Node(Node::Use) => (u32::from(item) + 1
                    ..=u32::from(last_descendant(tree, item)))
                    .map(ryo_language::Position::from)
                    .find(|each| {
                        kind(tree, *each) == Kind::Node(Node::UseTree)
                            && DeclarationsService
                                .imported(tree, *each)
                                .is_some_and(|bound| bound.name == name)
                    }),
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
            })
        }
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
            ryo_language::ElementReads::children(
                &ryo_language::ElementReadsService,
                tree.elements,
                list,
            )
            .find(|each| kind(tree, *each) == Kind::Node(Node::TypeParam) && named(*each))
        }
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
    }
}

/// The declaration, import or type parameter that binds `name` where the element at `at` is written: the innermost scope that binds
/// it wins.
#[must_use = "discarding the returned value drops computed data"]
fn binding_of(
    tree: &Tree<'_>,
    at: ryo_language::Position,
    name: ryo_language::Symbol,
) -> Option<ryo_language::Position> {
    ancestors(tree, at).find_map(|scope| binds(tree, scope, name))
}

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
pub(super) struct ResolutionsService<I, V, E, C> {
    /// Kit selected when linking the provider.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read visited syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
}

impl<I: ryo_language::Instruments, V, E, C> ResolutionsService<I, V, E, C> {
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

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort,
    E: ryo_language::ElementReads,
    C: ryo_language::Cells,
> super::interface::ResolutionsServicePort for ResolutionsService<I, V, E, C>
{
    fn resolves_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ResolvesRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ResolutionsService.resolves_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let path_type_kind = kind_bits(Kind::Node(Node::PathType));
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if self.elements.kind_at(tree.elements, at) != path_type_kind {
                continue;
            }
            let Some(name) = self.plain_type_name(&tree, at) else {
                continue;
            };
            let Some(definition) = self.binding_of(&tree, at, name) else {
                continue;
            };
            let owner = self.holder(&tree, at);
            rows.write(ResolvesRow {
                occurrence: self.cells.node_id(tree.file, at),
                owner,
                name: self.view.cell(name, symbols, tree.source, words),
                definition: self.cells.node_id(tree.file, definition),
                file: tree.file,
                span: ByteSpan {
                    start: start(&tree, at),
                    end: end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }

    fn plain_type_name(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        plain_type_name(tree, at)
    }

    fn binding_of(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        binding_of(tree, at, name)
    }

    fn holder(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
        self.cells.node_id(tree.file, holder(tree, at))
    }
}
