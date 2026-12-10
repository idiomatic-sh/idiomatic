//! Implementation of `Arguments`: reads call arguments from a TypeScript syntax tree.

use super::interface::Arguments;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NO_SYMBOL, Position, Symbol};

/// Stateless service implementing `Arguments`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ArgumentsService;

impl Arguments for ArgumentsService {
    fn arguments_of<'a>(
        &self,
        tree: &'a TypeScriptFile<'_>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        NameFactsService
            .nodes(tree, call)
            .skip(1)
            .filter(move |each| {
                SyntaxReadingService.kind(tree, *each)
                    != Kind::Node(Node::TSTypeParameterInstantiation)
            })
    }

    fn passed(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        argument: Position,
    ) -> Symbol {
        let mut current = argument;
        while SyntaxReadingService.kind(tree, current) == Kind::Node(Node::SpreadElement) {
            match NameFactsService.nodes(tree, current).next() {
                Some(inner) => current = inner,
                None => return NO_SYMBOL,
            }
        }
        if SyntaxReadingService.kind(tree, current) == Kind::Node(Node::Identifier) {
            NameFactsService.identifier(tree, symbols, current)
        } else {
            NO_SYMBOL
        }
    }
}
