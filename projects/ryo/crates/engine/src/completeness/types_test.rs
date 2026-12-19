//! The public recorder and replay selector agree on this classification point.
use super::types::CompletenessPoint;
use instrumentation::PointName;

#[test]
fn sensitivity_records_the_classification_point() {
    let point = PointName::from(CompletenessPoint::Sensitivity);
    assert_eq!(<&str>::from(point), "engine.completeness.sensitivity_of");
}
