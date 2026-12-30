//! Crate-level smoke tests for `ryo_css::factory::new`.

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
    /// Public provider satisfies shared contract invariants and deep nesting probe.
    ProviderInvariants,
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
        name: CaseName("factory_provider_satisfies_invariants_and_deep_nesting"),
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

fn check_invariants() {
    let provider = crate::factory::new(QuietKit);
    provider_contract::check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "style.css",
            tiny: "a { color: red; }\n",
            prefix: "",
            unit: "/* note */\n.box { margin: 10px; color: rgb(1, 2, 3); }\n",
            separator: "\n",
            suffix: "",
        },
    );
    let depth = 7_500_usize;
    let mut deep = String::with_capacity(depth.saturating_mul(18_usize).saturating_add(32_usize));
    for _ in 0..depth {
        deep.push_str("@media screen { ");
    }
    deep.push_str("a { color: red; }");
    for _ in 0..depth {
        deep.push_str(" }");
    }
    assert!(deep.len() >= 128_usize * 1024_usize);
    provider_contract::check_deep_nesting_probe(
        &provider,
        NameText::from("deep.css"),
        ByteSlice::from(deep.as_bytes()),
    );
}

fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::CloneableCanonicalProvider => {
            let provider = crate::factory::new(QuietKit);
            assert_provider(&provider);
        }
        Scenario::ProviderInvariants => check_invariants(),
    }
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
