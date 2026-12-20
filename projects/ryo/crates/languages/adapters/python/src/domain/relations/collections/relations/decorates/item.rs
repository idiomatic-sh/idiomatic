//! The `decorates` relation of the language: each decorator of a function or a class, in its place, by the dotted name it writes or
//! calls and the arguments it passes; any other decorator has the unknown value of a dynamic decorator.
use crate::domain::extras::types::Extra;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::syntax::types::Kind;
use crate::domain::unresolved_names::types::Unresolved;
use ryo_language::Decorates;

/// Reads the `decorates` rows of one Python file from its syntax tree.
pub(super) struct DecoratesItem<I, G, W, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker projection.
    writer: W,
}

impl<I, G, W, Voc> DecoratesItem<I, G, W, Voc> {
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
    DecoratesItem<I, G: NodeServicePort, W: NameFactsServicePort, Voc: NameBatchServicePort> => Decorates, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Decorates as ryo_language::RelationsItem>::Row;
            let names = &mut file.buffers.text;
            for Numbered { id, .. } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Extra(Extra::Decorator)) {
                let ordinal = owner.writer.decorator_ordinal(&file.syntax, id);
                if let crate::domain::name_facts::types::DecorationMatch::Decorated(found) =
                    owner.writer.decoration(&file.syntax, id, names)
                {
                    rows.write(Row {
                        occurrence: owner.nodes.node_cell(&file.syntax, id),
                        declaration: owner.nodes.node_cell(&file.syntax, ryo_language::Element::from((file.syntax.table,id)).parent),
                        ordinal,
                        target: found
                            .target
                            .map_or(owner.spelling.unknown(Unresolved::DynamicDecorator), |name| owner.spelling.word(words, name)),
                        arguments: owner.spelling.word(words, found.arguments),
                        file: file.syntax.file,
                        span: owner.nodes.span_at(&file.syntax, id),
                    });
                }
            }
        }
}
