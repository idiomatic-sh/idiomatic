//! Unit tests for the public `ryo_python` factory, settings, and grammar vocabulary.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::settings::{Settings, TargetVersion};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as contract, ProviderContractSpec,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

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
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RootWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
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
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(
        NameText::from("sample.py"),
        ByteSlice::from(b"def f():\n    return 1\n".as_slice()),
    )
}

fn factory_constructs_cloneable_provider_and_parses_module() -> Result<(), WalkError> {
    for settings in [Settings::latest(), Settings::new(TargetVersion::Py312)] {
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
    ConsumerFailure,
    ProviderInvariants,
    DeepNestingProbe,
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
        name: CaseName("consumer_error_propagates_through_session"),
        word: Word::Refuses,
        input: || Input::ConsumerFailure,
        expect: Expect::Error(WalkError::Library),
    },
    Case {
        name: CaseName("provider_invariants"),
        word: Word::Succeeds,
        input: || Input::ProviderInvariants,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("provider_deep_nesting_probe"),
        word: Word::Succeeds,
        input: || Input::DeepNestingProbe,
        expect: Expect::Value(()),
    },
];

fn run_provider_invariants() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    contract::check_provider_invariants(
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
    Ok(())
}

fn run_deep_nesting_probe() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    let depth = 65_536_usize;
    let mut source = String::with_capacity(depth.saturating_mul(2_usize).saturating_add(16_usize));
    source.push_str("x = ");
    for _ in 0_usize..depth {
        source.push('(');
    }
    source.push('1');
    for _ in 0_usize..depth {
        source.push(')');
    }
    source.push('\n');
    contract::check_deep_nesting_probe(
        &provider,
        NameText::from("deep.py"),
        ByteSlice::from(source.as_bytes()),
    );
    Ok(())
}

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Factory => factory_constructs_cloneable_provider_and_parses_module(),
        Input::ConsumerFailure => consumer_error_propagates_through_session(),
        Input::ProviderInvariants => run_provider_invariants(),
        Input::DeepNestingProbe => run_deep_nesting_probe(),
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
