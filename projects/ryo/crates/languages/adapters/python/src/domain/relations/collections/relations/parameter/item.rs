//! The `parameter` relation of the language: each parameter of a function or a lambda, in its place, by how it takes its argument;
//! the markers `/` and `*` are no parameters.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Parameter;

/// Reads the `parameter` rows of one Python file from its syntax tree.
pub(super) struct ParameterItem<I, G, W, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker projection.
    writer: W,
}

impl<I, G, W, Voc> ParameterItem<I, G, W, Voc> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G, writer: W) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
            writer,
        }
    }
}

ryo_language::fills! {
    ParameterItem<I, G: NodeServicePort, W: NameFactsServicePort, Voc: NameBatchServicePort> => Parameter, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Parameter as ryo_language::RelationsItem>::Row;
            let memo = &mut file.model.words.get_mut().fixed;
            for Numbered { id, node } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Arg)) {
                let AnyNodeRef::Parameter(parameter) = node else {
                    continue;
                };
                let crate::domain::name_facts::types::ParameterPlaceMatch::Placed(place) =
                    owner.writer.parameter_place(&file.syntax, id)
                else {
                    continue;
                };
                if parameter.name.id.is_empty() {
                    continue;
                }
                rows.write(Row {
                    id: owner.nodes.node_cell(&file.syntax, id),
                    kind: place.kind,
                    refinement: owner.spelling.fixed_word(words, memo, ryo_language::NameText::from(place.word.0)),
                    name: owner.spelling.word(words, ryo_language::NameText::from(parameter.name.id.as_str())),
                    ordinal: place.ordinal,
                    owner: owner.nodes.node_cell(&file.syntax, place.callable),
                    file: file.syntax.file,
                    span: owner.nodes.span_at(&file.syntax, id),
                });
            }
        }
}
