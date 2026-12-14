//! TypeScript defines rows.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `defines` rows of one TypeScript file from its syntax tree.
pub(crate) struct DefinesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> DefinesItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `defines` from the walked file: every row of the file, once.
ryo_language::fills! {
    DefinesItem<I> => ryo_language::Defines, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::Defines as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let bindings = BindingsService::new(kit);
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::FunctionDeclaration),
                Kind::Node(Node::TSDeclareFunction),
                Kind::Node(Node::ClassDeclaration),
                Kind::Node(Node::TSInterfaceDeclaration),
                Kind::Node(Node::TSTypeAliasDeclaration),
                Kind::Node(Node::TSTypeParameter),
                Kind::Node(Node::TSEnumDeclaration),
                Kind::Node(Node::TSEnumMember),
                Kind::Node(Node::TSModuleDeclaration),
                Kind::Node(Node::VariableDeclarator),
                Kind::Node(Node::ImportSpecifier),
                Kind::Node(Node::ImportDefaultSpecifier),
                Kind::Node(Node::ImportNamespaceSpecifier),
                Kind::Node(Node::MethodDefinition),
                Kind::Node(Node::TSMethodSignature),
                Kind::Node(Node::PropertyDefinition),
                Kind::Node(Node::AccessorProperty),
                Kind::Node(Node::TSPropertySignature),
                Kind::Node(Node::LabeledStatement),
                Kind::Node(Node::FunctionExpression),
                Kind::Node(Node::ArrowFunctionExpression),
                Kind::Node(Node::TSEmptyBodyFunctionExpression),
                Kind::Node(Node::ClassExpression),
                Kind::Node(Node::CatchClause),
            ],
        ) {
            for definition in bindings.definitions(file, at) {
                rows.write(Row {
                    id: FileViewService.node_cell(file, definition.id),
                    kind: definition.kind,
                    refinement: SyntaxReadingService.kind_symbol(file, &mut words, definition.id),
                    name: NameFactsService.identifier(file, &mut words, definition.binding),
                    owner: FileViewService.node_cell(file, definition.owner),
                    file: file.file,
                    span: FileViewService.span_at(file, definition.binding),
                });
            }
        }
    }
}
