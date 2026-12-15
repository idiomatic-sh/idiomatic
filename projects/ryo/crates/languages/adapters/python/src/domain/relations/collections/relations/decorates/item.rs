//! The `decorates` relation of the language: each decorator of a function or a class, in its place, by the dotted name it writes or
//! calls and the arguments it passes; any other decorator has the unknown value of a dynamic decorator.

use crate::domain::extras::types::Extra;
use crate::types::IndexedFile;

use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::node::types::Numbered;

use crate::domain::syntax::types::Kind;
use ryo_language::TreeRead as _;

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

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G, W>
    DecoratesItem<I, G, W, Voc>
{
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

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    W: crate::domain::name_facts::interface::WriteNameFacts,
> ryo_language::FillItem for DecoratesItem<I, G, W, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Decorates;
    ryo_language::fills! {
        method DecoratesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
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
                            .map_or(UnresolvedNamesService.unknown(Unresolved::DynamicDecorator), |name| self.spelling.word(words, name)),
                        arguments: self.spelling.word(words, found.arguments),
                        file: file.syntax.file,
                        span: self.nodes.span_at(&file.syntax, id),
                    });
                }
            }
        }
    }
}
