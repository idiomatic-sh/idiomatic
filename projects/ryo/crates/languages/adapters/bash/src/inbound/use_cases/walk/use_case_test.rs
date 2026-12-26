//! Verify the Bash walk provider use case and public factory.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{Disposition, SuppressionRequest};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SuppressionKind, SyntaxAcceptance, TokenDemand};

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
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CountWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut out = Vec::new();
        self.1.children(self.1.root(), &mut out);
        self.0.children = out.len();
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
        let mut session = P::Session::from((provider, &mut consumer, &mut storage));
        session.open_tree(file, source, TokenDemand::NodesOnly, FlowDemand::Dormant)?
    };
    Ok((status, consumer.children))
}

fn check_policy<P>(provider: &P, source: ByteSlice<'_>)
where
    P: PolicyServicePort,
{
    let mut facts = P::Facts::default();
    provider.prepare(source, &[], &mut facts);
    assert_eq!(
        provider.decide(
            &facts,
            SuppressionRequest {
                kind: SuppressionKind::Attributes,
                argument: NameText::from("rule"),
                span: ByteSpan {
                    start: 0_u32.into(),
                    end: 0_u32.into(),
                },
            },
        ),
        Disposition::Publish
    );
}

type Input = (&'static str, &'static [u8]);
type Value = usize;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("walks_valid_bash_source"),
        word: Word::Succeeds,
        input: || ("sample.sh", b"echo hello\n"),
        expect: Expect::Value(1_usize),
    },
    Case {
        name: CaseName("refuses_nul_byte_in_path"),
        word: Word::Refuses,
        input: || ("bad\0.sh", b"echo hi\n"),
        expect: Expect::Error(WalkError::Library),
    },
];

fn subject((file, source): Input) -> Result<Value, Failure> {
    let provider = crate::factory::new(QuietKit, Settings::default());
    let grammar = provider.grammar();
    assert_ne!(grammar.grammar.len(), 0_usize);
    check_policy(&provider, ByteSlice::from(source));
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
