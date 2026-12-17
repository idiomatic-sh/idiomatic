//! Unit tests for `Support` constructors and accessors.
use super::factory;
use super::interface::ManifestServicePort;
use super::types::{Support, SupportAnswer};
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::types::Coverage;
use instrumentation::Off;
use ryo_relations::terms::types::AbsenceCause;

#[test]
fn support_constructs_reads_and_absent() {
    let reads = Support::reads(7_u32);
    assert_eq!(
        <&SupportAnswer<_>>::from(&reads),
        &SupportAnswer::Reads(7_u32),
        "Support::reads stores Reads"
    );
    let absent = Support::<u32>::from(AbsenceCause::NoManifests);
    assert_eq!(
        <&SupportAnswer<_>>::from(&absent),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "Support::absent stores AbsenceCause"
    );
}

#[test]
fn demand_rejects_unsupported_relations_and_stops_at_the_first_answer() {
    check(&factory::new(
        Off,
        crate::author::types_test::author_fixture::table(),
    ));
}

fn check(demand: &impl ManifestServicePort) {
    let absent = Coverage::Absent(AbsenceCause::NoManifests);
    assert_eq!(
        demand.select(core::iter::empty()),
        WantedMatch::Unmatched,
        "empty request"
    );
    assert_eq!(
        demand.select([absent, Coverage::Elsewhere].into_iter()),
        WantedMatch::Unmatched,
        "foreign and absent work"
    );
    let mut mixed = [absent, Coverage::Answers, Coverage::Elsewhere].into_iter();
    assert_eq!(
        demand.select(mixed.by_ref()),
        WantedMatch::Matched,
        "second request supported"
    );
    assert_eq!(
        mixed.next(),
        Some(Coverage::Elsewhere),
        "unused relation stays unread"
    );
}
