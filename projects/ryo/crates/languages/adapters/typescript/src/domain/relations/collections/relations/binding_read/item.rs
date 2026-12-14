//! TypeScript `binding_read` rows: each identifier reference, with how it uses its name and what the parser's semantic pass binds it
//! to: one declaration, a name declared more than once, a name the language provides, or nothing.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::Integer;

/// Reads the `binding_read` rows of one TypeScript file from its syntax tree.
pub(crate) struct BindingReadItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingReadItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `binding-read` from the walked file: every row of the file, once.
ryo_language::fills! {
    BindingReadItem<I> => ryo_language::BindingRead, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::BindingRead as ryo_language::RelationsItem>::Row;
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
            let state = bindings.state(file, &mut words, &index, at);
            rows.write(Row {
                reference: FileViewService.node_cell(file, at),
                name: NameFactsService.identifier(file, &mut words, at),
                scope: FileViewService.node_cell(file, ScopesService.enclosing(file, at)),
                phase: FileViewService.node_cell(file, bindings.phase(file, at)),
                context,
                state,
                since_major: Integer::from(0),
                since_minor: Integer::from(0),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
