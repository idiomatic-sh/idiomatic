//! Implementation of `Prologues`: reads ECMAScript directive prologues from a TypeScript tree.

use super::constants::NO_ARGUMENT;
use super::interface::Prologues;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Position, Symbol};

/// Whole-file directive projection bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct ProloguesService<'i, I, N> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> ProloguesService<'i, I, N> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
    /// Text between the quotes of string literal `literal`, as written.
    fn written(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        literal: Position,
    ) -> Option<Symbol> {
        let token = SyntaxReadingService
            .children(tree, literal)
            .find(|child| SyntaxReadingService.kind(tree, *child) == Kind::Token(Token::String))?;
        let raw = self.names.text(tree, token).0;
        let inner = raw.get(1..raw.len().checked_sub(1)?)?;
        Some(SyntaxReadingService.derived(symbols, NameText::from(inner)))
    }
}

/// String literal node that forms the entirety of expression statement `at`.
fn literal_of(
    tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Position> {
    if SyntaxReadingService.kind(tree, at) != Kind::Node(Node::ExpressionStatement) {
        return None;
    }
    let first = SyntaxReadingService.children(tree, at).next()?;
    if SyntaxReadingService.kind(tree, first) != Kind::Node(Node::Literal) {
        return None;
    }
    SyntaxReadingService
        .children(tree, first)
        .any(|child| SyntaxReadingService.kind(tree, child) == Kind::Token(Token::String))
        .then_some(first)
}

impl<I: ryo_language::Instruments, N: NameFacts> Prologues for ProloguesService<'_, I, N> {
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
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(file, &[Kind::Node(Node::ExpressionStatement)]) {
                let Some(word) = self.directive(file, &mut words, at) else {
                    continue;
                };
                rows.write(ryo_language::DirectiveRow {
                    file: file.file,
                    span: FileViewService.span_at(file, at),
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
        let literal = literal_of(tree, at)?;
        let enclosing = SyntaxReadingService.parent(tree, at);
        let holds_prologue = match SyntaxReadingService.kind(tree, enclosing) {
            Kind::Node(Node::Program) => true,
            Kind::Node(Node::BlockStatement) => matches!(
                SyntaxReadingService.kind(tree, SyntaxReadingService.parent(tree, enclosing)),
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
            .all(|statement| literal_of(tree, statement).is_some())
        {
            return None;
        }
        self.written(tree, symbols, literal)
    }

    fn argument(&self, symbols: &mut WordSink<'_, impl ryo_language::Instruments>) -> Symbol {
        SyntaxReadingService.derived(symbols, NameText::from(NO_ARGUMENT))
    }
}
