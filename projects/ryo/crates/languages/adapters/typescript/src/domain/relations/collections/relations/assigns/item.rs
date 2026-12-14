//! TypeScript assigns rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;

/// Reads the `assigns` rows of one TypeScript file from its syntax tree.
pub(crate) struct AssignsItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> AssignsItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `assigns` from the walked file: every row of the file, once.
ryo_language::fills! {
    AssignsItem<I> => ryo_language::Assigns, file<'f>(TypeScriptFile<'f, I>) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Assigns as ryo_language::RelationsItem>::Row;
        let file = &*file;
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::VariableDeclarator),
                Kind::Node(Node::AssignmentExpression),
            ],
        ) {
            let Some(assigned) = NameFactsService.assignment(file, at) else {
                continue;
            };
            rows.write(Row {
                occurrence: FileViewService.node_cell(file, at),
                binding: FileViewService.node_cell(file, assigned.binding),
                value: FileViewService.node_cell(file, assigned.value),
                owner: ScopesService.owner(file, at),
                file: file.file,
                span: FileViewService.span_at(file, assigned.value),
            });
        }
    }
}
