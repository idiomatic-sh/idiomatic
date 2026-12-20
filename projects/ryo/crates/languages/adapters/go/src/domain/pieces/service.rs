//! Implementation of `PiecesServicePort`: recording and arranging `go/ast` nodes and `go/token` lexemes.

use super::interface::{NodePiecesServicePort, PieceOrderingServicePort, PiecesServicePort};
use super::types::{AstPieces, Lexeme, PieceOrder, Placed};
use crate::domain::grammar::interface::GrammarSpanServicePort;
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use std::cmp::Reverse;
/// Record syntax pieces and order each finished file.
#[derive(Clone, Debug)]
pub(super) struct PiecesService<I, G> {
    /// Worker measurement handle.
    instruments: I,
    /// Source positions and syntax from the concrete Go tree.
    grammar: G,
}

impl<I: Instruments, G: GrammarSpanServicePort> PiecesService<I, G> {
    /// Retain the worker's collaborators and measurement handle.
    pub(super) const fn new(instruments: I, grammar: G) -> Self {
        Self {
            instruments,
            grammar,
        }
    }
}

impl<I: Instruments, G: GrammarSpanServicePort> NodePiecesServicePort for PiecesService<I, G> {
    fn node(&self, pieces: &mut AstPieces, kind: Node, from: ByteIndex, to: ByteIndex) {
        let order = PieceOrder(TableOrdinal::from_index(pieces.nodes.len()).0);
        pieces.nodes.push(Placed {
            kind,
            start: from,
            end: to,
            order,
        });
    }

    fn over(&self, pieces: &mut AstPieces, tree: &Concrete<'_>, kind: Node, at: Index) {
        self.node(
            pieces,
            kind,
            self.grammar.start(tree, at),
            self.grammar.ending(tree, at),
        );
    }
}
impl<I: Instruments, G: GrammarSpanServicePort> PiecesServicePort for PiecesService<I, G> {
    fn token(&self, pieces: &mut AstPieces, kind: Token, from: ByteIndex, to: ByteIndex) {
        pieces.lexemes.push(Lexeme {
            kind,
            span: from..to,
        });
    }
}

impl<I: Instruments, G: GrammarSpanServicePort> PieceOrderingServicePort for PiecesService<I, G> {
    fn arrange(&self, pieces: &mut AstPieces) {
        // Preserve the published replay point for this file-wide pass.
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PieceArranger.arrange)
        )));
        pieces
            .nodes
            .sort_unstable_by_key(|each| (each.start, Reverse(each.end), each.order));
        self.instruments.leave(mark, &[]);
    }
}
