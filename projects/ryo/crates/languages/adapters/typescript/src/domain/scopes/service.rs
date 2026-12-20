//! Implementation of `ScopesServicePort`: lexical environments and declared function names in TypeScript trees.
use super::interface::FunctionRowsServicePort;
use super::interface::ScopeRowsServicePort;
use super::interface::ScopesServicePort;
use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::{OPEN_COMPUTED, OPEN_PARAMETERS, PROPERTY_SEPARATOR};
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::name_facts::types::TokenSpelling;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::FunctionRow;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::ScopeRow;
use ryo_language::Symbol;

/// Reads scopes with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ScopesService<Owner, V = (), S = (), N = (), Output = ()> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    scope_names: N,
}

impl<I, V, S, N> ScopesService<I, V, S, N>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            scope_names: names,
        }
    }
}

impl<I, V, S, N> ScopesServicePort for ScopesService<I, V, S, N>
where
    I: Instruments,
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

    fn enclosing(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position {
        let mut above = self.syntax.parent(tree, at);
        while above != self.syntax.parent(tree, above)
            && self.opens(self.syntax.kind(tree, above)) == LexicalScope::Continues
        {
            above = self.syntax.parent(tree, above);
        }
        above
    }

    fn owner(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId {
        self.views.node_cell(tree, self.enclosing(tree, at))
    }

    fn function_form(&self, tree: &TypeScriptFile<'_>, at: Position) -> Declaredness {
        match self.syntax.kind(tree, at) {
            Kind::Node(Node::FunctionDeclaration | Node::TSDeclareFunction) => {
                Declaredness::Function
            }
            Kind::Node(Node::FunctionExpression | Node::TSEmptyBodyFunctionExpression) => {
                let holder = self.syntax.parent(tree, at);
                let method = match self.syntax.kind(tree, holder) {
                    Kind::Node(Node::MethodDefinition | Node::TSAbstractMethodDefinition) => true,
                    Kind::Node(Node::Property) => matches!(
                        self.scope_names
                            .token(tree, holder, TokenSpelling(PROPERTY_SEPARATOR)),
                        crate::domain::name_facts::types::FoundToken::Absent
                    ),
                    Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => false,
                };
                if !method {
                    return Declaredness::Expression;
                }
                let key = self.scope_names.nodes(tree, holder).next().filter(|key| {
                    matches!(
                        self.scope_names
                            .token(tree, holder, TokenSpelling(OPEN_COMPUTED)),
                        crate::domain::name_facts::types::FoundToken::Absent
                    ) && matches!(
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
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        match self.function_form(tree, at) {
            Declaredness::Method(key) => key.map_or_else(
                || self.scope_names.unknown(),
                |key| self.scope_names.identifier(tree, symbols, key),
            ),
            Declaredness::Expression => self.scope_names.unknown(),
            Declaredness::Function => Option::from(
                self.scope_names.name_before(
                    tree,
                    at,
                    self.scope_names
                        .token(tree, at, TokenSpelling(OPEN_PARAMETERS)),
                ),
            )
            .map_or_else(
                || self.scope_names.unknown(),
                |name| self.scope_names.identifier(tree, symbols, name),
            ),
        }
    }
    type ScopeRows<'a, Out: RowsServicePort<ScopeRow> + 'a>
        = ScopesService<&'a Self, (), (), (), &'a mut Out>
    where
        Self: 'a;
    type FunctionRows<'a, Out: RowsServicePort<FunctionRow> + 'a>
        = ScopesService<&'a Self, (), (), (), &'a mut Out>
    where
        Self: 'a;
}

impl<I, V, S, N, Out: RowsServicePort<ScopeRow>> ScopeRowsServicePort
    for ScopesService<&ScopesService<I, V, S, N>, (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn scope_rows(&mut self, file: &TypeScriptFile<'_>) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ScopeWriter.scope_rows)
        )));
        for at in reader.views.of_kinds(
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
            if reader.opens(reader.syntax.kind(file, at)) != LexicalScope::Opens {
                continue;
            }
            rows.write(ScopeRow {
                parent: reader.views.node_cell(file, reader.enclosing(file, at)),
                child: reader.views.node_cell(file, at),
                file: file.file,
                span: reader.views.span_at(file, at),
            });
        }
        reader.owner.leave(start, &[]);
    }
}

impl<I, V, S, N, Out: RowsServicePort<FunctionRow>> FunctionRowsServicePort
    for ScopesService<&ScopesService<I, V, S, N>, (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn function_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ScopeWriter.function_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::FunctionDeclaration),
                    Kind::Node(Node::FunctionExpression),
                    Kind::Node(Node::TSDeclareFunction),
                    Kind::Node(Node::TSEmptyBodyFunctionExpression),
                ],
            ) {
                if reader.function_form(file, at) == Declaredness::Expression {
                    continue;
                }
                rows.write(FunctionRow {
                    id: reader.views.node_cell(file, at),
                    name: reader.function_name(file, &mut words, at),
                    file: file.file,
                    span: reader.views.span_at(file, at),
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for ScopesService<&'a Worker, (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            scope_names: (),
        }
    }
}
