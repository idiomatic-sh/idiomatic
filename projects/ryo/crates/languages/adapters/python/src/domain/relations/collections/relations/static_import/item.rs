//! The `static_import` relation of the language: each name an `import` or a `from ... import` brings in, by the path it imports, the
//! dots of a relative import kept; `from m import *` imports the module `m`, its target, and binds names it cannot list: its binding is the
//! unknown value of a wildcard import.

use crate::domain::model_view::interface::BuildModel as _;

use crate::domain::model_view::types::PythonWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::NodeIndexServicePort as _;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::model_view::types::ModelPart;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;

/// Reads the `static-import` rows of one Python file from its syntax tree.
pub(crate) struct StaticImportItem<I>(core::marker::PhantomData<I>);

// The engine fills `static-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StaticImportItem<I> => ryo_language::StaticImport, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::StaticImport as ryo_language::RelationsItem>::Row;
        // The owner of a node is the scope the model says it is evaluated in.
        file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        let owned = &file.model.lexical.scope_of;
        let names = &mut file.buffers.text;
        for Numbered { id, .. } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(Node::Alias)) {
            if let Some(found) = NameFactsService.imported(&file.syntax, id, names) {
                rows.write(Row {
                    occurrence: NodeService.node_cell(&file.syntax, id),
                    owner: NodeService.node_cell(&file.syntax, owned.get(usize::from(NodeService.index_of(id))).copied().unwrap_or(ryo_language::Position::from(0))),
                    binding: found
                        .binding
                        .map_or(UnresolvedNamesService.unknown(Unresolved::WildcardImport), |name| NodeService.word(words, name)),
                    target: NodeService.word(words, found.target),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
    }
}
