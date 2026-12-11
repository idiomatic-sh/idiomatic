//! Implementation of `Pieces`: recording and arranging `go/ast` nodes and `go/token` lexemes.

use ryo_language::NameText;

use super::interface::Pieces;
use super::types::{AstPieces, DecodedAt, Lexeme, PieceOrder, Placed};
use crate::domain::grammar::interface::Grammar as _;
use crate::domain::grammar::service::GrammarService;
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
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

    fn over(&self, pieces: &mut AstPieces, tree: &Concrete<'_>, kind: Node, at: Index) {
        self.node(
            pieces,
            kind,
            GrammarService.start(tree, at),
            GrammarService.ending(tree, at),
        );
    }

    fn token(&self, pieces: &mut AstPieces, kind: Token, from: ByteIndex, to: ByteIndex) {
        pieces.lexemes.push(Lexeme {
            kind,
            start: from,
            end: to,
            decoded: None,
        });
    }

    fn string(&self, pieces: &mut AstPieces, from: ByteIndex, to: ByteIndex, value: NameText<'_>) {
        let before = u32::try_from(pieces.decoded.0.len()).unwrap_or(u32::MAX);
        pieces.decoded.0.push_str(<&str>::from(value));
        let after = u32::try_from(pieces.decoded.0.len()).unwrap_or(u32::MAX);
        let decoded =
            std::num::NonZeroU32::new(before.saturating_add(1_u32)).map(|from_plus_one| {
                DecodedAt {
                    from_plus_one,
                    to: ByteIndex(after),
                }
            });
        pieces.lexemes.push(Lexeme {
            kind: Token::String,
            start: from,
            end: to,
            decoded,
        });
    }

    fn value_of<'a>(&self, pieces: &'a AstPieces, lexeme: &Lexeme) -> Option<NameText<'a>> {
        let at = lexeme.decoded?;
        let from =
            usize::try_from(at.from_plus_one.get().saturating_sub(1_u32)).unwrap_or(usize::MAX);
        let to = usize::try_from(at.to.0).unwrap_or(usize::MAX);
        pieces.decoded.0.get(from..to).map(NameText::from)
    }

    fn arrange(&self, pieces: &mut AstPieces) {
        pieces
            .nodes
            .sort_unstable_by_key(|each| (each.start, std::cmp::Reverse(each.end), each.order));
    }
}
