//! Crate-level smoke tests for `ryo_rust::factory::new`.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Scenarios exercised on the crate's public factory.
#[derive(Clone, Copy)]
enum Scenario {
    /// Constructing and cloning the canonical provider preserves grammar vocabulary.
    CloneableCanonicalProvider,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("factory_constructs_cloneable_canonical_provider"),
    word: Word::Succeeds,
    input: || Scenario::CloneableCanonicalProvider,
    expect: Expect::Value("ok"),
}];

/// Assert that `provider` implements the full public trait bound.
fn assert_provider<P>(provider: &P)
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync,
{
    let cloned = provider.clone();
    assert_eq!(
        provider.grammar(),
        cloned.grammar(),
        "cloned provider must expose identical grammar vocabulary"
    );
}

fn subject(Scenario::CloneableCanonicalProvider: Input) -> Value {
    let provider = crate::factory::new(QuietKit);
    assert_provider(&provider);
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}

#[test]
fn provider_invariants() {
    use ryo_language::walk::concepts::syntax_tree_provider::contract::{
        ProviderContractSpec, check_provider_invariants,
    };
    let provider = crate::factory::new(QuietKit);
    check_provider_invariants(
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
