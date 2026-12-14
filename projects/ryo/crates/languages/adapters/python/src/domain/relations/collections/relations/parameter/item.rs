//! The `parameter` relation of the language: each parameter of a function or a lambda, in its place, by how it takes its argument;
//! the markers `/` and `*` are no parameters.

use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;

/// Reads the `parameter` rows of one Python file from its syntax tree.
pub(crate) struct ParameterItem<I, G, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker projection.
    writer: W,
}

impl<I, G, W> ParameterItem<I, G, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, nodes: G, writer: W) -> Self {
        Self {
            instruments,
            nodes,
            writer,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    W: crate::domain::name_facts::interface::WriteNameFacts,
> crate::domain::model_view::interface::PythonFill<I> for ParameterItem<I, G, W>
{
    type Relation = ryo_language::Parameter;
    ryo_language::fills! {
        bound ParameterItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Parameter as ryo_language::RelationsItem>::Row;
            let memo = &mut file.model.words.get_mut().fixed;
            for Numbered { id, node } in self.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Arg)) {
                let AnyNodeRef::Parameter(parameter) = node else {
                    continue;
                };
                let Some(place) = self.writer.parameter_place(&file.syntax, id) else {
                    continue;
                };
                if parameter.name.id.is_empty() {
                    continue;
                }
                rows.write(Row {
                    id: self.nodes.node_cell(&file.syntax, id),
                    kind: place.kind,
                    refinement: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(place.word.0)),
                    name: self.nodes.word(words, ryo_language::NameText::from(parameter.name.id.as_str())),
                    ordinal: place.ordinal,
                    owner: self.nodes.node_cell(&file.syntax, place.callable),
                    file: file.syntax.file,
                    span: self.nodes.span_at(&file.syntax, id),
                });
            }
        }
    }
}
