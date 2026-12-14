//! The `static_import` relation of the language: each name an `import` or a `from ... import` brings in, by the path it imports, the
//! dots of a relative import kept; `from m import *` imports the module `m`, its target, and binds names it cannot list: its binding is the
//! unknown value of a wildcard import.

use crate::domain::model_view::interface::BuildModel as _;

use crate::domain::model_view::types::PythonWalk;

use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::model_view::types::ModelPart;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;

/// Reads the `static-import` rows of one Python file from its syntax tree.
pub(crate) struct StaticImportItem<I, G, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker projection.
    writer: W,
}

impl<I, G, W> StaticImportItem<I, G, W> {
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
> crate::domain::model_view::interface::PythonFill<I> for StaticImportItem<I, G, W>
{
    type Relation = ryo_language::StaticImport;
    ryo_language::fills! {
        bound StaticImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::StaticImport as ryo_language::RelationsItem>::Row;
            // The owner of a node is the scope the model says it is evaluated in.
            file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            let owned = &file.model.lexical.scope_of;
            let names = &mut file.buffers.text;
            for Numbered { id, .. } in self.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Alias)) {
                if let Some(found) = self.writer.imported(&file.syntax, id, names) {
                    rows.write(Row {
                        occurrence: self.nodes.node_cell(&file.syntax, id),
                        owner: self.nodes.node_cell(&file.syntax, owned.get(usize::from(self.nodes.index_of(id))).copied().unwrap_or(ryo_language::Position::from(0))),
                        binding: found
                            .binding
                            .map_or(UnresolvedNamesService.unknown(Unresolved::WildcardImport), |name| self.nodes.word(words, name)),
                        target: self.nodes.word(words, found.target),
                        file: file.syntax.file,
                        span: self.nodes.span_at(&file.syntax, id),
                    });
                }
            }
        }
    }
}
