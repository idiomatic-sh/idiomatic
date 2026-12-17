//! TypeScript defines rows.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Defines;
use ryo_language::RelationsItem;

/// Reads the `defines` rows of one TypeScript file from its syntax tree.
pub(super) struct DefinesItem<I, V, S, N, B> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-bound bindings operations.
    bindings: B,
}

impl<I, V, S, N, B> DefinesItem<I, V, S, N, B> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, bindings: B) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            bindings,
        }
    }
}

// The engine fills `defines` from the walked file: every row of the file, once.
ryo_language::fills! {
    DefinesItem<I, V: FileViewServicePort<Instruments = I>, S: SyntaxReadingServicePort<Instruments = I>, N: NameFactsServicePort<Instruments = I>, B: BindingsServicePort<Instruments = I>> => Defines,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <Defines as RelationsItem>::Row;
        let file = &*file;
        let bindings = &owner.bindings;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = owner.syntax.word_sink(words, &mut word_buf);
        for at in owner.views.of_kinds(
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
                    id: owner.views.node_cell(file, definition.id),
                    kind: definition.kind,
                    refinement: owner.syntax.kind_symbol(file, &mut words, definition.id),
                    name: owner.names.identifier(file, &mut words, definition.binding),
                    owner: owner.views.node_cell(file, definition.owner),
                    file: file.file,
                    span: owner.views.span_at(file, definition.binding),
                });
            }
        }
    }
}
