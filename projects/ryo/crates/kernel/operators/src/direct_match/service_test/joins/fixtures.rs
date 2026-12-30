//! Shared ordered-sibling plan fixtures for join and bounded-work tests.

#![cfg(test)]

use ryo_language::{Count, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};

pub(in super::super) fn ordered_sibling_plan(comparison: Comparison, seal: Seal) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![StructuralTest::Join {
                            other_slot: Count(0),
                            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                            comparison,
                        }],
                        edges: vec![],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    }
}
