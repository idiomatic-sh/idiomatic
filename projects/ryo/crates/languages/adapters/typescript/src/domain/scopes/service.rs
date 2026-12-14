//! Implementation of `ScopesServicePort`: lexical environments and declared function names in TypeScript trees.

use super::interface::ScopesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::{OPEN_COMPUTED, OPEN_PARAMETERS, PROPERTY_SEPARATOR};
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::name_facts::types::TokenSpelling;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Cells as _, CellsService, NodeId, Position, Symbol};

/// Reads scopes with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ScopesService<I, V, S, N> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, V, S, N> ScopesService<I, V, S, N>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
        }
    }
}

impl<I, V, S, N> ScopesServicePort for ScopesService<I, V, S, N>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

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
        let mut above = self.syntax.parent(tree, at);
        while above != self.syntax.parent(tree, above)
            && self.opens(self.syntax.kind(tree, above)) == LexicalScope::Continues
        {
            above = self.syntax.parent(tree, above);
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
        match self.syntax.kind(tree, at) {
            Kind::Node(Node::FunctionDeclaration | Node::TSDeclareFunction) => {
                Declaredness::Function
            }
            Kind::Node(Node::FunctionExpression | Node::TSEmptyBodyFunctionExpression) => {
                let holder = self.syntax.parent(tree, at);
                let method = match self.syntax.kind(tree, holder) {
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
                            self.syntax.kind(tree, *key),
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
        for at in self.views.of_kinds(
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
            if self.opens(self.syntax.kind(file, at)) != LexicalScope::Opens {
                continue;
            }
            rows.write(ryo_language::ScopeRow {
                parent: self.views.node_cell(file, self.enclosing(file, at)),
                child: self.views.node_cell(file, at),
                file: file.file,
                span: self.views.span_at(file, at),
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
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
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
                    id: self.views.node_cell(file, at),
                    name: self.function_name(file, &mut words, at),
                    file: file.file,
                    span: self.views.span_at(file, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
