//! Unit tests for `Support` constructors and accessors.

use super::types::{Support, SupportAnswer};
use ryo_relations::AbsenceCause;

#[test]
fn support_constructs_reads_and_absent() {
    let reads = Support::reads(7_u32);
    assert_eq!(
        reads.as_ref(),
        &SupportAnswer::Reads(7_u32),
        "Support::reads stores Reads"
    );
    let absent = Support::<u32>::absent(AbsenceCause::NoManifests);
    assert_eq!(
        absent.as_ref(),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "Support::absent stores AbsenceCause"
    );
}

#[test]
fn demand_rejects_unsupported_relations_and_stops_at_the_first_answer() {
    use super::service::ManifestDemandService;
    use super::types::WantedMatch;
    use crate::connection::concepts::manifest_demand::interface::ManifestDemand as _;
    use crate::connection::types::Coverage;
    let demand = ManifestDemandService::new(instrumentation::Off);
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
