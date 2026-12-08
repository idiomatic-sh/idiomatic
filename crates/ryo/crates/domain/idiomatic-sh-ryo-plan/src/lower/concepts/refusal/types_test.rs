//! Unit tests for refusal payload conversions and wrappers.

use crate::lower::concepts::refusal::types::{
    PackAlias, PlanLoweringError, UnplannedLine, UnplannedPack, WrittenText,
};

#[test]
fn pack_alias_and_written_text_roundtrip() {
    let alias = PackAlias::from(String::from("producer 0"));
    assert_eq!(alias.as_ref(), "producer 0");
    assert_eq!(String::from(alias.clone()), "producer 0");

    let text = WrittenText::from(String::from("missing-step"));
    assert_eq!(text.as_ref(), "missing-step");
    assert_eq!(String::from(text.clone()), "missing-step");

    let pack = UnplannedPack {
        lines: vec![UnplannedLine {
            alias,
            reason: PlanLoweringError::UnknownStep(text),
        }],
    };
    assert_eq!(pack.lines.len(), 1);
}
