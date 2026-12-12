//! Emit parser-normalized spelling without changing lossless source tokens.
use crate::domain::extras::types::Extra as TypedExtra;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node as TypedNode;

use crate::domain::syntax::constants::IDENTIFIERS_INCOMPLETE as INCOMPLETE_IDENTIFIERS;
use crate::domain::syntax::types::Kind as TypedKind;

use ruff_python_ast::AnyNodeRef;
/// Python lexical identifier occurrences.
pub(crate) struct IdentifierItem<I>(core::marker::PhantomData<I>);

// The engine fills `identifier` from the walked file: every row of the file, once.
ryo_language::fills! {
    IdentifierItem<I> => ryo_language::Identifier, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Identifier as ryo_language::RelationsItem>::Row;
        if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(ryo_language::ReportText::from(INCOMPLETE_IDENTIFIERS), ryo_language::Missing::Any);
            return;
        }
        for kind in [TypedKind::Node(TypedNode::Name), TypedKind::Extra(TypedExtra::Identifier)] {
            for Numbered { id, node } in NodeService.nodes_of_kind(&file.syntax, kind) {
                // An identifier with no name is the parser's stand-in for a missing one, and `*` is no name.
                let name = if let AnyNodeRef::ExprName(name) = node {
                    name.id.as_str()
                } else if let AnyNodeRef::Identifier(identifier) = node {
                    identifier.id.as_str()
                } else {
                    continue;
                };
                if name.is_empty() || name == crate::domain::name_facts::constants::EVERYTHING {
                    continue;
                }
                rows.write(Row {
                    id: NodeService.node_cell(&file.syntax, id),
                    name: NodeService.word(words, ryo_language::NameText::from(name)),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
        // Names in embedded segments (the expression of a string read as a type), which the
        // table's list by kind does not hold: each by its place after the file's own nodes.
        let tree = file.syntax.tree;
        let first = tree.segments.first().map_or(tree.nodes.len(), |segment| usize::from(NodeService.index_of(segment.first)));
        for (place, node) in tree.nodes.iter().enumerate().skip(first) {
            let name = if let AnyNodeRef::ExprName(name) = node {
                name.id.as_str()
            } else if let AnyNodeRef::Identifier(identifier) = node {
                identifier.id.as_str()
            } else {
                continue;
            };
            if name.is_empty() || name == crate::domain::name_facts::constants::EVERYTHING {
                continue;
            }
            let id = NodeService.table_id(tree.segments, ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX)));
            rows.write(Row {
                id: NodeService.node_cell(&file.syntax, id),
                name: NodeService.word(words, ryo_language::NameText::from(name)),
                file: file.syntax.file,
                span: NodeService.span_at(&file.syntax, id),
            });
        }
    }
}
