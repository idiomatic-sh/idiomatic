//! Crate-level smoke tests for `ryo_go::factory::new`.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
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
    P: SyntaxTreeProviderServicePort + Clone + Send + Sync,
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
            file: "main.go",
            tiny: "package main\n",
            prefix: "package main\nfunc main() {\n",
            unit: "\t// note\n\t{ x := 42; _ = x }\n",
            separator: "\n",
            suffix: "}\n",
        },
    );
}

#[test]
fn provider_deep_nesting_probe() {
    use ryo_language::walk::concepts::syntax_tree_provider::contract::check_deep_nesting_probe;

    let provider = crate::factory::new(QuietKit);
    let depth = 65_536_usize;
    let mut source = String::with_capacity(depth.saturating_mul(2_usize).saturating_add(64_usize));
    source.push_str("package main\nfunc f() { _ = ");
    for _ in 0_usize..depth {
        source.push('(');
    }
    source.push('1');
    for _ in 0_usize..depth {
        source.push(')');
    }
    source.push_str(" }\n");
    check_deep_nesting_probe(
        &provider,
        NameText::from("deep.go"),
        ByteSlice::from(source.as_bytes()),
    );
}
