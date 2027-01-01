//! Unit proofs for `pattern_plan::types` iterative `Drop`.

use super::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchValue, Navigation, Seal,
    Series, StructuralEdge, StructuralMatch,
};
use ryo_relations::table::types::Count;

#[test]
fn drops_nested_pattern_plan_types_iteratively() {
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
