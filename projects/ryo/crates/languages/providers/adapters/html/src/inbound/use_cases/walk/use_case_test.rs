//! Verify the HTML5 walk provider use case and public factory.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeList;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

#[derive(Default)]
struct CountConsumer {
    children: usize,
}

struct CountWalk<'a, T>(&'a mut CountConsumer, &'a T);

impl<'a, T> From<(&'a mut CountConsumer, &'a T)> for CountWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CountConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for CountConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CountWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CountWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut out = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut out);
        self.0.children = out.0.len();
        Ok(())
    }
}

fn open_with<P>(
    provider: &P,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<(SyntaxAcceptance, usize), WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut consumer = CountConsumer::default();
    let status = {
        let mut session = P::Session::from((
            provider,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        session.open_tree(file, source)?
    };
    Ok((status, consumer.children))
}

type Input = (&'static str, &'static [u8]);
type Value = usize;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("walks_valid_html_source"),
        word: Word::Succeeds,
        input: || {
            (
                "index.html",
                b"<!doctype html><html><body><p>Hi</p></body></html>",
            )
        },
        expect: Expect::Value(2_usize),
    },
    Case {
        name: CaseName("refuses_unrecognized_extension"),
        word: Word::Refuses,
        input: || ("notes.txt", b"hello\n"),
        expect: Expect::Error(WalkError::Unsupported),
    },
];

fn subject((file, source): Input) -> Result<Value, Failure> {
    let provider = crate::factory::new(QuietKit);
    let grammar = provider.grammar();
    assert_ne!(grammar.grammar.len(), 0_usize);
    let (status, children) = open_with(&provider, NameText::from(file), ByteSlice::from(source))?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    Ok(children)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
