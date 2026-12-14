//! TypeScript reference rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::name_facts::types::NameReference;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `reference` rows of one TypeScript file from its syntax tree.
pub(crate) struct ReferenceItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ReferenceItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `reference` from the walked file: every row of the file, once.
ryo_language::fills! {
    ReferenceItem<I> => ryo_language::Reference, file<'f>(TypeScriptFile<'f, I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Reference as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::Identifier),
                Kind::Node(Node::MemberExpression),
                Kind::Node(Node::TSQualifiedName),
            ],
        ) {
            if NameFactsService.referenced(file, at) != NameReference::Use {
                continue;
            }
            rows.write(Row {
                occurrence: FileViewService.node_cell(file, at),
                owner: ScopesService.owner(file, at),
                target: NameFactsService.target(file, &mut words, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
