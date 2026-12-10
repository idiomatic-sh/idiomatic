//! The `visibilities` service: free functions named by verb that read the declarations a visibility is written on, each by the node
//! its `defines` row is known by, with no IO and no ports.

use super::types::Declaring;
use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;

use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, end, kind, parent, start};
use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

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

/// Stateless service implementing `Visibilities`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct VisibilitiesService;

impl super::interface::Visibilities for VisibilitiesService {
    fn visible<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        visible(tree, at)
    }
}
