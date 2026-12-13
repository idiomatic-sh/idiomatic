//! The `assigns` relation of the language: the string whose value is known that an assignment binds to a single name, linked to the
//! name and the string, owned by the function it is in or the file's start.

use crate::domain::literal_facts::interface::LiteralValues as _;

use crate::domain::model_view::interface::BuildModel as _;

use crate::domain::node::interface::{NodeIdentity as _, NodeLookup as _};
use crate::domain::node::interface::{NodePositions as _, NodeRows as _};
use crate::domain::node_categories::interface::NodeCategories as _;
use crate::domain::nodes::types::Node;
use ryo_language::TreeRead as _;

use crate::domain::relations::types::PythonFile;
use crate::domain::syntax::types::Kind;

use crate::domain::literal_facts::types::StringValue;

use crate::domain::model_view::types::ModelPart;

use crate::domain::node::types::Numbered;
use ruff_python_ast::AnyNodeRef;

/// Reads the `assigns` rows of one Python file from its syntax tree.
pub(crate) struct AssignsItem<I>(core::marker::PhantomData<I>);

// The engine fills `assigns` from the walked file: the string a single name is bound to, once.
ryo_language::fills! {
    AssignsItem<I> => ryo_language::Assigns, file('f, PythonFile<'f, I>) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Assigns as ryo_language::RelationsItem>::Row;
        let children = file.children;
        file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        let scope_of = &file.model.lexical.scope_of;
        // Find the nearest function or lambda for a binding.
        let function_owner = |id| {
            let tree = file.syntax.tree;
            let mut scope = file.nodes.scope_id(&file.syntax, scope_of, id);
            loop {
                let place = file.nodes.place_of_id(tree, scope);
                let node = place.and_then(|place| {
                    tree.nodes
                        .get(usize::from(file.nodes.index_of(place)))
                        .copied()
                });
                if matches!(
                    node,
                    Some(AnyNodeRef::StmtFunctionDef(_) | AnyNodeRef::ExprLambda(_))
                ) {
                    return scope;
                }
                let up = place
                    .and_then(|place| scope_of.get(usize::from(file.nodes.index_of(place))))
                    .map_or(ryo_language::Position::from(0), |&up| {
                        file.nodes.table_id(tree.segments, up)
                    });
                if up == scope {
                    return scope;
                }
                scope = up;
            }
        };
        let joined = &mut file.buffers.text;
        let expressions = &mut file.buffers.positions;
        for kind in [Node::Assign, Node::AnnAssign, Node::NamedExpr] {
            for Numbered { id, .. } in file.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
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
                let known = file.nodes.place_of_id(file.syntax.tree, value)
                    .and_then(|place| file.syntax.tree.nodes.get(usize::from(file.nodes.index_of(place))).copied()).and_then(|node| file.literals.string_value(node, joined))
                    .is_some_and(|text| matches!(text, StringValue::Known(_)));
                if !known {
                    continue;
                }
                let owner = function_owner(id);
                for &binding in expressions.iter().take(targets) {
                    if crate::domain::syntax::service::kind_of((file.syntax.table).kind_of(binding)) != Kind::Node(Node::Name) {
                        continue;
                    }
                    rows.write(Row {
                        occurrence: file.nodes.node_cell(&file.syntax, id),
                        binding: file.nodes.node_cell(&file.syntax, binding),
                        value: file.nodes.node_cell(&file.syntax, value),
                        owner: file.nodes.node_cell(&file.syntax, owner),
                        file: file.syntax.file,
                        span: file.nodes.span_at(&file.syntax, value),
                    });
                }
            }
        }
    }
}
