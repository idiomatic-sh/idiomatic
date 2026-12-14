//! The `decorates` relation of the language: each decorator of a function or a class, in its place, by the dotted name it writes or
//! calls and the arguments it passes; any other decorator has the unknown value of a dynamic decorator.

use crate::domain::extras::types::Extra;
use crate::domain::model_view::types::PythonWalk;

use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::node::types::Numbered;

use crate::domain::syntax::types::Kind;
use ryo_language::TreeRead as _;

/// Reads the `decorates` rows of one Python file from its syntax tree.
pub(crate) struct DecoratesItem<I, G, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker projection.
    writer: W,
}

impl<I, G, W> DecoratesItem<I, G, W> {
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
> crate::domain::model_view::interface::PythonFill<I> for DecoratesItem<I, G, W>
{
    type Relation = ryo_language::Decorates;
    ryo_language::fills! {
        bound DecoratesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::DecoratesRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Decorates as ryo_language::RelationsItem>::Row;
            let names = &mut file.buffers.text;
            for Numbered { id, .. } in self.nodes.nodes_of_kind(&file.syntax, Kind::Extra(Extra::Decorator)) {
                let ordinal = self.writer.decorator_ordinal(&file.syntax, id);
                if let Some(found) = self.writer.decoration(&file.syntax, id, names) {
                    rows.write(Row {
                        occurrence: self.nodes.node_cell(&file.syntax, id),
                        declaration: self.nodes.node_cell(&file.syntax, (file.syntax.table).parent_of(id)),
                        ordinal,
                        target: found
                            .target
                            .map_or(UnresolvedNamesService.unknown(Unresolved::DynamicDecorator), |name| self.nodes.word(words, name)),
                        arguments: self.nodes.word(words, found.arguments),
                        file: file.syntax.file,
                        span: self.nodes.span_at(&file.syntax, id),
                    });
                }
            }
        }
    }
}
