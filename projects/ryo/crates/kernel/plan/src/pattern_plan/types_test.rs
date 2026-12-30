//! Unit proofs for `pattern_plan::types` iterative `Drop` and `PlanProfile::empty()`.

use super::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchValue, Navigation,
    PlanProfile, Seal, Series, StructuralEdge, StructuralMatch,
};
use ryo_relations::table::types::Count;

#[test]
fn constructs_zeroed_plan_profile_and_drops_nested_types() {
    let profile = PlanProfile::empty();
    assert_eq!(profile.clauses, Count::ZERO);
    assert_eq!(profile.descendant_edges, Count::ZERO);

    let edge = StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            element: MatchElement::Node,
            kinds: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            capture: CaptureMode::Local,
            tests: Vec::new(),
            edges: Vec::new(),
        },
    };
    let root = StructuralMatch {
        element: MatchElement::Node,
        kinds: Vec::new(),
        line_spatial: LineSpatialFilter::Any,
        capture: CaptureMode::Project,
        tests: Vec::new(),
        edges: vec![edge],
    };
    assert_eq!(root.edges.len(), 1);
    let expr = MatchValue::Add(
        Box::new(MatchValue::Number(1_i64.into())),
        Box::new(MatchValue::Maximum(Series::Start(Count::ZERO))),
    );
    assert!(matches!(expr, MatchValue::Add(_, _)));
}
