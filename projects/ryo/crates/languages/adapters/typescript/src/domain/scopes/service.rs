//! Implementation of `Scopes`: lexical environments and declared function names in TypeScript trees.

use super::interface::Scopes;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::{OPEN_COMPUTED, OPEN_PARAMETERS, PROPERTY_SEPARATOR};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::name_facts::types::TokenSpelling;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Cells as _, CellsService, NodeId, Position, Symbol};

/// Scope ownership and callable names for the selected worker.
#[derive(Debug)]
pub(crate) struct ScopesService<'i, I, N> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> ScopesService<'i, I, N> {
    /// Bind the scope writer to the worker.
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> Scopes for ScopesService<'_, I, N> {
    fn opens(&self, kind: Kind) -> LexicalScope {
        if matches!(
            kind,
            Kind::Node(
                Node::Program
                    | Node::FunctionDeclaration
                    | Node::FunctionExpression
                    | Node::ArrowFunctionExpression
                    | Node::ClassDeclaration
                    | Node::ClassExpression
                    | Node::TSDeclareFunction
                    | Node::TSEmptyBodyFunctionExpression
                    | Node::TSModuleDeclaration
                    | Node::TSModuleBlock
                    | Node::BlockStatement
                    | Node::CatchClause
                    | Node::ForStatement
                    | Node::ForInStatement
                    | Node::ForOfStatement
                    | Node::StaticBlock
            )
        ) {
            LexicalScope::Opens
        } else {
            LexicalScope::Continues
        }
    }

    fn enclosing(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        let mut above = SyntaxReadingService.parent(tree, at);
        while above != SyntaxReadingService.parent(tree, above)
            && self.opens(SyntaxReadingService.kind(tree, above)) == LexicalScope::Continues
        {
            above = SyntaxReadingService.parent(tree, above);
        }
        above
    }

    fn owner(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        CellsService.node_id(tree.file, self.enclosing(tree, at))
    }

    fn function_form(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Declaredness {
        match SyntaxReadingService.kind(tree, at) {
            Kind::Node(Node::FunctionDeclaration | Node::TSDeclareFunction) => {
                Declaredness::Function
            }
            Kind::Node(Node::FunctionExpression | Node::TSEmptyBodyFunctionExpression) => {
                let holder = SyntaxReadingService.parent(tree, at);
                let method = match SyntaxReadingService.kind(tree, holder) {
                    Kind::Node(Node::MethodDefinition | Node::TSAbstractMethodDefinition) => true,
                    Kind::Node(Node::Property) => self
                        .names
                        .token(tree, holder, TokenSpelling(PROPERTY_SEPARATOR))
                        .is_none(),
                    Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => false,
                };
                if !method {
                    return Declaredness::Expression;
                }
                let key = self.names.nodes(tree, holder).next().filter(|key| {
                    self.names
                        .token(tree, holder, TokenSpelling(OPEN_COMPUTED))
                        .is_none()
                        && matches!(
                            SyntaxReadingService.kind(tree, *key),
                            Kind::Node(Node::Identifier | Node::PrivateIdentifier)
                        )
                });
                Declaredness::Method(key)
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => {
                Declaredness::Expression
            }
        }
    }

    fn function_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        match self.function_form(tree, at) {
            Declaredness::Method(key) => key.map_or_else(
                || self.names.unknown(),
                |key| self.names.identifier(tree, symbols, key),
            ),
            Declaredness::Expression => self.names.unknown(),
            Declaredness::Function => self
                .names
                .name_before(
                    tree,
                    at,
                    self.names.token(tree, at, TokenSpelling(OPEN_PARAMETERS)),
                )
                .map_or_else(
                    || self.names.unknown(),
                    |name| self.names.identifier(tree, symbols, name),
                ),
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> super::interface::WriteScopes
    for ScopesService<'_, I, N>
{
    fn scope_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.scope_rows)
            )));
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::Program),
                Kind::Node(Node::FunctionDeclaration),
                Kind::Node(Node::FunctionExpression),
                Kind::Node(Node::ArrowFunctionExpression),
                Kind::Node(Node::ClassDeclaration),
                Kind::Node(Node::ClassExpression),
                Kind::Node(Node::TSDeclareFunction),
                Kind::Node(Node::TSEmptyBodyFunctionExpression),
                Kind::Node(Node::TSModuleDeclaration),
                Kind::Node(Node::TSModuleBlock),
                Kind::Node(Node::BlockStatement),
                Kind::Node(Node::CatchClause),
                Kind::Node(Node::ForStatement),
                Kind::Node(Node::ForInStatement),
                Kind::Node(Node::ForOfStatement),
                Kind::Node(Node::StaticBlock),
            ],
        ) {
            if self.opens(SyntaxReadingService.kind(file, at)) != LexicalScope::Opens {
                continue;
            }
            rows.write(ryo_language::ScopeRow {
                parent: FileViewService.node_cell(file, self.enclosing(file, at)),
                child: FileViewService.node_cell(file, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn function_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.function_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::FunctionDeclaration),
                    Kind::Node(Node::FunctionExpression),
                    Kind::Node(Node::TSDeclareFunction),
                    Kind::Node(Node::TSEmptyBodyFunctionExpression),
                ],
            ) {
                if self.function_form(file, at) == Declaredness::Expression {
                    continue;
                }
                rows.write(ryo_language::FunctionRow {
                    id: FileViewService.node_cell(file, at),
                    name: self.function_name(file, &mut words, at),
                    file: file.file,
                    span: FileViewService.span_at(file, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
