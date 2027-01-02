//! Crate-level smoke tests for `ryo_json::factory::new`.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as provider_contract, ProviderContractSpec,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Minimal no-op tree consumer verifying open/reject paths.
#[derive(Default)]
struct NoopConsumer {
    /// Count of syntax diagnostics reported by the adapter.
    diagnostics: usize,
}

/// No-op walk binding for `NoopConsumer`.
struct NoopWalk;

impl<T: SyntaxTreeServicePort> From<(&mut NoopConsumer, &T)> for NoopWalk {
    fn from((consumer, tree): (&mut NoopConsumer, &T)) -> Self {
        let root = tree.root();
        let facts = tree.node(root);
        assert!(facts.span.end >= facts.span.start, "valid root span");
        assert_eq!(consumer.diagnostics, 0_usize, "no diagnostics before walk");
        Self
    }
}

impl TreeWalkServicePort for NoopWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for NoopConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = NoopWalk
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "valid diagnostic span");
        self.diagnostics = self.diagnostics.saturating_add(1_usize);
    }

    fn finish_unreported(&mut self) {}
}

/// Open one file through `provider` using `NoopConsumer`.
fn open_one<P>(provider: &P, file: &str, bytes: &[u8]) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut consumer = NoopConsumer::default();
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer: &mut consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(NameText::from(file), ByteSlice::from(bytes))
}

/// Scenarios exercised on the crate's public factory.
#[derive(Clone, Copy)]
enum Scenario {
    /// Constructing and cloning the canonical provider preserves grammar vocabulary.
    CloneableCanonicalProvider,
    /// Provider invariants and deep nesting probe hold.
    ProviderInvariants,
    /// Opening a file with an unsupported extension fails with `WalkError::Unsupported`.
    UnsupportedExtension,
    /// Opening malformed JSON fails with `WalkError::Rejected`.
    MalformedJson,
}

/// Input type for crate-level smoke tests.
type Input = Scenario;
/// Output value for crate-level smoke tests.
type Value = &'static str;
/// Error type for crate-level smoke tests.
type Failure = WalkError;

/// Crate-level test cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("factory_constructs_cloneable_canonical_provider"),
        word: Word::Succeeds,
        input: || Scenario::CloneableCanonicalProvider,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("provider_invariants_and_deep_nesting_probe_hold"),
        word: Word::Succeeds,
        input: || Scenario::ProviderInvariants,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("unsupported_extension_refused"),
        word: Word::Refuses,
        input: || Scenario::UnsupportedExtension,
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("malformed_json_rejected"),
        word: Word::Refuses,
        input: || Scenario::MalformedJson,
        expect: Expect::Error(WalkError::Rejected),
    },
];

/// Assert that `provider` implements the full public trait bound.
fn assert_provider<P>(provider: &P)
where
    P: SyntaxTreeProviderServicePort + Clone + Send + Sync,
{
    let cloned = provider.clone();
    assert_eq!(
        provider.grammar(),
        cloned.grammar(),
        "cloned provider must expose identical grammar vocabulary"
    );
}

/// Execute one factory smoke scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    let provider = crate::factory::new(QuietKit);
    assert_provider(&provider);
    match scenario {
        Scenario::CloneableCanonicalProvider => {
            let accepted = open_one(&provider, "ok.json", b"{\"a\":1}")?;
            assert_eq!(
                accepted,
                SyntaxAcceptance::Accepted,
                "valid JSON must be accepted"
            );
            Ok("ok")
        }
        Scenario::ProviderInvariants => {
            provider_contract::check_provider_invariants(
                &provider,
                ProviderContractSpec {
                    file: "data.json",
                    tiny: "{}\n",
                    prefix: "[\n",
                    unit: "  {\"key\": \"val\", \"num\": 42}",
                    separator: ",\n",
                    suffix: "\n]\n",
                },
            );
            let depth = 66_000_usize;
            let mut deep =
                String::with_capacity(depth.saturating_mul(2_usize).saturating_add(2_usize));
            for _ in 0..depth {
                deep.push('[');
            }
            deep.push('0');
            for _ in 0..depth {
                deep.push(']');
            }
            assert!(deep.len() >= 128_usize * 1024_usize);
            provider_contract::check_deep_nesting_probe(
                &provider,
                NameText::from("deep.json"),
                ByteSlice::from(deep.as_bytes()),
            );
            Ok("ok")
        }
        Scenario::UnsupportedExtension => open_one(&provider, "notes.txt", b"{}").map(|accepted| {
            assert_eq!(accepted, SyntaxAcceptance::Accepted, "status");
            "ok"
        }),
        Scenario::MalformedJson => {
            open_one(&provider, "bad.json", b"{\"unterminated\": ").map(|accepted| {
                assert_eq!(accepted, SyntaxAcceptance::Accepted, "status");
                "ok"
            })
        }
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
