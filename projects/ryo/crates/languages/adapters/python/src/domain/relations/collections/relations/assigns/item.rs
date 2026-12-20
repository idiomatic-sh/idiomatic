//! The `assigns` relation of the language: the string whose value is known that an assignment binds to a single name, linked to the
//! name and the string, owned by the function it is in or the file's start.
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::ModelPart;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Assigns;
use ryo_language::Position;
use std::sync::Arc;

/// Reads the `assigns` rows of one Python file from its syntax tree.
pub(super) struct AssignsItem<I, M, G, C, Lit> {
    /// Semantic stages selected by the provider.
    view: Arc<M>,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Selected literal decoder.
    literals: Lit,
    /// Expression selection bound to this worker.
    children: C,
}

impl<M, I, G, C, Lit> AssignsItem<I, M, G, C, Lit> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        view: Arc<M>,
        instruments: I,
        nodes: G,
        literals: Lit,
        children: C,
    ) -> Self {
        Self {
            view,
            instruments,
            nodes,
            literals,
            children,
        }
    }
}

ryo_language::fills! {
    AssignsItem<I,M: ModelViewServicePort, G: NodeServicePort, C: NodeCategoriesServicePort, Lit: LiteralFactsServicePort> => Assigns, file<'f>(PythonFile<'f>) |file, _words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Assigns as ryo_language::RelationsItem>::Row;
            let children = &owner.children;
            owner.view.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            let scope_of = &file.model.lexical.scope_of;
            let joined = &mut file.buffers.text;
            let expressions = &mut file.buffers.positions;
            for kind in [Node::Assign, Node::AnnAssign, Node::NamedExpr] {
                for Numbered { id, .. } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                    expressions.0.clear();
                    expressions.0.extend(children.expressions_of(&file.syntax, id));
                    let count = expressions.0.len();
                    let (targets, value) = if kind == Node::Assign {
                        (count.saturating_sub(1), count.saturating_sub(1))
                    } else if kind == Node::AnnAssign && count == 3 {
                        (1, 2)
                    } else if kind == Node::NamedExpr {
                        (1, 1)
                    } else {
                        (0, 0)
                    };
                    let Some(&value) = expressions.0.get(value) else {
                        continue;
                    };
                    let known = Option::from(owner.nodes.place_of_id(file.syntax.tree, value))
                        .and_then(|place| file.syntax.tree.nodes.get(usize::from(owner.nodes.index_of(place))).copied())
                        .and_then(|node| Option::from(owner.literals.string_value(node, joined)))
                        .is_some_and(|text| matches!(text, StringValue::Known(_)));
                    if !known {
                        continue;
                    }
                    let function = {
                        let tree = file.syntax.tree;
                        let mut scope = owner.nodes.scope_id(&file.syntax, scope_of, id);
                        loop {
                            let place = Option::from(owner.nodes.place_of_id(tree, scope));
                            let node = place.and_then(|place| {
                                tree.nodes
                                    .get(usize::from(owner.nodes.index_of(place)))
                                    .copied()
                            });
                            if matches!(
                                node,
                                Some(AnyNodeRef::StmtFunctionDef(_) | AnyNodeRef::ExprLambda(_))
                            ) {
                                break scope;
                            }
                            let up = place
                                .and_then(|place| {
                                    scope_of.get(usize::from(owner.nodes.index_of(place)))
                                })
                                .map_or(Position::from(0), |&up| {
                                    owner.nodes.table_id(tree.segments, up)
                                });
                            if up == scope {
                                break scope;
                            }
                            scope = up;
                        }
                    };
                    for &binding in expressions.0.iter().take(targets) {
                        if crate::domain::syntax::types::kind_of(ryo_language::Element::from((file.syntax.table,binding)).kind) != Kind::Node(Node::Name) {
                            continue;
                        }
                        rows.write(Row {
                            occurrence: owner.nodes.node_cell(&file.syntax, id),
                            binding: owner.nodes.node_cell(&file.syntax, binding),
                            value: owner.nodes.node_cell(&file.syntax, value),
                            owner: owner.nodes.node_cell(&file.syntax, function),
                            file: file.syntax.file,
                            span: owner.nodes.span_at(&file.syntax, value),
                        });
                    }
                }
            }
        }
}
