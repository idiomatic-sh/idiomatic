//! Implementation of `Prologues`: reads ECMAScript directive prologues from a TypeScript tree.

use super::constants::NO_ARGUMENT;
use super::interface::Prologues;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Position, Symbol};

/// Stateless service implementing `Prologues`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProloguesService;

/// String literal node that forms the entirety of expression statement `at`.
fn literal_of(tree: &TypeScriptFile<'_>, at: Position) -> Option<Position> {
    if SyntaxReadingService.kind(tree, at) != Kind::Node(Node::ExpressionStatement) {
        return None;
    }
    let first = SyntaxReadingService.children(tree, at).next()?;
    if SyntaxReadingService.kind(tree, first) != Kind::Node(Node::Literal) {
        return None;
    }
    SyntaxReadingService
        .children(tree, first)
        .any(|child| SyntaxReadingService.kind(tree, child) == Kind::Token(Token::String))
        .then_some(first)
}

/// Text between the quotes of string literal `literal`, as written.
fn written(
    tree: &TypeScriptFile<'_>,
    symbols: &mut WordSink<'_>,
    literal: Position,
) -> Option<Symbol> {
    let token = SyntaxReadingService
        .children(tree, literal)
        .find(|child| SyntaxReadingService.kind(tree, *child) == Kind::Token(Token::String))?;
    let raw = NameFactsService.text(tree, token).0;
    let inner = raw.get(1..raw.len().checked_sub(1)?)?;
    Some(SyntaxReadingService.derived(symbols, NameText::from(inner)))
}

impl Prologues for ProloguesService {
    fn directive(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Option<Symbol> {
        let literal = literal_of(tree, at)?;
        let enclosing = SyntaxReadingService.parent(tree, at);
        let holds_prologue = match SyntaxReadingService.kind(tree, enclosing) {
            Kind::Node(Node::Program) => true,
            Kind::Node(Node::BlockStatement) => matches!(
                SyntaxReadingService.kind(tree, SyntaxReadingService.parent(tree, enclosing)),
                Kind::Node(
                    Node::FunctionDeclaration
                        | Node::FunctionExpression
                        | Node::ArrowFunctionExpression
                )
            ),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => false,
        };
        if !holds_prologue {
            return None;
        }
        if !NameFactsService
            .nodes(tree, enclosing)
            .take_while(|statement| *statement != at)
            .all(|statement| literal_of(tree, statement).is_some())
        {
            return None;
        }
        written(tree, symbols, literal)
    }

    fn argument(&self, _tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>) -> Symbol {
        SyntaxReadingService.derived(symbols, NameText::from(NO_ARGUMENT))
    }
}
