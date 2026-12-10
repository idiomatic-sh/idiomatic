//! Implementation of `StringLiterals`: finds readable string literal tokens.

use super::interface::StringLiterals;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, is_inside, kind, parent};
use crate::domain::syntax::types::{Containment, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{Position, Tree};

/// Stateless service implementing `StringLiterals`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StringLiteralsService;

impl StringLiterals for StringLiteralsService {
    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position> {
        let written = kind(tree, at);
        if written == Kind::Node(Node::Literal) {
            return child(tree, at, Kind::Token(Token::String));
        }
        if written != Kind::Token(Token::String) {
            return None;
        }
        let holder = kind(tree, parent(tree, at));
        let read = holder == Kind::Node(Node::CfgAtom)
            || holder == Kind::Node(Node::Abi)
            || (holder == Kind::Node(Node::TokenTree)
                && is_inside(tree, at, Kind::Node(Node::Attr)) == Containment::Inside);
        read.then_some(at)
    }
}
