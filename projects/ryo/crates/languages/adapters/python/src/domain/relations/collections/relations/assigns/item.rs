//! The `assigns` relation of the language: the string whose value is known that an assignment binds to a single name, linked to the
//! name and the string, owned by the function it is in or the file's start.

use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_view::interface::BuildModel as _;

use crate::domain::node::interface::NodeIndexServicePort as _;
use crate::domain::node::interface::{ExpressionChildren as _, NodeServicePort as _};
use crate::domain::node::service::NodeService;
use crate::domain::nodes::types::Node;
use ryo_language::TreeRead as _;

use crate::domain::model_view::types::PythonWalk;
use crate::domain::syntax::types::Kind;

use crate::domain::literal_facts::types::StringValue;

use crate::domain::model_view::types::ModelPart;

use crate::domain::node::types::Numbered;
use ruff_python_ast::AnyNodeRef;

/// Reads the `assigns` rows of one Python file from its syntax tree.
pub(crate) struct AssignsItem<I>(core::marker::PhantomData<I>);

// The engine fills `assigns` from the walked file: the string a single name is bound to, once.
ryo_language::fills! {
    AssignsItem<I> => ryo_language::Assigns, walk(PythonWalk<I>) |file, _words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::Assigns as ryo_language::RelationsItem>::Row;
        let children = NodeService.children(kit);
        file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        let scope_of = &file.model.lexical.scope_of;
        let joined = &mut file.buffers.text;
        let expressions = &mut file.buffers.positions;
        for kind in [Node::Assign, Node::AnnAssign, Node::NamedExpr] {
            for Numbered { id, .. } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                expressions.clear();
                expressions.extend(children.expressions_of(&file.syntax, id));
                let count = expressions.len();
                let (targets, value) = if kind == Node::Assign {
                    (count.saturating_sub(1), count.saturating_sub(1))
                } else if kind == Node::AnnAssign && count == 3 {
                    (1, 2)
                } else if kind == Node::NamedExpr {
                    (1, 1)
                } else {
                    (0, 0)
                };
                let Some(&value) = expressions.get(value) else {
                    continue;
                };
                let known = NodeService.place_of_id(file.syntax.tree, value)
                    .and_then(|place| file.syntax.tree.nodes.get(usize::from(NodeService.index_of(place))).copied()).and_then(|node| LiteralFactsService.string_value(node, joined))
                    .is_some_and(|text| matches!(text, StringValue::Known(_)));
                if !known {
                    continue;
                }
                let owner = function_owner(&file.syntax, scope_of, id);
                for &binding in expressions.iter().take(targets) {
                    if crate::domain::syntax::service::kind_of((file.syntax.table).kind_of(binding)) != Kind::Node(Node::Name) {
                        continue;
                    }
                    rows.write(Row {
                        occurrence: NodeService.node_cell(&file.syntax, id),
                        binding: NodeService.node_cell(&file.syntax, binding),
                        value: NodeService.node_cell(&file.syntax, value),
                        owner: NodeService.node_cell(&file.syntax, owner),
                        file: file.syntax.file,
                        span: NodeService.span_at(&file.syntax, value),
                    });
                }
            }
        }
    }
}

/// The nearest function or lambda the node `id` is in, or the module, as a table id.
fn function_owner(
    file: &crate::domain::node::types::SyntaxFile<'_, impl ryo_language::Instruments>,
    scope_of: &[ryo_language::Position],
    id: ryo_language::Position,
) -> ryo_language::Position {
    let tree = file.tree;
    let mut scope = NodeService.scope_id(file, scope_of, id);
    loop {
        let place = NodeService.place_of_id(tree, scope);
        let node = place.and_then(|place| {
            tree.nodes
                .get(usize::from(NodeService.index_of(place)))
                .copied()
        });
        if matches!(
            node,
            Some(AnyNodeRef::StmtFunctionDef(_) | AnyNodeRef::ExprLambda(_))
        ) {
            return scope;
        }
        let up = place
            .and_then(|place| scope_of.get(usize::from(NodeService.index_of(place))))
            .map_or(ryo_language::Position::from(0), |&up| {
                NodeService.table_id(tree.segments, up)
            });
        if up == scope {
            return scope;
        }
        scope = up;
    }
}
