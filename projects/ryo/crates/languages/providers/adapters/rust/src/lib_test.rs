//! Crate-level smoke tests for `ryo_rust::factory::new`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as provider_contract, ProviderContractSpec,
};

/// Scenarios exercised on the crate's public factory.
#[derive(Clone, Copy)]
enum Scenario {
    /// Constructing and cloning the canonical provider preserves grammar vocabulary.
    CloneableCanonicalProvider,
    /// Public provider satisfies shared contract invariants.
    ProviderInvariants,
    /// Public provider handles deep nesting without stack overflow.
    DeepNestingProbe,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("factory_constructs_cloneable_canonical_provider"),
        word: Word::Succeeds,
        input: || Scenario::CloneableCanonicalProvider,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("factory_provider_satisfies_invariants"),
        word: Word::Succeeds,
        input: || Scenario::ProviderInvariants,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("factory_provider_handles_deep_nesting"),
        word: Word::Succeeds,
        input: || Scenario::DeepNestingProbe,
        expect: Expect::Value("ok"),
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

fn check_invariants() {
    let provider = crate::factory::new(QuietKit);
    provider_contract::check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "main.rs",
            tiny: "fn main() {}\n",
            prefix: "fn main() {\n",
            unit: "    // note\n    { let x = 42; let _y = x + 1; }\n",
            separator: "\n",
            suffix: "}\n",
        },
    );
}

fn check_deep_nesting() {
    let provider = crate::factory::new(QuietKit);
    let depth = 65_536_usize;
    let mut source = String::with_capacity(depth.saturating_mul(2_usize).saturating_add(64_usize));
    source.push_str("fn f() { let _ = ");
    for _ in 0_usize..depth {
        source.push('(');
    }
    source.push('1');
    for _ in 0_usize..depth {
        source.push(')');
    }
    source.push_str("; }\n");
    provider_contract::check_deep_nesting_probe(
        &provider,
        NameText::from("deep.rs"),
        ByteSlice::from(source.as_bytes()),
    );
}

fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::CloneableCanonicalProvider => {
            let provider = crate::factory::new(QuietKit);
            assert_provider(&provider);
        }
        Scenario::ProviderInvariants => check_invariants(),
        Scenario::DeepNestingProbe => check_deep_nesting(),
    }
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
