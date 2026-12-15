//! The `cargo-platform` adapter of the conditions port: the port's contract rows run through it, then the cases specific to it.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::rust_targets::types::Platform;
use crate::fixtures::contract::QuietKit;
use crate::outbound::conditions::interface::ConditionsOutboundPort as _;
use ryo_replay::PointProbe;

/// The platform as a manifest writes it.
type Input = &'static str;
/// The platform as Cargo shows it.
type Value = &'static str;
type Failure = ();

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_triple_with_white_space_around_it_is_trimmed"),
        word: Word::Succeeds,
        input: || "  x86_64-unknown-linux-gnu ",
        expect: Expect::Value("x86_64-unknown-linux-gnu"),
    },
    Case {
        name: CaseName("a_negation_is_shown_as_cargo_shows_it"),
        word: Word::Succeeds,
        input: || "cfg(not( windows ))",
        expect: Expect::Value("cfg(not(windows))"),
    },
];

fn subject(platform: Input) -> Value {
    // The answer is leaked: a row compares it with text that lives for the whole run.
    Box::leak(
        super::factory::new(QuietKit)
            .show(&Platform(platform.into()))
            .0,
    )
}

#[test]
fn succeeds() {
    crate::outbound::conditions::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    let wiring = [Case {
        name: CaseName("factory_uses_the_callers_recorder"),
        word: Word::Succeeds,
        input: || {
            PointProbe::new(
                "ryo_rust::outbound::conditions::adapters::cargo_platform::adapter::ConditionsCargoPlatformAdapter.show",
            )
        },
        expect: Expect::Value("cfg(unix)".into()),
    }];
    cases::run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(factory_uses_the_callers_recorder(&input))
    });
}

fn factory_uses_the_callers_recorder(point: &PointProbe) -> Box<str> {
    let adapter = super::factory::new(point.worker());
    let answer = point
        .verify_once(|| adapter.show(&Platform("cfg( unix )".into())))
        .expect("one measured show");
    answer.0
}
