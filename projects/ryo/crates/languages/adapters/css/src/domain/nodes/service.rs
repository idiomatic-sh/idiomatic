//! CSS node categories and ownership across nested component values.

use super::types::StringBatch;
use super::types::{Category, Node};
use ryo_language::{Instruments, NameText, PointName, Position};

/// The standard's category of `node`: a rule, a declaration, a component value, or the stylesheet.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn category(node: Node) -> Category {
    match node {
        Node::Stylesheet => Category::Stylesheet,
        Node::QualifiedRule | Node::AtRule => Category::Rule,
        Node::Declaration => Category::Declaration,
        Node::Function | Node::SimpleBlock => Category::ComponentValue,
    }
}

/// Nearest enclosing rule, declaration, or stylesheet.
#[must_use = "the resolved owner belongs to the selected occurrence"]
pub(crate) fn owner(
    at: Position,
    parent: impl Fn(Position) -> Position,
    node_at: impl Fn(Position) -> Option<Node>,
) -> Position {
    let mut place = parent(at);
    while node_at(place).is_some_and(|node| category(node) == Category::ComponentValue) {
        let next = parent(place);
        if next == place {
            break;
        }
        place = next;
    }
    place
}

/// Emit decoded strings with their enclosing owners in one file batch.
/// The measurement includes the emission callback for every decoded candidate.
pub(crate) fn emit_owned_string_rows<'a>(
    batch: &StringBatch<'_, impl Instruments>,
    decoded: impl Fn(Position) -> Option<NameText<'a>>,
    parent: impl Fn(Position) -> Position,
    node_at: impl Fn(Position) -> Option<Node>,
    mut emit: impl FnMut(Position, Position, NameText<'a>),
) {
    let StringBatch {
        instruments,
        selected,
    } = *batch;
    let mark = instruments.enter(PointName::from(concat!(
        module_path!(),
        stringify!(::),
        stringify!(emit_owned_string_rows)
    )));
    for &id in selected {
        if let Some(payload) = decoded(id) {
            emit(id, owner(id, &parent, &node_at), payload);
        }
    }
    instruments.leave(mark, &[]);
}
