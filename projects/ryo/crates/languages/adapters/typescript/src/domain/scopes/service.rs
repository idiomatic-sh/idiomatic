//! Implementation of `Scopes`: lexical environments and declared function names in TypeScript trees.

use super::interface::Scopes;
use crate::domain::file_view::interface::FileView;

use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::{SyntaxReaders, TypeScriptFile};
use crate::domain::name_facts::constants::{OPEN_COMPUTED, OPEN_PARAMETERS, PROPERTY_SEPARATOR};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::name_facts::types::TokenSpelling;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NodeId, Position, Symbol};

/// Scope ownership and callable names for the selected worker.
#[derive(Clone, Debug)]
pub(crate) struct ScopesService<I, N, S, V> {
    /// Worker recorder.
    instruments: I,
    /// Name, syntax and file operations selected together at link time.
    readers: SyntaxReaders<N, S, V>,
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView>
    ScopesService<I, N, S, V>
{
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, readers: SyntaxReaders<N, S, V>) -> Self {
        Self {
            instruments,
            readers,
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView> Scopes
    for ScopesService<I, N, S, V>
{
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
        let mut above = self.readers.syntax.parent(tree, at);
        while above != self.readers.syntax.parent(tree, above)
            && self.opens(self.readers.syntax.kind(tree, above)) == LexicalScope::Continues
        {
            above = self.readers.syntax.parent(tree, above);
        }
        above
    }

    fn owner(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.readers.views.node_cell(tree, self.enclosing(tree, at))
    }

    fn function_form(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Declaredness {
        match self.readers.syntax.kind(tree, at) {
            Kind::Node(Node::FunctionDeclaration | Node::TSDeclareFunction) => {
                Declaredness::Function
            }
            Kind::Node(Node::FunctionExpression | Node::TSEmptyBodyFunctionExpression) => {
                let holder = self.readers.syntax.parent(tree, at);
                let method = match self.readers.syntax.kind(tree, holder) {
                    Kind::Node(Node::MethodDefinition | Node::TSAbstractMethodDefinition) => true,
                    Kind::Node(Node::Property) => self
                        .readers
                        .names
                        .token(tree, holder, TokenSpelling(PROPERTY_SEPARATOR))
                        .is_none(),
                    Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => false,
                };
                if !method {
                    return Declaredness::Expression;
                }
                let key = self.readers.names.nodes(tree, holder).next().filter(|key| {
                    self.readers
                        .names
                        .token(tree, holder, TokenSpelling(OPEN_COMPUTED))
                        .is_none()
                        && matches!(
                            self.readers.syntax.kind(tree, *key),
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
                || self.readers.names.unknown(),
                |key| self.readers.names.identifier(tree, symbols, key),
            ),
            Declaredness::Expression => self.readers.names.unknown(),
            Declaredness::Function => self
                .readers
                .names
                .name_before(
                    tree,
                    at,
                    self.readers
                        .names
                        .token(tree, at, TokenSpelling(OPEN_PARAMETERS)),
                )
                .map_or_else(
                    || self.readers.names.unknown(),
                    |name| self.readers.names.identifier(tree, symbols, name),
                ),
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView>
    super::interface::WriteScopes for ScopesService<I, N, S, V>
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
        for at in self.readers.views.of_kinds(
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
            if self.opens(self.readers.syntax.kind(file, at)) != LexicalScope::Opens {
                continue;
            }
            rows.write(ryo_language::ScopeRow {
                parent: self.readers.views.node_cell(file, self.enclosing(file, at)),
                child: self.readers.views.node_cell(file, at),
                file: file.file,
                span: self.readers.views.span_at(file, at),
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
            let mut words = self.readers.syntax.word_sink(words, &mut word_buf);
            for at in self.readers.views.of_kinds(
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
                    id: self.readers.views.node_cell(file, at),
                    name: self.function_name(file, &mut words, at),
                    file: file.file,
                    span: self.readers.views.span_at(file, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
