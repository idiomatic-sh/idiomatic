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

#[test]
fn manifest_demand_spans_provider_coverage_and_closes_on_early_match() {
    use super::service::ManifestDemandService;
    use super::types::WantedMatch;
    use crate::connection::concepts::manifest_demand::interface::ManifestDemand as _;
    use crate::connection::types::Coverage;
    use instrumentation::recording::{Recorder, RecordingError};
    let kit = Recorder::default();
    let demand = ManifestDemandService::new(kit.clone());
    let checks = [Coverage::Answers, Coverage::Elsewhere]
        .into_iter()
        .inspect(|_| {
            assert_eq!(kit.snapshot(), Err(RecordingError::OpenSpans));
        });
    assert_eq!(demand.select(checks), WantedMatch::Matched);
    let snapshot = kit.snapshot().expect("demand closed");
    let worker = &snapshot.threads[&std::thread::current().id()];
    assert_eq!(
        worker.points["language.project.manifest_demand"].calls,
        1_u64
    );
}
