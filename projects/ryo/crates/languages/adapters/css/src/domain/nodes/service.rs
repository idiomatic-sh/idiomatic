//! CSS node categories and ownership across nested component values.

use super::interface::Nodes;
use super::types::{Category, Node};
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::Syntax;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::TreeRead as _;
use ryo_language::{Instruments, NameText, PointName, Position};

/// Reads CSS nodes with the provider's syntax view and measuring kit.
#[derive(Clone, Debug)]
pub(crate) struct NodesService<V, I> {
    /// Reads syntax positions and decoded token text.
    view: V,
    /// Measures emission of one file's rows.
    instruments: I,
}

impl<V: FileView, I: Instruments> NodesService<V, I> {
    /// Bind the provider's view and kit once for all files.
    pub(crate) const fn new(view: V, instruments: I) -> Self {
        Self { view, instruments }
    }
}

impl<V: FileView, I: Instruments> Nodes for NodesService<V, I> {
    fn category(&self, node: Node) -> Category {
        match node {
            Node::Stylesheet => Category::Stylesheet,
            Node::QualifiedRule | Node::AtRule => Category::Rule,
            Node::Declaration => Category::Declaration,
            Node::Function | Node::SimpleBlock => Category::ComponentValue,
        }
    }

    fn owner(&self, syntax: &Syntax<'_, impl Instruments>, at: Position) -> Position {
        let mut place = self.view.parent(syntax, at);
        while let Kind::Node(node) = self.view.kind(syntax, place)
            && self.category(node) == Category::ComponentValue
        {
            let next = self.view.parent(syntax, place);
            if next == place {
                break;
            }
            place = next;
        }
        place
    }

    fn emit_owned_string_rows<'a>(
        &self,
        syntax: &Syntax<'a, impl Instruments>,
        mut emit: impl FnMut(Position, Position, NameText<'a>),
    ) {
        let selected = syntax
            .table
            .ids_of_kind(kind_bits(Kind::Token(Token::String)));
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_owned_string_rows)
        )));
        for &id in selected {
            if let Some(payload) = self.view.decoded(syntax, id) {
                emit(id, self.owner(syntax, id), payload);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
