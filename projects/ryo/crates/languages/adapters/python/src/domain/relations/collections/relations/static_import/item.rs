//! The `static_import` relation of the language: each name an `import` or a `from ... import` brings in, by the path it imports, the
//! dots of a relative import kept; `from m import *` imports the module `m`, its target, and binds names it cannot list: its binding is the
//! unknown value of a wildcard import.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::ModelPart;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::unresolved_names::types::Unresolved;
use ryo_language::StaticImport;
use std::sync::Arc;

/// Reads the `static-import` rows of one Python file from its syntax tree.
pub(super) struct StaticImportItem<I, M, G, W, Voc> {
    /// Semantic stages selected by the provider.
    view: Arc<M>,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker projection.
    writer: W,
}

impl<I, M, G, W, Voc> StaticImportItem<I, M, G, W, Voc> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        view: Arc<M>,
        spelling: Voc,
        instruments: I,
        nodes: G,
        writer: W,
    ) -> Self {
        Self {
            view,
            spelling,
            instruments,
            nodes,
            writer,
        }
    }
}

ryo_language::fills! {
    StaticImportItem<I,M: ModelViewServicePort, G: NodeServicePort, W: NameFactsServicePort, Voc: NameBatchServicePort> => StaticImport, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <StaticImport as ryo_language::RelationsItem>::Row;
            // The owner of a node is the scope the model says it is evaluated in.
            owner.view.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            let owned = &file.model.lexical.scope_of;
            let names = &mut file.buffers.text;
            for Numbered { id, .. } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Alias)) {
                if let crate::domain::name_facts::types::ImportedNameMatch::Imported(found) =
                    owner.writer.imported(&file.syntax, id, names)
                {
                    rows.write(Row {
                        occurrence: owner.nodes.node_cell(&file.syntax, id),
                        owner: owner.nodes.node_cell(&file.syntax, owned.get(usize::from(owner.nodes.index_of(id))).copied().unwrap_or(ryo_language::Position::from(0))),
                        binding: found
                            .binding
                            .map_or(owner.spelling.unknown(Unresolved::WildcardImport), |name| owner.spelling.word(words, name)),
                        target: owner.spelling.word(words, found.target),
                        file: file.syntax.file,
                        span: owner.nodes.span_at(&file.syntax, id),
                    });
                }
            }
        }
}
