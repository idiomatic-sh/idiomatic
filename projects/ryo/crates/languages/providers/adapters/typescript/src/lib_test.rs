//! Crate-level smoke tests for `ryo_typescript::factory::new`.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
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
    /// Provider satisfies the shared provider-invariants contract.
    ProviderInvariants,
    /// Provider rejects deeply nested input without stack overflow.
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
        name: CaseName("provider_invariants"),
        word: Word::Succeeds,
        input: || Scenario::ProviderInvariants,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("provider_deep_nesting_probe"),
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

fn subject(scenario: Input) -> Value {
    let provider = crate::factory::new(QuietKit);
    match scenario {
        Scenario::CloneableCanonicalProvider => {
            assert_provider(&provider);
        }
        Scenario::ProviderInvariants => {
            provider_contract::check_provider_invariants(
                &provider,
                ProviderContractSpec {
                    file: "app.ts",
                    tiny: "const x = 1;\n",
                    prefix: "",
                    unit: "// note\n{ const x = 42; const y = x + 1; }\n",
                    separator: "\n",
                    suffix: "",
                },
            );
        }
        Scenario::DeepNestingProbe => {
            let depth = 65_536_usize;
            let mut source =
                String::with_capacity(depth.saturating_mul(2_usize).saturating_add(32_usize));
            source.push_str("const x = ");
            for _ in 0_usize..depth {
                source.push('(');
            }
            source.push('1');
            for _ in 0_usize..depth {
                source.push(')');
            }
            source.push_str(";\n");
            provider_contract::check_deep_nesting_probe(
                &provider,
                NameText::from("deep.ts"),
                ByteSlice::from(source.as_bytes()),
            );
        }
    }
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
