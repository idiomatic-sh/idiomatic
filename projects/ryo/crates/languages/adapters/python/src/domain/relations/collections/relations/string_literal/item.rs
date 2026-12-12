//! The `string_literal` relation of the language: every string, f-string and t-string, its parts joined as the library decoded them;
//! one that interpolates has the unknown value of an interpolated string. A bytes `Constant` is no string, and the format spec of an
//! interpolation is part of its f-string. The name `__import__(..)` or `importlib.import_module(..)` loads is an import specifier.

use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_view::interface::ModelView as _;
use crate::domain::model_view::service::ModelViewService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::literal_facts::types::StringValue;

use crate::domain::model_view::types::ModelPart;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;

/// Reads the `string-literal` rows of one Python file from its syntax tree.
pub(crate) struct StringLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `string-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    StringLiteralItem<I> => ryo_language::StringLiteral, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::StringLiteral as ryo_language::RelationsItem>::Row;
        // The owner of a node is the scope the model says it is evaluated in.
        ModelViewService.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        let owned = &file.model.lexical.scope_of;
        let tree = file.syntax.tree;
        let joined = &mut file.buffers.text;
        for kind in [Node::Constant, Node::JoinedStr, Node::TemplateStr] {
            for Numbered { id, node } in NodeService.semantic_nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                let value = match LiteralFactsService.string_value(node, joined) {
                    Some(StringValue::Known(text)) => NodeService.word(words, text),
                    Some(StringValue::Interpolated) => UnresolvedNamesService.unknown(Unresolved::InterpolatedString),
                    None => continue,
                };
                rows.write(Row {
                    occurrence: NodeService.node_cell(&file.syntax, id),
                    owner: NodeService.node_cell(&file.syntax, NodeService.place_of_id(tree, id).and_then(|place| owned.get(usize::from(NodeService.index_of(place)))).map_or(ryo_language::Position::from(0), |&scope| NodeService.table_id(tree.segments, scope))),
                    value,
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                    import: LiteralFactsService.specifier(&file.syntax, id),
                });
            }
        }
    }
}
