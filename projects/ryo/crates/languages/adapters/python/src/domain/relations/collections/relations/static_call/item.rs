//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the
//! unknown value of a dynamic callee.

use crate::domain::model_view::interface::BuildModel as _;

use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;

use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use crate::types::IndexedFile;

use crate::domain::model_view::types::ModelPart;

use crate::domain::unresolved_names::types::Dottedness;

use crate::domain::node::types::Numbered;
use ruff_python_ast::AnyNodeRef;

/// Reads the `static-call` rows of one Python file from its syntax tree.
pub(super) struct StaticCallItem<I, G, C, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Expression selection bound to this worker.
    children: C,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G, C>
    StaticCallItem<I, G, C, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G, children: C) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
            children,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    C: NodeCategoriesServicePort,
> ryo_language::FillItem for StaticCallItem<I, G, C, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::StaticCall;
    ryo_language::fills! {
        method StaticCallItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::StaticCallRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::StaticCall as ryo_language::RelationsItem>::Row;
            let children = &self.children;
            file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            let scope_of = &file.model.lexical.scope_of;
            let names = &mut file.buffers.text;
            for Numbered { id, node } in self.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Call)) {
                let Some(callee) = children.expressions_of(&file.syntax, id).next() else {
                    continue;
                };
                let AnyNodeRef::ExprCall(call) = node else {
                    continue;
                };
                names.0.clear();
                let target = if NameFactsService.dotted(&call.func, names) == Dottedness::Dotted {
                    self.spelling.word(words, ryo_language::NameText::from(names.0.as_ref()))
                } else {
                    UnresolvedNamesService.unknown(Unresolved::DynamicCallee)
                };
                rows.write(Row {
                    occurrence: self.nodes.node_cell(&file.syntax, id),
                    owner: self.nodes.node_cell(&file.syntax, self.nodes.scope_id(&file.syntax, scope_of, id)),
                    target,
                    file: file.syntax.file,
                    span: self.nodes.span_at(&file.syntax, callee),
                });
            }
        }
    }
}
