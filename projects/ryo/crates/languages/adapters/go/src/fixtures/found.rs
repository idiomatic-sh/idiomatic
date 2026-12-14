//! The nodes of `go/ast` a service of the domain finds over the library's tree of a source, for the cases of the services that build them.

use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::types::{AstPieces, PieceOrder, Placed};

/// The kinds of the nodes of `go/ast` that `build` finds over the library's tree of `source`, in the order it finds them: what one
/// service of the domain finds, and nothing of the others.
///
/// # Panics
///
/// When the source cannot be read, which never happens for a Go file.
#[cfg(test)]
pub(crate) fn found_by(
    source: &'static str,
    build: impl FnOnce(&Concrete<'_>, &mut AstPieces),
) -> String {
    use crate::domain::syntax::service::kind_name;
    use crate::domain::syntax::types::Kind;
    let parsed = crate::outbound::syntax::fixtures::library::concreted(source);
    assert!(
        parsed.is_some(),
        "the source could not be read by tree-sitter-go"
    );
    let Some(tree) = parsed else {
        return String::new();
    };
    let mut pieces = AstPieces::default();
    build(&tree, &mut pieces);
    pieces
        .nodes
        .iter()
        .map(|placed| <&str>::from(kind_name(Kind::Node(placed.kind))))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Locate the last matching construct in preorder in a small Go contract fixture.
pub(crate) fn construct(source: &'static str, form: GrammarForm) -> (Concrete<'static>, Index) {
    let Some(tree) = crate::outbound::syntax::fixtures::library::concreted(source) else {
        panic!("cannot parse {source}")
    };
    let Some(at) = tree
        .nodes
        .iter()
        .rposition(|node| node.form == form)
        .and_then(|index| u32::try_from(index).ok())
    else {
        panic!("missing {form:?} in {source}")
    };
    (tree, Index(at))
}

/// Independent node kinds and byte spans in discovery order.
pub(crate) fn placed(nodes: &[(Node, u32, u32)]) -> AstPieces {
    AstPieces {
        nodes: nodes
            .iter()
            .enumerate()
            .map(|(order, &(kind, start, end))| Placed {
                kind,
                start: ByteIndex(start),
                end: ByteIndex(end),
                order: PieceOrder(u32::try_from(order).unwrap_or(u32::MAX)),
            })
            .collect(),
        ..AstPieces::default()
    }
}
