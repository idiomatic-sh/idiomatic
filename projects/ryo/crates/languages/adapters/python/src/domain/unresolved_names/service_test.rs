//! The `unresolved_names` service's cases: the reasons are declared in their order.
use super::interface::UnresolvedNamesServicePort;
use super::types::Unresolved;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::language::constants::UNKNOWN_REASONS;
use crate::fixtures::contract::QuietKit;
use ryo_language::TermsServicePort as Terms;
use ryo_language::UnknownReason;
use ryo_replay::PointProbe;
use strum::IntoEnumIterator as _;

/// Nothing is given: the reasons are the subject.
type Input = ();
/// Whether the reasons are declared in their order, each at its number.
type Value = bool;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_reasons_are_declared_in_their_order_each_at_its_number"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(true),
}];

fn subject((): Input) -> Result<Value, Failure> {
    let reasons: Vec<&'static str> = Unresolved::iter().map(<&'static str>::from).collect();
    let declared: Vec<&'static str> = UNKNOWN_REASONS
        .iter()
        .map(|each| <&str>::from(each.text))
        .collect();
    let numbered = Unresolved::iter()
        .zip(UNKNOWN_REASONS)
        .all(|(reason, each)| {
            crate::domain::unresolved_names::factory::new(
                ryo_provider_fixtures::terms(QuietKit),
                QuietKit,
            )
            .unknown(reason)
                == Terms::unknown_symbol(&ryo_provider_fixtures::terms(QuietKit), each.reason)
        });
    if !numbered
        || declared.get(..reasons.len()) != Some(reasons.as_slice())
        || declared.len() != reasons.len() + 1
        || declared.last() != Some(&"semantic-rendering-unsupported")
        || UNKNOWN_REASONS[reasons.len()].reason != UnknownReason::from(24_u8)
        || crate::domain::unresolved_names::factory::new(
            ryo_provider_fixtures::terms(QuietKit),
            QuietKit,
        )
        .unknown(Unresolved::WildcardImport)
            == crate::domain::unresolved_names::factory::new(
                ryo_provider_fixtures::terms(QuietKit),
                QuietKit,
            )
            .unknown(Unresolved::StarBase)
    {
        return Err(());
    }
    Ok(true)
}

/// Qualified paths use the reserved origin reason.
fn check(service: &impl UnresolvedNamesServicePort) {
    let expected = Terms::unknown_symbol(
        &ryo_provider_fixtures::terms(QuietKit),
        UnknownReason::from(23),
    );
    assert_eq!(service.unknown_path(), expected);
}

/// Measure the fine-grained operation with its leaf clock selected.
fn qualified_origin() {
    const POINT: &str = "ryo_python::domain::unresolved_names::service::OriginSymbols.unknown_path";
    let point = PointProbe::new(POINT);
    let service = super::factory::new(
        ryo_provider_fixtures::terms(point.worker().at_point(POINT)),
        point.worker().at_point(POINT),
    );
    point
        .verify_once(|| check(&service))
        .expect("one selected leaf clock");
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        ryo_provider_fixtures::terms(QuietKit),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, subject);
    qualified_origin();
}
