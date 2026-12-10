//! The `resolutions` service: free functions named by verb that say which declaration binds a type name where it is written, with no IO and
//! no ports.

use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;

use crate::domain::syntax::service::{ancestors, child, kind, last_descendant, name_text};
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
fn holder(tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
    ryo_language::Cells::node_id(
        &ryo_language::CellsService,
        tree.file,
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
            .unwrap_or(ryo_language::Position::from(0)),
    )
}

/// Stateless service implementing `Resolutions`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ResolutionsService;

impl super::interface::Resolutions for ResolutionsService {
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
        holder(tree, at)
    }
}
