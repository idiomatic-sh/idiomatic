//! Unit tests for the public `ryo_python` factory, settings, grammar vocabulary, and policy port.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::settings::{PythonTargetVersion, Settings};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{Disposition, SuppressionRequest};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, Offset, SuppressionKind, SyntaxAcceptance};

/// Consumer that checks the root node kind of a parsed Python module.
struct RootConsumer {
    root_kind: Option<u16>,
    fail: bool,
}

struct RootWalk<'a, T>(&'a mut RootConsumer, &'a T);

impl<'a, T> From<(&'a mut RootConsumer, &'a T)> for RootWalk<'a, T> {
    fn from((consumer, tree): (&'a mut RootConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for RootConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RootWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for RootWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        if self.0.fail {
            return Err(WalkError::Library);
        }
        self.0.root_kind = Some(self.1.node(self.1.root()).kind.0);
        Ok(())
    }
}

fn open_with<P>(provider: &P, consumer: &mut RootConsumer) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut session = P::Session::from((provider, consumer, &mut storage));
    session.open_tree(
        NameText::from("sample.py"),
        ByteSlice::from(b"def f():\n    return 1\n".as_slice()),
    )
}

fn check_policy<P>(provider: &P) -> Disposition
where
    P: PolicyServicePort,
{
    let mut facts = P::Facts::default();
    provider.prepare(ByteSlice::from(b"x = 1\n".as_slice()), &[], &mut facts);
    provider.decide(
        &facts,
        SuppressionRequest {
            kind: SuppressionKind::Attributes,
            argument: NameText::from("unused"),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(5_u32),
            },
        },
    )
}

fn factory_constructs_cloneable_provider_and_parses_module() -> Result<(), WalkError> {
    for settings in [
        Settings::latest(),
        Settings::new(PythonTargetVersion::Py312),
    ] {
        let provider = crate::factory::new(QuietKit, settings);
        let cloned = provider.clone();
        let grammar = cloned.grammar();
        assert_eq!(grammar.roots, vec![NameText::from("module")]);
        assert_ne!(grammar.kinds.0.len(), 0);
        assert_eq!(grammar.fields.0.len(), 70_usize);
        assert_ne!(grammar.fixed.0.len(), 0);

        let mut consumer = RootConsumer {
            root_kind: None,
            fail: false,
        };
        let accepted = open_with(&cloned, &mut consumer)?;
        assert_eq!(accepted, SyntaxAcceptance::Accepted);
        assert_eq!(consumer.root_kind, Some(0_u16));
    }
    Ok(())
}

fn policy_publishes_all_attribute_requests() {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    assert_eq!(check_policy(&provider), Disposition::Publish);
}

fn consumer_error_propagates_through_session() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    let mut consumer = RootConsumer {
        root_kind: None,
        fail: true,
    };
    let _accepted = open_with(&provider, &mut consumer)?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Input {
    Factory,
    Policy,
    ConsumerFailure,
}

type Value = ();
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("factory_constructs_cloneable_provider_and_parses_module"),
        word: Word::Succeeds,
        input: || Input::Factory,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("policy_publishes_all_attribute_requests"),
        word: Word::Succeeds,
        input: || Input::Policy,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("consumer_error_propagates_through_session"),
        word: Word::Refuses,
        input: || Input::ConsumerFailure,
        expect: Expect::Error(WalkError::Library),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Factory => factory_constructs_cloneable_provider_and_parses_module(),
        Input::Policy => {
            policy_publishes_all_attribute_requests();
            Ok(())
        }
        Input::ConsumerFailure => consumer_error_propagates_through_session(),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn provider_invariants() {
    use ryo_language::walk::concepts::syntax_tree_provider::contract::{
        ProviderContractSpec, check_provider_invariants,
    };
    let provider = crate::factory::new(QuietKit, Settings::latest());
    check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "app.py",
            tiny: "x = 1\n",
            prefix: "",
            unit: "# note\nx = [1, 2, 3]\ny = len(x)\n",
            separator: "\n",
            suffix: "",
        },
    );
}
