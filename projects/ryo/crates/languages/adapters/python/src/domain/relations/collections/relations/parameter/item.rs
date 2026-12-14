//! The `parameter` relation of the language: each parameter of a function or a lambda, in its place, by how it takes its argument;
//! the markers `/` and `*` are no parameters.

use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;

/// Reads the `parameter` rows of one Python file from its syntax tree.
pub(crate) struct ParameterItem<I>(core::marker::PhantomData<I>);

// The engine fills `parameter` from the walked file: every row of the file, once.
ryo_language::fills! {
    ParameterItem<I> => ryo_language::Parameter, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Parameter as ryo_language::RelationsItem>::Row;
        let memo = &mut file.model.words.get_mut().fixed;
        for Numbered { id, node } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(Node::Arg)) {
            let AnyNodeRef::Parameter(parameter) = node else {
                continue;
            };
            let Some(place) = NameFactsService.parameter_place(&file.syntax, id) else {
                continue;
            };
            if parameter.name.id.is_empty() {
                continue;
            }
            rows.write(Row {
                id: NodeService.node_cell(&file.syntax, id),
                kind: place.kind,
                refinement: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(place.word.0)),
                name: NodeService.word(words, ryo_language::NameText::from(parameter.name.id.as_str())),
                ordinal: place.ordinal,
                owner: NodeService.node_cell(&file.syntax, place.callable),
                file: file.syntax.file,
                span: NodeService.span_at(&file.syntax, id),
            });
        }
    }
}
