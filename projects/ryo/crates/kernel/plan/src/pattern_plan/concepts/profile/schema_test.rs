//! Proof of static `PlanProfile` rollups.
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, PlanProfile, Seal, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest, WrapperBranch, WrapperField,
};
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::query_tokens::types::WordText;

#[test]
fn counts_clauses_token_roots_and_inline_fact_regexes() {
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                capture: CaptureMode::Project,
                element: MatchElement::Token,
                kinds: Vec::new(),
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Matches,
                    value: StructuralFactValue::Bytes(WordText::from("^4[0-9]{2}$")),
                }],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::ThroughAny(vec![WrapperBranch {
                        kind: 0_u16.into(),
                        field: WrapperField::Any,
                        tests: vec![StructuralTest::Fact {
                            property: SyntaxProperty::StaticName,
                            comparison: Comparison::Excludes,
                            value: StructuralFactValue::Bytes(WordText::from("^_")),
                        }],
                    }]),
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        capture: CaptureMode::Local,
                        element: MatchElement::Node,
                        kinds: vec![0_u16.into()],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                    },
                }],
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let profile = PlanProfile::from(&plan);
    assert_eq!(usize::from(profile.clauses), 1);
    assert_eq!(usize::from(profile.token_root_clauses), 1);
    assert_eq!(usize::from(profile.regex_predicates), 2);
}
