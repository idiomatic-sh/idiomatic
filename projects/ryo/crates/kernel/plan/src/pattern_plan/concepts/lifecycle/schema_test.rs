//! Unit proofs for iterative `Clone` and `Drop` on recursive `pattern_plan` types.

use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchValue, Navigation, Seal,
    Series, StructuralEdge, StructuralMatch,
};
use ryo_relations::table::types::Count;

#[test]
fn iteratively_clones_and_drops_recursive_match_value_series_and_edges() {
    let mut shape = StructuralMatch {
        element: MatchElement::Node,
        kinds: Vec::new(),
        line_spatial: LineSpatialFilter::Any,
        capture: CaptureMode::Local,
        tests: Vec::new(),
        edges: Vec::new(),
    };
    for _ in 0..64 {
        shape = StructuralMatch {
            element: MatchElement::Node,
            kinds: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            capture: CaptureMode::Local,
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Child,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: shape,
            }],
        };
    }
    let root_edge = StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: shape.clone(),
    };
    assert_eq!(root_edge.clone(), root_edge);
    assert_eq!(shape.clone(), shape);

    let mut val = MatchValue::Number(1_i64.into());
    for _ in 0..64 {
        val = MatchValue::Maximum(Series::Value(Box::new(MatchValue::Add(
            Box::new(val),
            Box::new(MatchValue::Number(1_i64.into())),
        ))));
    }
    assert_eq!(val.clone(), val);

    let series = Series::Difference(
        Box::new(Series::Start(Count(0))),
        Box::new(Series::Value(Box::new(val))),
    );
    assert_eq!(series.clone(), series);
}
