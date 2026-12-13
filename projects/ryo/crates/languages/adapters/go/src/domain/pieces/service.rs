//! Implementation of `Pieces`: recording and arranging `go/ast` nodes and `go/token` lexemes.

use super::interface::Pieces;
use super::types::{AstPieces, Lexeme, PieceOrder, Placed};
use crate::domain::grammar::types::ByteIndex;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

/// Stateless service implementing `Pieces`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PiecesService;

impl Pieces for PiecesService {
    fn node(&self, pieces: &mut AstPieces, kind: Node, from: ByteIndex, to: ByteIndex) {
        let order = PieceOrder(u32::try_from(pieces.nodes.len()).unwrap_or(u32::MAX));
        pieces.nodes.push(Placed {
            kind,
            start: from,
            end: to,
            order,
        });
    }

    fn token(&self, pieces: &mut AstPieces, kind: Token, from: ByteIndex, to: ByteIndex) {
        pieces.lexemes.push(Lexeme {
            kind,
            span: from..to,
        });
    }

    type Arranger<I: ryo_language::Instruments> = super::types::PieceArranger<I>;
    fn arranger<I>(&self, instruments: I) -> Self::Arranger<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::PieceArranger { instruments }
    }
}
impl<I: ryo_language::Instruments> super::interface::ArrangePieces
    for super::types::PieceArranger<I>
{
    fn arrange(&self, pieces: &mut AstPieces) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PieceArranger.arrange)
            )));
        pieces
            .nodes
            .sort_unstable_by_key(|each| (each.start, std::cmp::Reverse(each.end), each.order));
        self.instruments.leave(mark, &[]);
    }
}
