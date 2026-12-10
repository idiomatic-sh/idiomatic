//! Implementation of `Imports`: reads TypeScript import bindings and module specifiers.

use super::interface::Imports;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::REQUIRE;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Stateless service implementing `Imports`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ImportsService;

impl Imports for ImportsService {
    fn imports<'a>(
        &self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let bound = move |child: &Position| {
            matches!(
                SyntaxReadingService.kind(tree, *child),
                Kind::Node(
                    Node::ImportSpecifier
                        | Node::ImportDefaultSpecifier
                        | Node::ImportNamespaceSpecifier
                )
            )
        };
        let empty = NameFactsService.nodes(tree, at).find(bound).is_none();
        NameFactsService
            .nodes(tree, at)
            .filter(bound)
            .chain(empty.then_some(at))
    }

    fn import_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        if matches!(
            SyntaxReadingService.kind(tree, at),
            Kind::Node(Node::ImportExpression | Node::CallExpression)
        ) {
            return NameFactsService.unknown();
        }
        NameFactsService
            .nodes(tree, at)
            .filter(|child| SyntaxReadingService.kind(tree, *child) == Kind::Node(Node::Identifier))
            .last()
            .map_or_else(
                || NameFactsService.unknown(),
                |name| NameFactsService.identifier(tree, symbols, name),
            )
    }

    fn import_source(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Option<Symbol> {
        if SyntaxReadingService.kind(tree, at) == Kind::Node(Node::CallExpression) {
            let mut parts = NameFactsService.nodes(tree, at);
            let callee = parts.next()?;
            if SyntaxReadingService.kind(tree, callee) != Kind::Node(Node::Identifier)
                || NameFactsService.text(tree, callee).0 != REQUIRE
            {
                return None;
            }
            return Some(
                parts
                    .next()
                    .and_then(|source| NameFactsService.string(tree, symbols, source))
                    .unwrap_or_else(|| NameFactsService.unknown()),
            );
        }
        if SyntaxReadingService.kind(tree, at) == Kind::Node(Node::ImportExpression) {
            return Some(
                NameFactsService
                    .nodes(tree, at)
                    .next()
                    .and_then(|source| NameFactsService.string(tree, symbols, source))
                    .unwrap_or_else(|| NameFactsService.unknown()),
            );
        }
        NameFactsService
            .nodes(tree, at)
            .find_map(|child| NameFactsService.string(tree, symbols, child))
    }
}
