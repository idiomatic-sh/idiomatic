//! Unit tests for `Support` constructors and accessors.

use super::types::{Support, SupportAnswer};
use ryo_relations::AbsenceCause;

#[test]
fn support_constructs_reads_and_absent() {
    let reads = Support::reads(7_u32);
    assert_eq!(
        reads.as_answer(),
        &SupportAnswer::Reads(7_u32),
        "Support::reads stores Reads"
    );
    let absent = Support::<u32>::absent(AbsenceCause::NoManifests);
    assert_eq!(
        absent.as_answer(),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "Support::absent stores AbsenceCause"
    );
}
