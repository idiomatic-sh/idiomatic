//! Crate-level smoke tests for `ryo_sql::factory::new`.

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
    /// Opening a file with an unsupported extension fails with `WalkError::Unsupported`.
    UnsupportedExtension,
    /// Opening malformed SQL fails with `WalkError::Rejected`.
    MalformedSql,
    /// Provider invariants and deep-nesting probe pass on canonical SQL provider.
    ProviderInvariants,
}

type Input = Scenario;
type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("factory_constructs_cloneable_canonical_provider"),
        word: Word::Succeeds,
        input: || Scenario::CloneableCanonicalProvider,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("unsupported_extension_refused"),
        word: Word::Refuses,
        input: || Scenario::UnsupportedExtension,
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("malformed_sql_rejected"),
        word: Word::Refuses,
        input: || Scenario::MalformedSql,
        expect: Expect::Error(WalkError::Rejected),
    },
    Case {
        name: CaseName("provider_invariants_and_deep_nesting"),
        word: Word::Succeeds,
        input: || Scenario::ProviderInvariants,
        expect: Expect::Value("ok"),
    },
];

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

fn subject(scenario: Input) -> Result<Value, Failure> {
    let provider = crate::factory::new(QuietKit);
    assert_provider(&provider);
    match scenario {
        Scenario::CloneableCanonicalProvider => {
            let accepted = open_one(&provider, "ok.sql", b"SELECT 1;\n")?;
            assert_eq!(
                accepted,
                SyntaxAcceptance::Accepted,
                "valid SQL must be accepted"
            );
            Ok("ok")
        }
        Scenario::UnsupportedExtension => {
            open_one(&provider, "notes.txt", b"SELECT 1;\n").map(|accepted| {
                assert_eq!(accepted, SyntaxAcceptance::Accepted, "status");
                "ok"
            })
        }
        Scenario::MalformedSql => {
            open_one(&provider, "bad.sql", b"SELECT FROM WHERE (").map(|accepted| {
                assert_eq!(accepted, SyntaxAcceptance::Accepted, "status");
                "ok"
            })
        }
        Scenario::ProviderInvariants => {
            check_invariants(&provider);
            Ok("ok")
        }
    }
}

fn check_invariants<P>(provider: &P)
where
    P: SyntaxTreeProviderServicePort + Clone + Send + Sync,
{
    provider_contract::check_provider_invariants(
        provider,
        ProviderContractSpec {
            file: "query.sql",
            tiny: "SELECT 1;\n",
            prefix: "",
            unit: "-- note\nSELECT id, name FROM users WHERE active = 1;\n",
            separator: "\n",
            suffix: "",
        },
    );
    let depth = 40_usize;
    let mut stmt = String::with_capacity(depth.saturating_mul(2_usize).saturating_add(16_usize));
    stmt.push_str("SELECT ");
    for _ in 0..depth {
        stmt.push('(');
    }
    stmt.push('1');
    for _ in 0..depth {
        stmt.push(')');
    }
    stmt.push_str(";\n");
    let repeats = 1_500_usize;
    let mut deep = String::with_capacity(stmt.len().saturating_mul(repeats));
    for _ in 0..repeats {
        deep.push_str(&stmt);
    }
    assert!(deep.len() >= 128_usize * 1024_usize);
    provider_contract::check_deep_nesting_probe(
        provider,
        NameText::from("deep.sql"),
        ByteSlice::from(deep.as_bytes()),
    );
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
