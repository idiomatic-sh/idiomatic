//! Unit proofs exercising single-pass canonical `MatchPlan` conversions.

use super::types::{CanonicalAtom, CanonicalAtomStream, CanonicalByte, CanonicalI64};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::KindBits;
use ryo_relations::table::types::Count;

#[test]
fn match_plan_conversions_emit_deterministic_canonical_atoms() {
    let clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(3_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: vec![MatchCondition {
            left: MatchValue::Read(Count(0_usize), MatchProperty::Line),
            comparison: Comparison::Greater,
            right: MatchValue::Number(Integer::from(-5_i64)),
        }],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let plan = MatchPlan {
        first: clause,
        alternatives: Vec::new(),
    };
    let plan_atoms = CanonicalAtomStream::from(&plan);
    assert_eq!(plan_atoms, CanonicalAtomStream::from(&plan));
    assert!(
        plan_atoms
            .0
            .contains(&CanonicalAtom::I64(CanonicalI64(-5_i64)))
    );
    assert_eq!(
        CanonicalByte::from(Comparison::Greater),
        CanonicalByte(4_u8)
    );
}
