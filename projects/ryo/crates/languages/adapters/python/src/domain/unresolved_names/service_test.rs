//! The `unresolved_names` service's cases: the reasons are declared in their order.

use super::interface::{OriginSymbolsServicePort, UnresolvedNames as _};
use super::service::UnresolvedNamesService;
use super::types::Unresolved;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::constants::UNKNOWN_REASONS;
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
            UnresolvedNamesService.unknown(reason)
                == ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, each.reason)
        });
    if !numbered
        || declared.get(..reasons.len()) != Some(reasons.as_slice())
        || declared.len() != reasons.len() + 1
        || declared.last() != Some(&"semantic-rendering-unsupported")
        || UNKNOWN_REASONS[reasons.len()].reason
            != ryo_language::unknown_reason_from_le_bytes((24_u8).to_le_bytes())
        || UnresolvedNamesService.unknown(Unresolved::WildcardImport)
            == UnresolvedNamesService.unknown(Unresolved::StarBase)
    {
        return Err(());
    }
    Ok(true)
}

/// Qualified paths use the reserved origin reason.
fn check(service: &impl OriginSymbolsServicePort) {
    let expected = ryo_language::Terms::unknown_symbol(
        &ryo_language::TermsService,
        ryo_language::unknown_reason_from_le_bytes([23]),
    );
    assert_eq!(service.unknown_path(), expected);
}

/// Measure the fine-grained operation with its leaf clock selected.
fn qualified_origin() {
    const POINT: &str = "ryo_python::domain::unresolved_names::service::OriginSymbols.unknown_path";
    let point = ryo_replay::PointProbe::new(POINT);
    let service = super::factory::new(UnresolvedNamesService, point.worker().at_point(POINT));
    point
        .verify_once(|| check(&service))
        .expect("one selected leaf clock");
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        UnresolvedNamesService,
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, subject);
    qualified_origin();
}
