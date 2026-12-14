//! TypeScript `binding_use` rows: each identifier reference the parser's semantic pass resolves, once for each declaration of the name
//! it resolves to that the file's `defines` rows hold.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `binding_use` rows of one TypeScript file from its syntax tree.
pub(crate) struct BindingUseItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingUseItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `binding-use` from the walked file: every row of the file, once.
ryo_language::fills! {
    BindingUseItem<I> => ryo_language::BindingUse, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::BindingUse as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let bindings = BindingsService::new(kit);
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[Kind::Node(Node::Identifier), Kind::Node(Node::JSXIdentifier)],
        ) {
            let Some(context) = bindings.context(file, &mut words, at) else {
                continue;
            };
            let index = bindings.indexed(file, &file.model.bindings);
            let candidates = bindings.candidates(file, &index, at);
            let certainty = bindings.certainty(&mut words, candidates);
            for candidate in candidates {
                rows.write(Row {
                    reference: FileViewService.node_cell(file, at),
                    binding: FileViewService.node_cell(file, candidate.at),
                    scope: FileViewService.node_cell(file, ScopesService.enclosing(file, at)),
                    phase: FileViewService.node_cell(file, bindings.phase(file, at)),
                    context,
                    certainty,
                    file: file.file,
                    span: FileViewService.span_at(file, at),
                });
            }
        }
    }
}
