//! Unit proofs for single-step `lifecycle_frames` conversions.

use super::schema::{
    DropWorkItem, MatchBuildFrame, MatchValueCloneStep, UnaryValBuild, UnaryValFrame, UnpackedDrop,
};
use crate::pattern_plan::types::{
    CaptureMode, LineSpatialFilter, MatchElement, MatchValue, StructuralMatch,
};

#[test]
fn converts_match_shell_unary_build_and_drop_steps() {
    let shell = StructuralMatch {
        element: MatchElement::Node,
        kinds: Vec::new(),
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: Vec::new(),
        capture: CaptureMode::Project,
    };
    let frame = MatchBuildFrame::from(&shell);
    assert_eq!(frame.shell.capture, CaptureMode::Project);
    assert!(frame.edge_headers.is_empty());

    let val = MatchValue::Lower(Box::new(MatchValue::Number(1_i64.into())));
    assert!(matches!(
        MatchValueCloneStep::from(&val),
        MatchValueCloneStep::Unary(UnaryValFrame::Lower, _)
    ));
    let rebuilt = MatchValue::from(UnaryValBuild {
        op: UnaryValFrame::Lower,
        inner: MatchValue::Number(2_i64.into()),
    });
    assert!(matches!(rebuilt, MatchValue::Lower(_)));
    assert!(matches!(
        UnpackedDrop::from(DropWorkItem::Value(rebuilt)),
        UnpackedDrop::One(DropWorkItem::Value(_))
    ));
}
