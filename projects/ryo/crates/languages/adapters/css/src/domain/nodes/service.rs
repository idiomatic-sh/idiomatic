//! CSS node categories and ownership across nested component values.

use super::interface::{NodeReads, Nodes};
use super::types::{Category, Node};
use ryo_language::{Instruments, NameText, PointName, Position};

/// Reads CSS nodes with the provider's syntax view and measuring kit.
#[derive(Clone, Debug)]
pub(crate) struct NodesService<V, I> {
    /// Reads syntax positions and decoded token text.
    view: V,
    /// Measures emission of one file's rows.
    instruments: I,
}

impl<V, I: Instruments> NodesService<V, I> {
    /// Bind the provider's view and kit once for all files.
    pub(crate) const fn new(view: V, instruments: I) -> Self {
        Self { view, instruments }
    }
}

impl<V, I: Instruments> Nodes for NodesService<V, I> {
    type View = V;

    fn category(&self, node: Node) -> Category {
        match node {
            Node::Stylesheet => Category::Stylesheet,
            Node::QualifiedRule | Node::AtRule => Category::Rule,
            Node::Declaration => Category::Declaration,
            Node::Function | Node::SimpleBlock => Category::ComponentValue,
        }
    }

    fn owner<'a, S>(&self, syntax: &S, at: Position) -> Position
    where
        V: NodeReads<'a, S>,
    {
        let mut place = self.view.parent_of(syntax, at);
        while let Some(node) = self.view.node_at(syntax, place)
            && self.category(node) == Category::ComponentValue
        {
            let next = self.view.parent_of(syntax, place);
            if next == place {
                break;
            }
            place = next;
        }
        place
    }

    fn emit_owned_string_rows<'a, S>(
        &self,
        syntax: &S,
        mut emit: impl FnMut(Position, Position, NameText<'a>),
    ) where
        V: NodeReads<'a, S>,
    {
        let selected = self.view.string_positions(syntax);
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_owned_string_rows)
        )));
        for &id in selected {
            if let Some(payload) = self.view.decoded_string(syntax, id) {
                emit(id, self.owner(syntax, id), payload);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
