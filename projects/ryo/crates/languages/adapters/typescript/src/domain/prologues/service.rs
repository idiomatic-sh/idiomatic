//! Implementation of `Prologues`: reads ECMAScript directive prologues from a TypeScript tree.

use super::constants::NO_ARGUMENT;
use super::interface::Prologues;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{SyntaxReaders, TypeScriptFile};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Position, Symbol};

/// Whole-file directive projection bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct ProloguesService<I, N, S, V> {
    /// Worker recorder.
    instruments: I,
    /// Name, syntax and file operations selected together at link time.
    readers: SyntaxReaders<N, S, V>,
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView>
    ProloguesService<I, N, S, V>
{
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, readers: SyntaxReaders<N, S, V>) -> Self {
        Self {
            instruments,
            readers,
        }
    }
    /// Text between the quotes of string literal `literal`, as written.
    fn written(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        literal: Position,
    ) -> Option<Symbol> {
        let token =
            self.readers.syntax.children(tree, literal).find(|child| {
                self.readers.syntax.kind(tree, *child) == Kind::Token(Token::String)
            })?;
        let raw = self.readers.names.text(tree, token).0;
        let inner = raw.get(1..raw.len().checked_sub(1)?)?;
        Some(self.readers.syntax.derived(symbols, NameText::from(inner)))
    }
    /// String literal node that forms the entirety of expression statement `at`.
    fn literal_of(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        if self.readers.syntax.kind(tree, at) != Kind::Node(Node::ExpressionStatement) {
            return None;
        }
        let first = self.readers.syntax.children(tree, at).next()?;
        if self.readers.syntax.kind(tree, first) != Kind::Node(Node::Literal) {
            return None;
        }
        self.readers
            .syntax
            .children(tree, first)
            .any(|child| self.readers.syntax.kind(tree, child) == Kind::Token(Token::String))
            .then_some(first)
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView> Prologues
    for ProloguesService<I, N, S, V>
{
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
            let mut words = self.readers.syntax.word_sink(words, &mut word_buf);
            for at in self
                .readers
                .views
                .of_kinds(file, &[Kind::Node(Node::ExpressionStatement)])
            {
                let Some(word) = self.directive(file, &mut words, at) else {
                    continue;
                };
                rows.write(ryo_language::DirectiveRow {
                    file: file.file,
                    span: self.readers.views.span_at(file, at),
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
        let enclosing = self.readers.syntax.parent(tree, at);
        let holds_prologue = match self.readers.syntax.kind(tree, enclosing) {
            Kind::Node(Node::Program) => true,
            Kind::Node(Node::BlockStatement) => matches!(
                self.readers
                    .syntax
                    .kind(tree, self.readers.syntax.parent(tree, enclosing)),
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
            .readers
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
        self.readers
            .syntax
            .derived(symbols, NameText::from(NO_ARGUMENT))
    }
}
