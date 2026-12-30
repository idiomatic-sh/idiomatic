//! Shared plan-construction fixtures for semantic equivalence tests.

#![cfg(test)]

use ryo_language::KindBits;
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition, MatchElement,
    MatchExtent, MatchPlan, StructuralEdge, StructuralMatch, StructuralTest,
};

pub(in super::super) fn single_clause_match(
    root: StructuralMatch,
    conditions: Vec<MatchCondition>,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            conditions,
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

pub(in super::super) fn shape_with(
    element: MatchElement,
    kind: u16,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element,
        kinds: vec![KindBits(kind)],
        tests,
        edges,
        capture,
    }
}
