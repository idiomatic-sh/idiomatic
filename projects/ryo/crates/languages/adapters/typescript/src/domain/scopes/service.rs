//! Implementation of `Scopes`: lexical environments and declared function names in TypeScript trees.

use super::interface::Scopes;
use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::{OPEN_COMPUTED, OPEN_PARAMETERS, PROPERTY_SEPARATOR};
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::name_facts::types::TokenSpelling;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Cells as _, CellsService, NodeId, Position, Symbol};

/// Stateless service implementing `Scopes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScopesService;

impl Scopes for ScopesService {
    fn opens(&self, kind: Kind) -> LexicalScope {
        if matches!(
            kind,
            Kind::Node(
                Node::Program
                    | Node::FunctionDeclaration
                    | Node::FunctionExpression
                    | Node::ArrowFunctionExpression
                    | Node::ClassDeclaration
                    | Node::ClassExpression
                    | Node::TSDeclareFunction
                    | Node::TSEmptyBodyFunctionExpression
                    | Node::TSModuleDeclaration
                    | Node::TSModuleBlock
                    | Node::BlockStatement
                    | Node::CatchClause
                    | Node::ForStatement
                    | Node::ForInStatement
                    | Node::ForOfStatement
                    | Node::StaticBlock
            )
        ) {
            LexicalScope::Opens
        } else {
            LexicalScope::Continues
        }
    }

    fn enclosing(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position {
        let mut above = SyntaxReadingService.parent(tree, at);
        while above != SyntaxReadingService.parent(tree, above)
            && self.opens(SyntaxReadingService.kind(tree, above)) == LexicalScope::Continues
        {
            above = SyntaxReadingService.parent(tree, above);
        }
        above
    }

    fn owner(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId {
        CellsService.node_id(tree.file, self.enclosing(tree, at))
    }

    fn function_form(&self, tree: &TypeScriptFile<'_>, at: Position) -> Declaredness {
        match SyntaxReadingService.kind(tree, at) {
            Kind::Node(Node::FunctionDeclaration | Node::TSDeclareFunction) => {
                Declaredness::Function
            }
            Kind::Node(Node::FunctionExpression | Node::TSEmptyBodyFunctionExpression) => {
                let holder = SyntaxReadingService.parent(tree, at);
                let method = match SyntaxReadingService.kind(tree, holder) {
                    Kind::Node(Node::MethodDefinition | Node::TSAbstractMethodDefinition) => true,
                    Kind::Node(Node::Property) => NameFactsService
                        .token(tree, holder, TokenSpelling(PROPERTY_SEPARATOR))
                        .is_none(),
                    Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => false,
                };
                if !method {
                    return Declaredness::Expression;
                }
                let key = NameFactsService.nodes(tree, holder).next().filter(|key| {
                    NameFactsService
                        .token(tree, holder, TokenSpelling(OPEN_COMPUTED))
                        .is_none()
                        && matches!(
                            SyntaxReadingService.kind(tree, *key),
                            Kind::Node(Node::Identifier | Node::PrivateIdentifier)
                        )
                });
                Declaredness::Method(key)
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => {
                Declaredness::Expression
            }
        }
    }

    fn function_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        match self.function_form(tree, at) {
            Declaredness::Method(key) => key.map_or_else(
                || NameFactsService.unknown(),
                |key| NameFactsService.identifier(tree, symbols, key),
            ),
            Declaredness::Expression => NameFactsService.unknown(),
            Declaredness::Function => NameFactsService
                .name_before(
                    tree,
                    at,
                    NameFactsService.token(tree, at, TokenSpelling(OPEN_PARAMETERS)),
                )
                .map_or_else(
                    || NameFactsService.unknown(),
                    |name| NameFactsService.identifier(tree, symbols, name),
                ),
        }
    }
}
