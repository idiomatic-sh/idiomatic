//! Implementation of `ProloguesServicePort`: reads ECMAScript directive prologues from a TypeScript tree.

use super::constants::NO_ARGUMENT;
use super::interface::ProloguesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Position, Symbol};

/// Reads prologues with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ProloguesService<I, V, S, N> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, V, S, N> ProloguesService<I, V, S, N>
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

impl<I, V, S, N> ProloguesService<I, V, S, N>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    /// String literal node that forms the entirety of expression statement `at`.
    fn literal_of(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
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
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        literal: Position,
    ) -> Option<Symbol> {
        let token = self
            .syntax
            .children(tree, literal)
            .find(|child| self.syntax.kind(tree, *child) == Kind::Token(Token::String))?;
        let raw = self.names.text(tree, token).0;
        let inner = raw.get(1..raw.len().checked_sub(1)?)?;
        Some(self.syntax.derived(symbols, NameText::from(inner)))
    }
}
impl<I, V, S, N> ProloguesServicePort for ProloguesService<I, V, S, N>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    fn directive_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DirectiveRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProloguesService.directive_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self
                .views
                .of_kinds(file, &[Kind::Node(Node::ExpressionStatement)])
            {
                let Some(word) = self.directive(file, &mut words, at) else {
                    continue;
                };
                rows.write(ryo_language::DirectiveRow {
                    file: file.file,
                    span: self.views.span_at(file, at),
                    kind: word,
                    text: self.argument(&mut words),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn directive(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol> {
        let literal = self.literal_of(tree, at)?;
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
            return None;
        }
        if !self
            .names
            .nodes(tree, enclosing)
            .take_while(|statement| *statement != at)
            .all(|statement| self.literal_of(tree, statement).is_some())
        {
            return None;
        }
        self.written(tree, symbols, literal)
    }

    fn argument(&self, symbols: &mut WordSink<'_, impl ryo_language::Instruments>) -> Symbol {
        self.syntax.derived(symbols, NameText::from(NO_ARGUMENT))
    }
}
