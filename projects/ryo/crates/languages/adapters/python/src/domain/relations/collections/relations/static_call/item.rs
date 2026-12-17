//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the
//! unknown value of a dynamic callee.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::ModelPart;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameSyntaxServicePort;

use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::unresolved_names::types::{Dottedness, Unresolved};
use ruff_python_ast::AnyNodeRef;
use ryo_language::StaticCall;
use std::sync::Arc;

/// Reads the `static-call` rows of one Python file from its syntax tree.
pub(super) struct StaticCallItem<I, H, M, G, C, Voc> {
    /// Argument and dotted name policy.
    names: H,
    /// Semantic stages selected by the provider.
    view: Arc<M>,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Expression selection bound to this worker.
    children: C,
}

impl<H: NameSyntaxServicePort, M, Voc: NameBatchServicePort, I, G, C>
    StaticCallItem<I, H, M, G, C, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        names: H,
        view: Arc<M>,
        spelling: Voc,
        instruments: I,
        nodes: G,
        children: C,
    ) -> Self {
        Self {
            names,
            view,
            spelling,
            instruments,
            nodes,
            children,
        }
    }
}

ryo_language::fills! {
    StaticCallItem<I,H:NameSyntaxServicePort,M: ModelViewServicePort, G: NodeServicePort, C: NodeCategoriesServicePort, Voc: NameBatchServicePort> => StaticCall, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <StaticCall as ryo_language::RelationsItem>::Row;
            let children = &owner.children;
            owner.view.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            let scope_of = &file.model.lexical.scope_of;
            let names = &mut file.buffers.text;
            for Numbered { id, node } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Call)) {
                let Some(callee) = children.expressions_of(&file.syntax, id).next() else {
                    continue;
                };
                let AnyNodeRef::ExprCall(call) = node else {
                    continue;
                };
                names.0.clear();
                let target = if owner.names.dotted(&call.func, names) == Dottedness::Dotted {
                    owner.spelling.word(words, ryo_language::NameText::from(names.0.as_ref()))
                } else {
                    owner.spelling.unknown(Unresolved::DynamicCallee)
                };
                rows.write(Row {
                    occurrence: owner.nodes.node_cell(&file.syntax, id),
                    owner: owner.nodes.node_cell(&file.syntax, owner.nodes.scope_id(&file.syntax, scope_of, id)),
                    target,
                    file: file.syntax.file,
                    span: owner.nodes.span_at(&file.syntax, callee),
                });
            }
        }
}
