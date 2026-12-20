//! Implementation of `ProloguesServicePort`: reads ECMAScript directive prologues from a TypeScript tree.
use super::constants::NO_ARGUMENT;
use super::interface::DirectiveRowsServicePort;
use super::interface::ProloguesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::Dictionary;
use ryo_language::DirectiveRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;

/// Reads prologues with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ProloguesService<Owner, V = (), S = (), N = (), Output = ()> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    directive_names: N,
}

impl<I, V, S, N> ProloguesService<I, V, S, N>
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
            directive_names: names,
        }
    }
}

impl<I, V, S, N> ProloguesService<I, V, S, N>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    /// String literal node that forms the entirety of expression statement `at`.
    fn literal_of(&self, tree: &TypeScriptFile<'_>, at: Position) -> Option<Position> {
        if self.syntax.kind(tree, at) != Kind::Node(Node::ExpressionStatement) {
            return None;
        }
        let first = self.syntax.children(tree, at).next()?;
        if self.syntax.kind(tree, first) != Kind::Node(Node::Literal) {
            return None;
        }
        self.syntax
            .children(tree, first)
            .any(|child| self.syntax.kind(tree, child) == Kind::Token(Token::String))
            .then_some(first)
    }

    /// Text between the quotes of string literal `literal`, as written.
    fn written(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        literal: Position,
    ) -> Option<Symbol> {
        let token = self
            .syntax
            .children(tree, literal)
            .find(|child| self.syntax.kind(tree, *child) == Kind::Token(Token::String))?;
        let raw = self.directive_names.text(tree, token).0;
        let inner = raw.get(1..raw.len().checked_sub(1)?)?;
        Some(self.syntax.derived(symbols, NameText::from(inner)))
    }
}
impl<I, V, S, N> ProloguesServicePort for ProloguesService<I, V, S, N>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    type DirectiveRows<'a, Out: RowsServicePort<DirectiveRow> + 'a>
        = ProloguesService<&'a Self, (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn directive(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> super::types::PrologueDirective {
        let Some(literal) = self.literal_of(tree, at) else {
            return super::types::PrologueDirective::Absent;
        };
        let enclosing = self.syntax.parent(tree, at);
        let holds_prologue = match self.syntax.kind(tree, enclosing) {
            Kind::Node(Node::Program) => true,
            Kind::Node(Node::BlockStatement) => matches!(
                self.syntax.kind(tree, self.syntax.parent(tree, enclosing)),
                Kind::Node(
                    Node::FunctionDeclaration
                        | Node::FunctionExpression
                        | Node::ArrowFunctionExpression
                )
            ),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => false,
        };
        if !holds_prologue {
            return super::types::PrologueDirective::Absent;
        }
        if !self
            .directive_names
            .nodes(tree, enclosing)
            .take_while(|statement| *statement != at)
            .all(|statement| self.literal_of(tree, statement).is_some())
        {
            return super::types::PrologueDirective::Absent;
        }
        self.written(tree, symbols, literal).into()
    }

    fn argument(&self, symbols: &mut WordSink<'_>) -> Symbol {
        self.syntax.derived(symbols, NameText::from(NO_ARGUMENT))
    }
}

impl<I, V, S, N, Out: RowsServicePort<DirectiveRow>> DirectiveRowsServicePort
    for ProloguesService<&ProloguesService<I, V, S, N>, (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn directive_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ProloguesService.directive_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader
                .views
                .of_kinds(file, &[Kind::Node(Node::ExpressionStatement)])
            {
                let super::types::PrologueDirective::Present(word) =
                    reader.directive(file, &mut words, at)
                else {
                    continue;
                };
                rows.write(DirectiveRow {
                    file: file.file,
                    span: reader.views.span_at(file, at),
                    kind: word,
                    text: reader.argument(&mut words),
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for ProloguesService<&'a Worker, (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            directive_names: (),
        }
    }
}
