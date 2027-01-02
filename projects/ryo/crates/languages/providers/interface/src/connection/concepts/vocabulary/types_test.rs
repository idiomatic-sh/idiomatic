//! Unit tests for vocabulary value types and conversions.

use super::constants::EMPTY_WALK_VOCABULARY;
use super::types::{ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory};

#[test]
fn vocabulary_wrappers_round_trip() {
    let skip = SkippedDirectory::from("target");
    assert_eq!(
        <&str>::from(skip),
        "target",
        "SkippedDirectory from str round-trips"
    );

    let cfg = ParseConfigurationIdentity::from("edition=2024");
    assert_eq!(
        <&str>::from(cfg),
        "edition=2024",
        "ParseConfigurationIdentity from str round-trips"
    );

    let sep = SegmentSeparator::from(':');
    assert_eq!(char::from(sep), ':', "SegmentSeparator round-trips char");

    let vocab = EMPTY_WALK_VOCABULARY;
    assert!(vocab.kinds.0.is_empty());
    assert!(vocab.fields.0.is_empty());
}
