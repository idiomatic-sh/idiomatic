//! Implementation of `Resolutions`: finds plain type names and enclosing declaration holders.

use super::interface::Resolutions;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::{Cells as _, CellsService, NodeId, Position};

/// Stateless service implementing `Resolutions`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ResolutionsService;

impl Resolutions for ResolutionsService {
    fn plain_type_name(&self, tree: &TypeScriptFile<'_>, at: Position) -> Option<Position> {
        if SyntaxReadingService.kind(tree, at) != Kind::Node(Node::TSTypeReference) {
            return None;
        }
        NameFactsService
            .nodes(tree, at)
            .next()
            .filter(|name| SyntaxReadingService.kind(tree, *name) == Kind::Node(Node::Identifier))
    }

    fn holder(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId {
        let mut above = at;
        while SyntaxReadingService.parent(tree, above) != above {
            above = SyntaxReadingService.parent(tree, above);
            if matches!(
                SyntaxReadingService.kind(tree, above),
                Kind::Node(
                    Node::ClassDeclaration
                        | Node::TSInterfaceDeclaration
                        | Node::TSTypeAliasDeclaration
                        | Node::TSEnumDeclaration
                        | Node::FunctionDeclaration
                        | Node::MethodDefinition
                )
            ) {
                return CellsService.node_id(tree.file, above);
            }
        }
        CellsService.node_id(tree.file, above)
    }
}
